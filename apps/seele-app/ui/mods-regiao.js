// A região de um MOD: o que ele declara, o que a janela monta, e o que ela
// tem de soltar depois.
//
// ADR 0049. O MOD **declara** e o produto monta — com `createElement` e
// `textContent`, nunca com HTML de texto. Este arquivo é a gramática inteira
// dessa declaração, e o registro dos recursos que montá-la cria.
//
// # Por que não em `base.js`
//
// Pela mesma razão de `mods-runtime.js`: ele declara a classe que `base.js`
// constrói, e não chama nada de lá ao carregar. A gramática também é a parte
// que mais cresce quando a API cresce, e ela tem um assunto só.
//
// # Os três compromissos
//
// **Dono.** Cada recurso nasce amarrado a uma instância e a uma geração. Um
// `<audio>` sem dono é um som que continua tocando depois de a pessoa sair, e
// foi assim que a sonda E1 descreveu o pior caso.
//
// **Limite.** Cada coisa que um MOD pode pedir muitas vezes tem teto, e o teto
// é conferido na montagem — não na pintura. Uma árvore de dez mil nós custa na
// hora em que vira DOM.
//
// **Descarte.** Tudo o que é criado é registrado com o que o solta, e soltar é
// a mesma função para «o MOD tirou isto da tela» e para «a sessão acabou».

/**
 * Os tetos da região, num lugar só.
 *
 * Números e não sensibilidades: cada um deles é o ponto em que um MOD deixa de
 * estar usando a API e passa a estar usando a memória de quem está na conversa.
 */
/**
 * **Quantas recusas a amostra guarda** (`nos-recusados`; D-api-8): o bastante
 * para o MOD achar onde escreveu errado, e pouco para a resposta caber. A
 * conta segue inteira à parte.
 */
const TETO_DA_AMOSTRA = 8;

/** A `chave` que o MOD deu a um nó, para a amostra dizer qual foi, ou nada. */
function chaveDoNo(no) {
  return typeof no?.chave === "string" && no.chave ? { chave: no.chave.slice(0, 64) } : {};
}

const LIMITES_DA_REGIAO = Object.freeze({
  /** Nós na árvore inteira, somando todos os níveis. */
  nos: 512,
  /** Níveis de fundura. Sem teto, a recursão estoura dentro do produto. */
  fundura: 8,
  /** Campos editáveis por região. */
  campos: 32,
  /** Telas de desenho por região. */
  telas: 4,
  /** Mídias por região — som e imagem contam juntas. */
  midias: 4,
  /** Traços numa tela. */
  tracos: 256,
  /** Figuras declaradas numa tela. */
  figuras: 256,
  /** Pontos num traço. */
  pontos: 512,
  /** Lado máximo de uma tela, em pixels de layout. */
  ladoDaTela: 1024,
  /** Caracteres num nó de texto. */
  texto: 4096,
  /** Caracteres no valor de um campo. */
  valorDoCampo: 1024,
  /** Opções numa escolha. */
  opcoes: 64,
  /**
   * Bytes de mídia somados nesta região — os do arquivo, como chegaram.
   *
   * Para imagem, é a conta que vale. Para som, não basta: o arquivo chega
   * comprimido, e o WebAudio o guarda decodificado. Ver
   * `bytesDeSomDecodificado`.
   */
  bytesDeMidia: 10 * 1024 * 1024,
  /**
   * Bytes de som **decodificado** somados nesta região: o que o WebAudio
   * segura enquanto o som está de pé, toque ele ou não.
   *
   * **Cada superfície tem o seu bolso.** Uma página, um painel ou um diálogo
   * monta a sua própria região (`SuperficieDeMod`, com o perfil da
   * superfície), e este teto vale para cada uma: um MOD com as doze
   * superfícies que pode manter de pé (`TETO_DE_SUPERFICIES`) tem doze bolsos
   * destes, além do da faixa. Os cartões e as contribuições têm o deles — ver
   * `LIMITES_DO_CARTAO.bytesDeSomDecodificado`. **Somados, os bolsos de um MOD
   * têm o teto dele**, `LIMITES_DO_MOD.bytesDeSomDecodificado`.
   *
   * `decodeAudioData` devolve o som inteiro em float32, por canal, já na taxa
   * do contexto que decodifica — de uma vez, antes de o som tocar: na
   * montagem, ou, numa contribuição, no pedido de tocar. O
   * teto de `bytesDeMidia` conta os bytes comprimidos, e não segurava isto: dez
   * MiB de MP3 a 128 kbps viram uns 250 MB decodificados a 48 kHz, e a 32 kbps
   * passam de 1 GB. O `<audio>` decodificava aos poucos; o WebAudio não.
   *
   * 64 MiB são pouco menos de três minutos de som estéreo a 48 kHz, ou o dobro
   * em mono. A taxa é fixa, a de `TAXA_DA_DECODIFICACAO`: quem decodifica é um
   * contexto fora do tempo, e não o da saída de som da máquina, então o mesmo
   * arquivo ocupa o mesmo em toda máquina — e a recusa, quando vem, diz os
   * números ao MOD, à anotação que o diagnóstico lê (`anotarMidia`) e ao
   * registro.
   *
   * **O teto vale para o que fica de pé.** A decodificação em si já aloca o som
   * inteiro uma vez, antes de a conta poder ser feita, e o som acima do teto é
   * largado logo em seguida, para o coletor levar. Ver `carregarSom`.
   *
   * **O pico é cortado antes, no Rust, quando o cabeçalho permite** (P49-7a).
   * O Rust lê do cabeçalho um piso do que o som ocupa decodificado — exato no
   * WAV, pela última página no Ogg, pelos quadros no MP3 — e recusa, antes de
   * servir, o som cujo piso sozinho já passa deste teto
   * (`som-grande-demais-decodificado`, com os números): ele não caberia em
   * lugar nenhum, e a janela nem chega a decodificá-lo. A recusa é dita como
   * este teto (`recusarPeloTetoDoSom`). Um som cujo cabeçalho não diz o
   * bastante segue como antes, decodificado e conferido aqui. O Rust repete
   * este número e `TAXA_DA_DECODIFICACAO`, e um guarda de `main.rs`
   * (`os_numeros_do_som_decodificado_sao_os_da_janela`) falha quando eles
   * divergem.
   */
  bytesDeSomDecodificado: 64 * 1024 * 1024,
});

/**
 * Os tetos de um cartão na lista de pessoas do produto.
 *
 * Separados dos da região, e por um motivo que não é organização: um cartão é
 * desenhado **dentro de uma tela do produto**, ao lado do nome de uma pessoa,
 * e há um por pessoa. Os mesmos 512 nós da região valeriam por cartão — uma
 * lista de vinte pessoas viraria dez mil nós dentro da lateral que o produto
 * usa para dizer quem está falando.
 *
 * O teto de nós é apertado de propósito: um cartão é um retrato, um nome e
 * duas linhas. O que não couber em vinte e quatro nós é uma região, e a região
 * já existe.
 */
const LIMITES_DO_CARTAO = Object.freeze({
  /**
   * Nós num cartão, somando todos os níveis.
   *
   * **Vinte e quatro viraram sessenta e quatro**, e a mudança tem causa. O
   * número antigo saiu de «um cartão é um retrato, um nome e duas linhas» —
   * uma descrição correta de um cartão que **acrescenta** conteúdo a uma linha
   * do produto. U27 disse que isso é insuficiente: «Cartões na API são
   * conteúdo adicional, sem interação, sem composição de banner e sem
   * substituição dos campos nativos. Isso é inferior ao PERFIS anterior.»
   *
   * Um cartão que **substitui** a identidade precisa de faixa, retrato
   * sobreposto, nome, pronomes, status e uma linha de distintivos. Isso é uma
   * caixa com quatro filhos e duas subcaixas — vinte e quatro nós não chegam
   * lá, e o pacote descobria isso como uma recusa sem explicação.
   *
   * Sessenta e quatro continua sendo um teto: uma lista de vinte pessoas dá
   * 1280 nós na lateral, que é o mesmo custo que uma região e meia da API 3.
   */
  nos: 64,
  /** Níveis de fundura dentro de um cartão. */
  fundura: 6,
  /**
   * Mídias no bolso de cartão de um renderer. O bolso é o mesmo de
   * `bytesDeMidia`, abaixo: o de cada destino numa contribuição.
   */
  midias: 64,
  /**
   * Bytes de mídia no bolso de cartão de um renderer — os do arquivo, como
   * chegaram, como em `LIMITES_DA_REGIAO.bytesDeMidia`.
   *
   * **De quem é o bolso.** Numa contribuição, **de cada destino**: ela monta
   * um renderer por destino
   * (`montarContribuicao`, em `base.js`), e cada um conta a mídia que monta —
   * um `pessoa.cartao` sem alvo numa sala de 64 pessoas tem 64 bolsos destes.
   * O som decodificado não segue esta conta: o bolso dele numa contribuição é
   * da contribuição inteira (`bytesDeSomDecodificado`, abaixo).
   */
  bytesDeMidia: 20 * 1024 * 1024,
  /**
   * Bytes de som decodificado somados no bolso de cartão de um renderer — ver
   * `LIMITES_DA_REGIAO.bytesDeSomDecodificado`.
   *
   * O mesmo da região, e não o dobro como nos bytes: o bolso dos cartões é
   * maior pelos retratos de muitas pessoas, e retrato não é som.
   *
   * **De quem é o bolso.** Numa contribuição, **de cada contribuição**: ela
   * monta um renderer por destino, e os sons dela moram
   * num destino só (ver `montarSom`) — sem isso, o teto valia por destino, e
   * um `pessoa.cartao` sem alvo numa sala de 64 pessoas segurava até 64 vezes
   * este número. O teto **não** soma as contribuições de um MOD entre si: cada
   * uma tem o seu, e um MOD mantém até `TETO_DE_CONTRIBUICOES` (128, em
   * `mods-contribuicoes.js`) de pé — em tese, 128 vezes este número por MOD, se
   * não houvesse o teto do MOD inteiro, que soma todos os bolsos dele
   * (`LIMITES_DO_MOD.bytesDeSomDecodificado`).
   *
   * **Numa contribuição, o som só é decodificado quando o MOD o manda tocar**
   * (`tocando: true`). Ela não tem botão, e um som declarado parado não tinha
   * por que segurar o som inteiro decodificado: até o pedido de tocar, a
   * figura assenta com o arquivo contado e nada neste bolso (ver `montarSom`).
   * O teto vale no pedido, com a mesma recusa da montagem. As 128 vezes de
   * cima são de 128 contribuições que já foram mandadas tocar — o som
   * decodificado fica de pé depois de terminar ou de parar —, e não de 128
   * montadas.
   */
  bytesDeSomDecodificado: 64 * 1024 * 1024,
});

/**
 * Os tetos de um MOD inteiro, **somando os bolsos dele** — os de cima valem por
 * lugar, e estes, pela instância.
 */
const LIMITES_DO_MOD = Object.freeze({
  /**
   * Bytes de som decodificado que um MOD segura de pé, **somando todos os
   * lugares dele** (P49-7c; D-dono-1, 23/10): a região de cada superfície e o
   * bolso de cartão de cada contribuição. Os 64 MiB de
   * `LIMITES_DA_REGIAO.bytesDeSomDecodificado` e de
   * `LIMITES_DO_CARTAO.bytesDeSomDecodificado` valem por bolso, e um MOD
   * mantém até 12 superfícies e 128 contribuições de pé: sem este teto, em
   * tese 140 vezes 64 MiB, uns 8,75 GiB.
   *
   * **O número saiu de uma medida** (lote SOM da F5, 23/10). Dos três MODs
   * oficiais 4.0.0, só a MESA declara som: três trilhas de 30 s, WAV mono a
   * 11 025 Hz, 5 760 000 bytes cada uma decodificada a 48 kHz — 17 280 000 as
   * três juntas, mais do que ela segura (uma na página e outra no palco). 128
   * MiB são 7,7 vezes as três trilhas da MESA, e o dobro de um bolso: o maior
   * som que um lugar aceita cabe sempre, com outro do mesmo tamanho ao lado.
   * Custa, no teto, 128 MiB de float32 por MOD que o WebAudio segura — perto
   * de doze minutos de som mono a 48 kHz, ou seis em estéreo.
   *
   * **A conta é da instância** (`contaDoSomDoMod`), e não do `id`: o MOD
   * recarregado é outra instância, e o que a de antes segurava sai com ela. A
   * recusa é a de todo teto do som (`recusarPeloTetoDoSom`), com a chave
   * própria `bytes de som do MOD:…`, os números no `porque` e a linha no
   * `seele.log` com o `mod_id`.
   *
   * **Só a janela o conta**, e por isso ele mora só aqui: o Rust corta antes
   * o som que sozinho passa de um bolso (`TETO_DO_SOM_DECODIFICADO`), e não
   * sabe o que está de pé em cada lugar.
   */
  bytesDeSomDecodificado: 128 * 1024 * 1024,
});

/**
 * **O som decodificado de pé de cada MOD**, somando os lugares dele, por
 * instância (`LIMITES_DO_MOD.bytesDeSomDecodificado`).
 *
 * Cada lugar do produto ganha o seu dono de `donoDaRegiao`, em `base.js`, e
 * todos os de um MOD levam a mesma `instancia`: é ela a chave. Um dono sem
 * `instancia` — o de um laboratório — conta por ele mesmo.
 */
const somDecodificadoDosMods = new WeakMap();
function contaDoSomDoMod(dono) {
  const chave = dono?.instancia !== null && typeof dono?.instancia === "object" ? dono.instancia : dono;
  if (chave === null || (typeof chave !== "object" && typeof chave !== "function")) return { bytes: 0 };
  let conta = somDecodificadoDosMods.get(chave);
  if (!conta) {
    conta = { bytes: 0 };
    somDecodificadoDosMods.set(chave, conta);
  }
  return conta;
}

/**
 * Os perfis de renderização: quem desenha onde, com que teto e que formas.
 *
 * Três lugares, três orçamentos, e a diferença entre eles não é organização:
 *
 * - a **região** era a faixa da API 3, e saiu com ela: nenhum lugar do produto
 *   a monta mais. O perfil fica como o padrão do renderer, que é o das provas
 *   da bancada. Ela não cresceu: crescer a faixa era exatamente o que o §15 do
 *   plano diz não confundir com uma API de aplicações;
 * - o **cartão** é desenhado ao lado do nome de uma pessoa, e há um por pessoa.
 *   Ele cresceu de 24 para 64 nós porque U27 pediu que ele pudesse
 *   **substituir** a identidade — faixa, retrato sobreposto, nome, pronomes,
 *   status —, e 24 nós não desenham isso. Ganhou também um ponto de clique,
 *   pelo mesmo motivo, e o cuidado de antes vira regra em `montarCartao`;
 * - a **superfície** é uma página, um painel ou um diálogo, e é a única que
 *   tem a área de uma aplicação. O teto dela é o que uma ficha de RPG e um
 *   tabuleiro exigem — e continua sendo teto.
 */
/**
 * **As regras que um campo declara** (rascunho da API 6, §5; tarefa 7, Step
 * 6a). Um número que não é número não é regra: some, em vez de virar zero.
 */
function regrasDeclaradas(no) {
  const numero = (valor) => {
    if (valor === null || valor === undefined || valor === "") return null;
    const n = Number(valor);
    return Number.isFinite(n) ? n : null;
  };
  const tamanho = numero(no.tamanhoMaximo);
  return {
    obrigatorio: no.obrigatorio === true,
    tamanhoMaximo: tamanho !== null && Number.isInteger(tamanho) && tamanho > 0 ? tamanho : null,
    minimo: numero(no.minimo),
    maximo: numero(no.maximo),
    inteiro: no.inteiro === true,
  };
}

/**
 * A frase do produto para a primeira regra que a caixa viola, ou `""`. A
 * ordem é a de quem preenche: vazio, depois a forma do número, o intervalo,
 * e o tamanho.
 */
function fraseDaRegraViolada(regras, caixa) {
  const texto = caixa.value;
  if (regras.obrigatorio && texto.trim() === "") {
    return caixa.tagName === "SELECT" ? "Escolha uma opção." : "Preencha este campo.";
  }
  const emPortugues = (n) => n.toLocaleString("pt-BR");
  if (caixa.type === "number" && texto !== "") {
    const n = Number(texto);
    if (regras.inteiro && !Number.isInteger(n)) return "Use um número inteiro.";
    const { minimo, maximo } = regras;
    if ((minimo !== null && n < minimo) || (maximo !== null && n > maximo)) {
      if (minimo !== null && maximo !== null) return `Use um número de ${emPortugues(minimo)} a ${emPortugues(maximo)}.`;
      return minimo !== null ? `Use um número a partir de ${emPortugues(minimo)}.` : `Use um número até ${emPortugues(maximo)}.`;
    }
  }
  const tamanho = [...texto].length;
  if (regras.tamanhoMaximo !== null && tamanho > regras.tamanhoMaximo) {
    return `Use até ${regras.tamanhoMaximo} caracteres; este tem ${tamanho}.`;
  }
  return "";
}

/**
 * **Quantos nós uma declaração pede**, contados como `planejar` os conta: um
 * texto é um nó, uma forma é um nó mais os de dentro, e uma lista é a soma.
 *
 * Para o aviso de «não coube» dizer o tamanho: o renderer para de contar quando
 * o orçamento acaba — uma forma recusada leva os filhos junto sem contá-los —,
 * e «recusados: 8» não diz a quem escreveu quanto a declaração tem.
 */
/**
 * **O estado `escolhido` de uma classe de MOD** (`estilos.estados`; a auditoria
 * do `v6.json`, B6): a marca e o interruptor ligados, e a aba ativa. O seletor
 * `[data-escolhido="sim"]` (`ESTADOS_DA_CLASSE`, em `mods-estilos.js`) existia,
 * e nada o escrevia.
 */
function marcarEscolhido(elem, escolhido) {
  if (escolhido) {
    if (elem.dataset.escolhido !== "sim") elem.dataset.escolhido = "sim";
  } else {
    delete elem.dataset.escolhido;
  }
}

/**
 * O valor de um campo como o sujo o compara: o `checked` numa marca e num
 * interruptor (o `value` deles é sempre «on»), e o `value` nos outros.
 */
function valorDoCampo(caixa) {
  return caixa.type === "checkbox" ? String(caixa.checked) : caixa.value;
}

function nosDaDeclaracao(no) {
  if (Array.isArray(no)) return no.reduce((soma, um) => soma + nosDaDeclaracao(um), 0);
  if (typeof no === "string") return 1;
  if (no === null || typeof no !== "object") return 0;
  return 1 + nosDaDeclaracao(no.dentro);
}

const PERFIS_DE_RENDER = Object.freeze({
  regiao: Object.freeze({
    nome: "regiao",
    nos: 512, fundura: 8, campos: 32, telas: 4, midias: 4,
    bytesDeMidia: 10 * 1024 * 1024,
    formas: null,
  }),
  cartao: Object.freeze({
    nome: "cartao",
    // Os números vêm de `LIMITES_DO_CARTAO`, que os explica um a um. Repeti-los
    // aqui seria criar a segunda cópia que discorda no dia em que uma mudar.
    nos: LIMITES_DO_CARTAO.nos,
    fundura: LIMITES_DO_CARTAO.fundura,
    campos: 0,
    telas: 0,
    midias: LIMITES_DO_CARTAO.midias,
    bytesDeMidia: LIMITES_DO_CARTAO.bytesDeMidia,
    formas: Object.freeze(new Set([
      "texto", "titulo", "linha", "lista", "item", "midia",
      "caixa", "pilha", "grade", "separador", "espaco",
      "retrato", "distintivo",
    ])),
  }),
  superficie: Object.freeze({
    nome: "superficie",
    nos: 4096, fundura: 16, campos: 128, telas: 4, midias: 24,
    bytesDeMidia: 24 * 1024 * 1024,
    formas: null,
  }),
});

/**
 * As formas que um cartão aceita — e por que as outras continuam de fora.
 *
 * A lista está em `PERFIS_DE_RENDER.cartao.formas`, e cresceu com a API 4:
 * `caixa`, `pilha`, `grade`, `separador`, `espaco`, `retrato` e `distintivo`
 * entraram. Não é um afrouxamento — é a diferença entre acrescentar uma linha
 * embaixo do nome e **desenhar a identidade**, que é o que U27 pediu.
 *
 * **O que continua de fora é tudo que receba foco.** A razão de antes não
 * mudou: a linha do roster já tem um botão do produto — o nome, que abre a
 * moderação —, e um `botao` de MOD ao lado dele dividiria a ordem de tabulação
 * e a área de toque de um controle do produto com um terceiro. `campo`,
 * `escolha`, `textoLongo`, `numero`, `deslizante`, `marca`, `interruptor`,
 * `cor`, `link`, `arquivo`, `formulario` e `abas` ficam fora por isso.
 *
 * `tela` fica de fora por outra: um canvas com arraste dentro de uma lista que
 * rola é o arraste do MOD brigando com a rolagem de quem lê.
 *
 * **Clicar o cartão inteiro é outra coisa, e ela existe.** A substituição de
 * `pessoa.cartao` declara uma ação principal, e quem monta o alvo de clique é
 * o produto — um botão só, com o nome acessível que ele escreve, indo para o
 * comando que ele controla. Ver `mods-contribuicoes.js`.
 */
const FORMAS_DO_CARTAO = Object.freeze(PERFIS_DE_RENDER.cartao.formas);

/**
 * As formas que a API conhece, e a etiqueta que cada uma vira.
 *
 * # O que a API 4 acrescentou, e por quê
 *
 * A lista da API 3 tinha onze formas e descrevia bem um **formulário**: texto,
 * título, lista, campo, escolha, botão. A auditoria de 20/09/2026 mostrou o
 * custo disso — «editar perfil/tema e jogar exige rolar um rodapé» —, e o
 * diagnóstico dela não foi que faltava espaço: foi que faltava **composição**.
 * Uma linha de perfil com retrato sobreposto a uma faixa não é um formulário
 * mais largo; é uma caixa dentro de outra, com posição, recorte e camada.
 *
 * As formas novas são de três tipos:
 *
 * - **composição** (`caixa`, `pilha`, `grade`, `rolagem`, `separador`,
 *   `espaco`): o que permite montar componentes próprios em vez de pedir um
 *   componente novo ao SEELE a cada combinação visual;
 * - **controle** (`textoLongo`, `numero`, `deslizante`, `marca`,
 *   `interruptor`, `cor`, `abas`, `formulario`, `acoes`): o que o §5 do plano
 *   chama de capacidade mínima, e que a auditoria nomeou uma a uma — biografia
 *   multilinha (U20), seletor de cor com amostra (U23), abas na gestão (U12);
 * - **apresentação de pessoa** (`retrato`, `distintivo`, `link`): o que U27
 *   pediu para o PERFIS poder **substituir** a identidade em vez de escrever
 *   uma linha embaixo dela.
 *
 * Toda forma nova é uma decisão de API registrada aqui. Uma forma que não está
 * nesta tabela continua sendo recusada e contada — não vira `div` por
 * conveniência.
 */
const FORMAS_DA_REGIAO = Object.freeze({
  // ---- API 3 ----
  texto: "p",
  titulo: "h3",
  linha: "div",
  lista: "ul",
  item: "li",
  campo: "label",
  escolha: "label",
  botao: "button",
  arquivo: "button",
  tela: "canvas",
  midia: "figure",
  // ---- composição (API 4) ----
  caixa: "div",
  pilha: "div",
  grade: "div",
  rolagem: "div",
  separador: "hr",
  espaco: "div",
  // ---- controle (API 4) ----
  formulario: "form",
  acoes: "div",
  abas: "div",
  aba: "section",
  textoLongo: "label",
  numero: "label",
  deslizante: "label",
  marca: "label",
  interruptor: "label",
  cor: "label",
  // ---- apresentação (API 4) ----
  retrato: "span",
  distintivo: "span",
  link: "button",
});


/** A cor de uma figura, na mesma forma que o tema aceita. */
const COR_DA_FIGURA = /^#[0-9a-f]{6}$/i;

/** As que criam recurso, e por isso passam por contador próprio. */
const FORMAS_COM_TETO = Object.freeze({
  campo: "campos",
  escolha: "campos",
  tela: "telas",
  midia: "midias",
  // Os controles da API 4 contam no mesmo bolso dos campos: são todos caixas
  // de edição com estado, e o teto existe para o custo delas, não para o nome.
  textoLongo: "campos",
  numero: "campos",
  deslizante: "campos",
  marca: "campos",
  interruptor: "campos",
  cor: "campos",
  retrato: "midias",
});

/**
 * As formas cujos filhos o MOD declara.
 *
 * As outras — campo, tela, mídia — **são donas do que têm dentro**: a caixa e o
 * rótulo de um campo, o tocador de uma mídia. Reconciliar `dentro` nelas
 * apagava exatamente esses nós, porque a declaração não os menciona e a
 * reconciliação tira o que sobra. O campo nascia sem caixa, e sem caixa não há
 * o que focar — foi a bancada da região que pegou, na primeira execução.
 */
const FORMAS_COM_FILHOS = Object.freeze(
  new Set([
    "texto", "titulo", "linha", "lista", "item", "botao", "arquivo",
    // As formas de composição existem **para** ter filhos: são elas que fazem
    // um MOD montar um componente próprio em vez de pedir um ao SEELE.
    "caixa", "pilha", "grade", "rolagem", "formulario", "acoes", "aba",
    "distintivo", "link",
  ]),
);

/**
 * As formas que o renderer trata como caixa de composição e nada mais.
 *
 * Elas não guardam recurso, não escutam evento e não têm conteúdo próprio: o
 * que aparece nelas é o que o MOD declarou dentro. A distinção existe para
 * `criar` não precisar de um `case` vazio para cada uma.
 */
const FORMAS_DE_CAIXA = Object.freeze(
  new Set(["caixa", "pilha", "grade", "rolagem", "acoes", "espaco", "separador", "distintivo"]),
);

/** A fonte identifica o recurso; repintar texto não deve reiniciar uma imagem. */
function fonteDaMidia(plano) {
  // No retrato, a citação também é fonte: o mesmo nó que passa a citar outra
  // pessoa (`pessoa`, D-api-9), ou a capa em vez do avatar, troca de imagem.
  return plano.forma === "midia" || plano.forma === "retrato"
    ? JSON.stringify([plano.no.fonte ?? null, plano.no.doServidor ?? null, plano.no.daPessoa ?? null, plano.no.pessoa ?? null])
    : plano.no.fundoDeMidia ? JSON.stringify(plano.no.fundoDeMidia) : undefined;
}

/**
 * **A pessoa que uma citação nomeia** (`pessoa`; D-api-9): um id inteiro, ou o
 * texto dele. `undefined` quando a citação não nomeia ninguém, e vale a pessoa
 * do destino; `null` quando nomeia mal, e a citação fica sem imagem.
 *
 * @param {object} fonte O `fundoDeMidia`, ou o nó do `retrato`.
 * @returns {string | null | undefined}
 */
function pessoaNomeada(fonte) {
  if (!fonte || !Object.hasOwn(fonte, "pessoa")) return undefined;
  const pessoa = fonte.pessoa;
  if (typeof pessoa === "number" && Number.isSafeInteger(pessoa) && pessoa >= 0) return String(pessoa);
  if (typeof pessoa === "string" && /^\d{1,20}$/.test(pessoa)) return pessoa;
  return null;
}

/**
 * Os papéis que um `arquivo` pode pedir, e o que cada um filtra no seletor.
 *
 * **O filtro é orientação, não fronteira.** A extensão é texto que quem
 * escolheu digitou; o papel de verdade sai dos bytes, do lado do Rust, e é ele
 * que decide se o arquivo é aceito. O que estas listas fazem é não mostrar
 * quarenta JSONs a quem foi pedir um retrato — que foi o que a auditoria de
 * 20/09/2026 observou no seletor de avatar do PERFIS.
 */
const PAPEIS_DE_ARQUIVO = Object.freeze({
  imagem: Object.freeze(["png", "jpg", "jpeg", "webp", "gif"]),
  som: Object.freeze(["wav", "mp3", "ogg", "flac", "m4a"]),
  // O `.mrpack` do Modrinth (API 8 parte 6): conferido pelos bytes no Rust (um
  // zip com `modrinth.index.json` na raiz), até 64 MiB, só para quem o pede.
  pack: Object.freeze(["mrpack"]),
});

/**
 * As tiras (`role=tablist`) de cada `abas`, e a volta. Quase sempre elas são o
 * primeiro filho do nó; no diálogo largo, as do primeiro nível moram na coluna
 * da esquerda, como a navegação das Configurações (`mods-superficies.js`).
 */
const TIRAS_DAS_ABAS = new WeakMap();
const ABAS_DAS_TIRAS = new WeakMap();

/** Como cada papel se diz na tela, ao lado do botão: «(som · até 8 MB)». */
const NOMES_DOS_PAPEIS = Object.freeze({ imagem: "imagem", som: "som", pack: "modpack" });

/** O teto do pack (`seele_proto::pack::TETO_DO_PACK`). */
const TETO_DO_PACK = 64 * 1024 * 1024;

/**
 * Os papéis que este `arquivo` pede, dentro dos que a API conhece.
 *
 * Sem declaração, os dois: é o comportamento que os pacotes já publicados têm,
 * e mudá-lo silenciosamente faria um MOD da API 3 parar de conseguir escolher.
 */
function papeisDeArquivo(no) {
  const pedidos = Array.isArray(no?.tipos) ? no.tipos : [];
  const validos = pedidos
    .map((t) => String(t))
    .filter((t) => Object.hasOwn(PAPEIS_DE_ARQUIVO, t));
  return validos.length ? [...new Set(validos)] : [];
}

/** O teto de bytes que este `arquivo` declara, dentro do que o produto aceita. */
function tetoDeArquivo(no) {
  const n = Number(no?.limiteDeBytes);
  if (!Number.isFinite(n) || n <= 0) return 0;
  const teto = papeisDeArquivo(no).includes("pack") ? TETO_DO_PACK : LIMITES_DA_REGIAO.bytesDeMidia;
  return Math.min(Math.round(n), teto);
}

/** O texto de um rótulo declarado por `rotulo` ou por `dentro`, quando é texto. */
function textoDoRotulo(no) {
  if (typeof no?.rotulo === "string" && no.rotulo) return no.rotulo.slice(0, 120);
  if (typeof no?.dentro === "string") return no.dentro.slice(0, 120);
  return "";
}

/**
 * O que o produto precisa saber antes de abrir o seletor do sistema.
 *
 * Três coisas, e as três são de quem escolhe: **para quê** (o título do
 * diálogo deixa de ser «Escolha um arquivo para este MOD» e passa a dizer o que
 * o MOD vai fazer com ele), **de que tipo** (o filtro de extensões, que é
 * orientação — a prova continua sendo os bytes) e **até quanto** (recusar antes
 * de ler, e não depois de a memória já ter pago).
 *
 * **A finalidade é cortada em 200 pontos de código**, e não por índice, como a
 * chave do campo (`ef707c7`): ela atravessa a ponte até um `Option<String>` do
 * Rust, e metade de um par substituto na posição 200 é uma cadeia que o
 * `serde_json` recusa — o pedido inteiro voltava recusado, e o seletor nem
 * abria.
 */
function pedidoDeArquivo(no) {
  const papeis = papeisDeArquivo(no);
  return {
    finalidade: typeof no?.finalidade === "string" ? [...no.finalidade].slice(0, 200).join("") : "",
    papeis,
    extensoes: papeis.flatMap((p) => [...PAPEIS_DE_ARQUIVO[p]]),
    limiteDeBytes: tetoDeArquivo(no),
  };
}

/**
 * O motivo de uma falha de mídia, em texto.
 *
 * A recusa do Rust chega como `{ Recusado: { motivo } }`, e não como `Error`:
 * `String(falha?.message ?? falha)` a escrevia «[object Object]», no evento do
 * MOD e agora também no registro. Um `Error` da própria janela continua saindo
 * pela mensagem.
 */
function motivoDaFalha(falha) {
  if (typeof falha?.Recusado?.motivo === "string") return falha.Recusado.motivo;
  if (typeof falha?.message === "string") return falha.message;
  return String(falha);
}

/**
 * O nome com que o Rust recusa o som que, decodificado, passa do teto do som
 * (`SOM_GRANDE_DEMAIS_DECODIFICADO`, em `main.rs`). Os números vêm depois dele,
 * no mesmo `motivo`.
 */
const SOM_GRANDE_DEMAIS_DECODIFICADO = "som-grande-demais-decodificado";

/**
 * O motivo da recusa do Rust ao som grande demais decodificado, ou `null`.
 *
 * **É o teto do som, e não uma falha de carga** (P49-7a): o Rust leu um piso
 * do cabeçalho e recusou antes de servir o som que a janela recusaria depois
 * de decodificá-lo — e de alocá-lo inteiro. Só a recusa do Rust conta, pelo
 * formato com que ela chega: um `Error` da própria janela com as mesmas
 * palavras não é ela.
 */
function recusaDoSomGrandeDemais(falha) {
  const motivo = falha?.Recusado?.motivo;
  return typeof motivo === "string" && motivo.startsWith(SOM_GRANDE_DEMAIS_DECODIFICADO) ? motivo : null;
}

/**
 * **A mídia como a recebe quem só mostra imagem** (M5 da revisão do K4).
 *
 * O som do servidor do MOD que o Rust recusa pelo teto do som chega
 * rejeitado, antes de o papel chegar à janela. Para quem toca, é o teto do som
 * (`recusarPeloTetoDoSom`). Para o fundo, o retrato, o fundo de uma tela e o
 * avatar contribuído (`avatarContribuido`, em `base.js`), que só mostram
 * imagem, ele continua sendo o que era antes da recusa — um som —, e o
 * «precisa ser imagem» de cada um vem antes da recusa do som: o que o MOD
 * ouve de cada lugar é contrato da API, e a recusa nova não o muda.
 *
 * O som chega a eles só com o papel, que é tudo o que cada um lê antes de
 * recusar o que não é imagem.
 *
 * @param {Promise<object> | null} vindo O pedido da mídia, ou nada.
 * @returns {Promise<object> | null | undefined}
 */
function soImagem(vindo) {
  return vindo?.catch((falha) => (recusaDoSomGrandeDemais(falha) === null
    ? Promise.reject(falha)
    : { papel: "som" }));
}

/**
 * Os argumentos de `dono.carregarMidiaDoServidor` para uma mídia declarada com
 * `doServidor`: o canal, o pedido, e o campo da resposta que traz o base64.
 *
 * Um lugar só, porque são dois que pedem: a montagem de toda mídia
 * (`montarMidia`), e o pedido de tocar do som de uma contribuição que um
 * destino tomou sem ter guardado o `data:` (`RegiaoDeMod#carregarSom`).
 *
 * @param {{ canal?: *, pedido?: object, campo?: string }} doServidor
 * @returns {[number, object, string]}
 */
function pedidoAoServidor(doServidor) {
  return [
    Number(doServidor.canal) || 0,
    doServidor.pedido ?? {},
    // Qual campo da resposta traz o base64. O nome é do MOD, não do
    // produto: ditar um faria todo servidor existente renomear o dele.
    typeof doServidor.campo === "string" && doServidor.campo ? doServidor.campo : "bytes",
  ];
}

/**
 * Prova que uma imagem abre, antes de alguém a dar por pronta.
 *
 * **O sniff do Rust só lê o cabeçalho** (pendência 51, item 7). Bytes com o
 * começo de um PNG e o corpo corrompido chegam aqui com o papel `imagem`, cabem
 * no teto, e só o decodificador do navegador os recusa. O `<img>` da mídia
 * avisa por `error`; o do retrato não tinha o ouvinte, e um fundo pintado por
 * CSS, um `drawImage` e um avatar de `background-image` não têm por onde
 * avisar — a imagem ficava «pronta» num quadrado vazio, sem uma linha no
 * registro, no evento do MOD ou na aba.
 *
 * Quem chama devolve esta promessa de dentro do `then` da busca e encadeia
 * `.then(aplicar, recusar)`: a recusa do `decode()` cai em `recusar`, junto com
 * a da busca, com um motivo em palavra — o do navegador (`EncodingError`) é
 * dele, e diz pouco a quem escreve o MOD. O que lança em `aplicar` não é
 * recusa, e cai no `.catch` do fim (`RegiaoDeMod#dizerTropecoDaMidia`). Mesmo
 * `uri`, mesmo `img-src`: nada na política da janela muda.
 *
 * @param {string} uri O `uri` que a ponte de mídia devolveu.
 * @returns {Promise<HTMLImageElement>} A imagem decodificada — a do fundo de
 *   tela é pintada com ela mesma.
 */
/**
 * O que esta casca pintou no fundo de cada caixa de MOD (`fundoDeMidia`): o
 * `data:` da imagem, guardado **ao lado** do elemento.
 *
 * É a regra de `pintarOFundo` (`tela-sessao.js`), aqui: escrever um `data:` no
 * estilo faz a janela reler o texto inteiro (37 ms por elemento com 10 MB,
 * medido em 10/11/2026), e ler o estilo de volta para comparar devolveria o
 * mesmo texto enorme. A comparação é com esta anotação.
 */
const fundosDeMidiaPintados = new WeakMap();

/**
 * **Põe a imagem de fundo de uma caixa de MOD, e só quando ela mudou.** A
 * citação `daPessoa` reaplica o fundo a cada troca de imagem da pessoa citada
 * (`seele-mods-citacao`), e a imagem que volta é quase sempre a mesma.
 *
 * @param {HTMLElement} elem A caixa.
 * @param {string | null} uri O `data:` da imagem, ou `null` para tirá-la.
 * @returns {boolean} Se o estilo foi escrito.
 */
function pintarOFundoDeMidia(elem, uri) {
  if ((fundosDeMidiaPintados.get(elem) ?? null) === (uri || null)) return false;
  if (uri) {
    elem.style.backgroundImage = `linear-gradient(90deg, rgba(5,4,3,.88), rgba(5,4,3,.4)), url("${uri}")`;
    elem.style.backgroundSize = "cover";
    elem.style.backgroundPosition = "center";
    fundosDeMidiaPintados.set(elem, uri);
  } else {
    elem.style.backgroundImage = "";
    fundosDeMidiaPintados.delete(elem);
  }
  return true;
}

function provarImagem(uri) {
  const imagem = new Image();
  imagem.src = uri;
  return imagem.decode().then(
    () => imagem,
    () => {
      throw new Error("a imagem não decodificou");
    },
  );
}

/**
 * Uma região montada, com os recursos dela.
 *
 * O dono é o par `(instancia, geracao)`, e não o `id` do MOD: um MOD pode ser
 * recarregado dentro da mesma sessão, e o que a região de antes segurava não
 * pertence à instância de agora.
 */
class RegiaoDeMod {
  /** O contador que dá escopo único a cada raiz montada nesta janela. */
  static serieDeEscopo = 0;

  /**
   * **O contrato do dono, inteiro.** O do produto é `donoDaRegiao`, em
   * `base.js`; os laboratórios dos MODs publicados carregam este arquivo com um
   * dono deles, e é por eles que a lista diz o que pode faltar.
   *
   * Obrigatórios — sem um deles, o caminho que o chama lança:
   * - `podeFalar()`: esta instância ainda é a deste MOD, e a sessão é a de pé.
   *   Perguntado depois de cada espera, antes de montar o que chegou.
   * - `falar(dados)`: um evento para o MOD.
   * - `carregarMidia(caminho)` e `carregarMidiaDoServidor(canal, pedido,
   *   campo)`: a mídia do pacote e a do servidor do MOD, com o papel e os bytes.
   * - `bytesDoSom(caminho)`: os bytes crus de um som do pacote, para o WebAudio.
   *   Sem ele, todo som do pacote chega ao MOD como `falhou`, com o motivo
   *   «o dono desta região não oferece bytesDoSom» (ver `carregarSom`).
   * - `escolherArquivo(pedido)`: o seletor da forma `arquivo`.
   * - `abrirEndereco(url, chave)`: o endereço de um `link`, fora da janela.
   *
   * Opcionais — sem um deles, a região segue:
   * - `instancia`, com `registrar(porque, descartar)`: cada recurso que a região
   *   monta também fica na instância, para sair quando ela sai. Sem ela, só a
   *   região solta o que montou.
   * - `anotarRecusa(texto)`: a linha do `seele.log` de cada mídia recusada. Sem
   *   ela, ou com uma que lança, a recusa continua dita ao MOD pelo evento (ver
   *   `dizerRecusaDeMidia`).
   * - `midiaMudou()`: o aviso, para o diagnóstico, de que o estado de alguma
   *   mídia mudou.
   * - `imagemDaPessoa(qual, pessoaId)`: a imagem já carregada de uma pessoa
   *   (`'avatar'` ou `'capa'`), para a citação `daPessoa` (rascunho da API 6,
   *   §4; tarefa 6, Step 4b) — uma promessa de `{ papel, bytes: 0, uri }`, ou de
   *   `null`. Sem ela, a citação fica sem imagem, sem erro.
   * - `estaNaSessao(pessoaId)`: se a pessoa que uma citação nomeia (`pessoa`,
   *   D-api-9) está na sessão, pelo retrato. Sem ela, a citação com `pessoa`
   *   fica sem imagem.
   *
   * O do produto também leva `geracao`, que a região não lê: quem confere a
   * geração é `podeFalar`.
   *
   * @param {string} id `autor/nome`.
   * @param {object} dono O dono, como descrito acima.
   * @param {Element} raiz O elemento onde esta região desenha.
   */
  constructor(id, dono, raiz, perfil = PERFIS_DE_RENDER.regiao) {
    this.id = id;
    this.dono = dono;
    this.raiz = raiz;
    /** Segundo destino do mesmo renderer, para ações fixas de um diálogo. */
    this.rodape = null;
    /** Qual orçamento e quais formas valem aqui — ver `PERFIS_DE_RENDER`. */
    this.perfil = perfil;
    /**
     * O escopo desta raiz, para as classes do MOD alcançarem **só ela**.
     *
     * Um número por raiz, e não o `id` do MOD: duas superfícies do mesmo MOD
     * com a classe `cartao` precisam de folhas separadas, senão a página
     * reescreveria o diálogo ao trocar uma cor.
     */
    this.escopo = `mod-${(RegiaoDeMod.serieDeEscopo += 1)}`;
    if (raiz) raiz.dataset.escopoDeMod = this.escopo;
    /**
     * **Os nós que citam uma imagem da pessoa do destino** (`daPessoa`), por
     * elemento: o ponto citado e como reaplicar. A troca da foto ou da capa
     * (o `atualizar` da contribuição, R7 do PERFIS) os alcança pelo evento
     * `seele-mods-citacao`; sem isto o cartão ficava com a imagem velha até a
     * sessão remontar (o achado do PERFIS, 15/10). O ouvinte só existe
     * enquanto há citação: a região que não cita não paga nada.
     */
    this.citados = new Map();
    this.aoTrocarACitacao = (evento) => {
      const { ponto, pessoa } = evento?.detail ?? {};
      if (this.solta) return;
      // A pessoa de cada nó: a que ele nomeia (D-api-9), ou a do destino.
      for (const citado of Array.from(this.citados.values())) {
        const de = citado.pessoa ?? this.pessoaDoDestino ?? "";
        if (citado.ponto === ponto && String(de) === String(pessoa ?? "")) citado.reaplicar();
      }
    };
    /** A folha de classes desta raiz, montada sob demanda. */
    this.folha = null;
    this.textoDaFolha = "";
    /** O que cada elemento segura, para soltar quando ele sai. */
    this.recursos = new Map();
    this.fontesDeMidia = new WeakMap();
    /** Quantos de cada forma com teto estão de pé. */
    this.contagem = { campos: 0, telas: 0, midias: 0, midiasDeCartao: 0 };
    // **As regras declaradas dos campos** (rascunho da API 6, §5; tarefa 7,
    // Step 6a): o que cada campo declara, a frase do produto quando uma regra
    // é violada no envio, e o `erro` que o MOD declarou — os dois erros
    // convivem, e o do produto vale até a pessoa mexer no campo.
    this.regrasDoCampo = new WeakMap();
    this.errosDoProduto = new WeakMap();
    this.errosDoMod = new WeakMap();
    // E a recusa do servidor de volta ao campo (Step 6b), que também vale até
    // a pessoa mexer nele.
    this.errosDoServidor = new WeakMap();
    // O valor inicial de cada campo, para o `sujo` derivado (Step 6c): o
    // `inicial` declarado — o gravado —, ou o valor da montagem.
    this.iniciais = new WeakMap();
    // A consequência que um botão destrutivo declara em `confirmar` (Step 6d).
    this.confirmacoes = new WeakMap();
    // A caixa que vale por cada campo — o `input`, o `textarea`, o `select`, o
    // hexadecimal da cor —, e as cores com o hexadecimal pela metade (Step 6e).
    this.caixasDoCampo = new WeakMap();
    this.coresIncompletas = new WeakSet();
    // Os formulários em progresso, que não enviam de novo (Step 6f), e quem
    // sai pela saída do produto quando o secundário é apertado: a superfície
    // dá o gancho (`aoCancelar`); sem ele, não há secundário.
    this.formulariosEmProgresso = new WeakSet();
    this.aoCancelar = null;
    /** Bytes de mídia montados nesta região. */
    this.bytesDeMidia = 0;
    /** Bytes de mídia montados nos cartões, contados à parte. */
    this.bytesDeCartao = 0;
    /**
     * Bytes de som decodificado de pé nesta região, e nos cartões. O som conta
     * duas vezes: o arquivo, em `bytesDeMidia`, e o que o WebAudio segura,
     * aqui. Ver `LIMITES_DA_REGIAO.bytesDeSomDecodificado`.
     */
    this.bytesDeSomDecodificado = 0;
    this.bytesDeSomDeCartao = 0;
    /**
     * A conta do MOD inteiro, que esta região divide com os outros lugares da
     * mesma instância. Ver `LIMITES_DO_MOD.bytesDeSomDecodificado`.
     */
    this.somDoMod = contaDoSomDoMod(dono);
    /** Quantos nós a última montagem recusou, por teto. */
    this.recusados = 0;
    /**
     * **O que ela recusou**, até `TETO_DA_AMOSTRA` (`nos-recusados`;
     * D-api-8): `{ motivo, chave?, forma?, propriedade?, tipo? }`. A conta
     * dizia quantos e o `seele.log` dizia por quê; o MOD recebia só a conta.
     */
    this.amostraDeRecusados = [];
    /** Onde cada figura ficou em cada tela, para o toque saber o que pegou. */
    this.acertoDaTela = new Map();
    /**
     * Em que pé está cada mídia de pé nesta região, para o diagnóstico ler.
     *
     * `Map<Element, { situacao, motivo, cartao }>`. A região já sabia tudo
     * isto — `data-estado` na figura, o evento para o MOD, a linha de recusa
     * no registro — e não contava a ninguém de fora: «quem pinta cada lugar»,
     * na gestão de MODs, pergunta aqui. Ver `anotarMidia`.
     */
    this.estadosDeMidia = new Map();
    /**
     * O som de cada mídia, e o `tocando` que o MOD declarou por último.
     *
     * `Map<Element, { tocador, tocar, recusar, declarado, quer, terminou, cartao,
     * montagem, adiado, carregando, recusa }>`.
     * À parte do nó porque o som chega depois dele — bytes e decodificação são
     * duas voltas —, e o MOD pode ter mudado de ideia nesse meio tempo.
     * `tocar` é o do tocador com a recusa já amarrada, e `recusar` é essa
     * recusa (ver `montarSom`); `terminou` diz se o último aviso dele foi o fim
     * natural do som; `cartao`, se ele mora num cartão ou num destino de
     * contribuição. Ver `aplicarTocando` e `calarSonsForaDaTela`.
     *
     * Os três seguintes são do som de uma contribuição, que espera para carregar:
     * `montagem` é o que `montarSom` recebeu (`{ plano, estado, origem }`, e a
     * recusa amarrada, `recusou`), guardado para o som ser carregado depois, ou
     * de novo — sem o `data:` do servidor, salvo no destino que tomou o som e
     * enquanto o som espera o pedido de tocar (ver `montarSom`); `adiado` é
     * essa mesma montagem
     * enquanto o som de uma contribuição assentou sem tocador e espera o
     * pedido de tocar, ou a marca dos sons (ver `pedirParaTocar` e
     * `tomarOsSonsDevolvidos`); `carregando` diz que os bytes ou a
     * decodificação desse pedido estão a caminho (`pedirParaTocar`).
     *
     * `recusa` é a de um som que não chegou a tocador — `{ figura, motivo }`,
     * com a figura «falhou» ou «cheia» (`falharOSom`, e o teto em
     * `carregarSom`) —: numa contribuição, ela passa ao destino que tomar a
     * marca, e o som não volta a «pronta» ali (`herdarOSom`).
     */
    this.somDaMidia = new Map();
    /**
     * Quando este renderer é **um dos destinos de uma contribuição**: se algum
     * deles segura os sons dela agora — `{ tomados }`, o mesmo objeto para
     * todos (`montarContribuicao`, em `base.js`); `null` fora de uma. Quando
     * um destino a devolve, o objeto ganha `devolvidos` — a bandeira que abre a
     * segunda volta da varredura de `base.js` — e `herdados`, o que o destino
     * que saiu diz dos sons dela. Ver `montarSom`, `devolverOsSons` e
     * `tomarOsSonsDevolvidos`.
     */
    this.sonsDaContribuicao = null;
    /** Se foi este destino que tomou os sons da contribuição. */
    this.tomouOsSons = false;
    /**
     * O que este destino herdou do destino que devolveu a marca, até cada som
     * chegar aqui: `{ lugares, tocavam, recusados }`, os lugares dos sons que
     * aquele destino segurava e, deles, os que tocavam quando o lugar saiu da
     * tela e os que tinham sido recusados, com a figura e o motivo (ver
     * `devolverOsSons` e `herdarOSom`); `null` quando a marca não veio de uma
     * devolução, ou quando todos os sons dela já chegaram.
     */
    this.herdados = null;
    /** Já está solta? Soltar duas vezes não pode soltar o que não é dela. */
    this.solta = false;
  }

  /**
   * Monta o que o MOD declarou, **reaproveitando o que já está lá**.
   *
   * É aqui que mora a atualização incremental. A versão anterior chamava
   * `replaceChildren`, e isso significa que **todo** nó saía do documento e
   * voltava: um campo em edição perdia o foco, o cursor, a seleção e o que
   * estava sendo composto por um IME a cada atualização que o MOD mandasse. Um
   * MOD que redesenha a cada tecla era, por construção, um MOD em que não se
   * consegue digitar.
   *
   * @param {*} conteudo O que o MOD declarou.
   * @returns {number} Quantos nós foram recusados por teto.
   */
  /**
   * Conta uma recusa, e a guarda na amostra enquanto ela tem lugar. `quantos`
   * conta várias de uma vez, com a mesma descrição.
   */
  anotarRecusado(motivo, campos = {}, quantos = 1) {
    this.recusados += quantos;
    for (let i = 0; i < quantos && this.amostraDeRecusados.length < TETO_DA_AMOSTRA; i += 1) {
      this.amostraDeRecusados.push({ motivo, ...campos });
    }
  }

  aplicar(conteudo) {
    if (this.solta) return 0;
    this.recusados = 0;
    this.amostraDeRecusados = [];
    // Os recusados **por teto**, à parte dos recusados por forma: é o que
    // separa «não coube» de «não entra aqui» no aviso ao MOD.
    this.foraDoTeto = 0;
    const orcamento = { nos: this.perfil.nos };
    const planos = this.planejar(conteudo, 0, orcamento, this.perfil.formas);
    const fixas = [];
    if (this.rodape) {
      // Separar os planos antes de montar mantém o nó no destino entre
      // atualizações. Mover o DOM depois deixava o botão fora da árvore que
      // o reconciliador consultava: ele criava outro e perdia foco e recursos.
      const separar = (lista) => {
        for (let i = 0; i < lista.length; i += 1) {
          const plano = lista[i];
          if (plano.forma === "acoes" && plano.no.fixas === true) {
            if (!plano.no.chave) plano.chave = "acoes-fixas";
            fixas.push(...lista.splice(i, 1));
            return true;
          }
          if (plano.forma === "abas") {
            const abas = plano.dentro.filter((p) => p.forma === "aba");
            const escolhida = String(plano.no.valor ?? abas[0]?.no.chave ?? "");
            const ativa = abas.find((p) => String(p.no.chave ?? "") === escolhida) ?? abas[0];
            if (ativa && separar(ativa.dentro)) return true;
          } else if (FORMAS_COM_FILHOS.has(plano.forma) && separar(plano.dentro)) {
            return true;
          }
        }
        return false;
      };
      separar(planos);
    }
    this.reconciliar(this.raiz, planos, 0, orcamento);
    if (this.rodape) {
      this.reconciliar(this.rodape, fixas, 0, orcamento);
      this.rodape.hidden = fixas.length === 0;
    }
    return this.recusados;
  }

  /**
   * As classes que esta raiz oferece aos nós dela.
   *
   * Compiladas uma vez por declaração e guardadas numa folha **construída**,
   * adotada pelo documento. Recompilar a cada desenho faria o navegador
   * reanalisar a folha a cada tecla digitada num campo.
   *
   * # Por que não é mais um `<style>`
   *
   * Porque um `<style>` criado por script **não aplica nada neste produto**. A
   * CSP do `tauri.conf.json` é `style-src 'self'`, sem `'unsafe-inline'`: o
   * elemento entra na árvore, `sheet` fica `null`, e o navegador escreve no
   * console «Applying inline style violates the following Content Security
   * Policy directive». Nenhuma regra jamais chegou à tela.
   *
   * O efeito era invisível de uma forma cara: as classes existiam na
   * declaração, o teste do laboratório as conferia como texto, e o que não
   * acontecia era o **desenho**. As consultas de contêiner — que é como um
   * editor empilha quando a janela aperta — nunca rodaram, e o reteste de
   * `c4fe3ea` leu o resultado como «a composição desperdiça altura».
   *
   * Uma `CSSStyleSheet` construída não é estilo *inline*: ela não passa por
   * `style-src`, porque não há texto no documento para a política olhar. O
   * conteúdo continua sendo montado por `folhaDeClassesDeMod`, de partes que
   * o validador conferiu — a fronteira é a mesma, e ela nunca foi a CSP.
   *
   * O escopo também não muda: as regras começam por `[data-escopo-de-mod=…]`,
   * que é um atributo desta raiz. Adotar no documento não as deixa alcançar
   * nada além dela.
   */
  declararClasses(classes) {
    if (this.solta || !this.raiz) return 0;
    const conta = { recusados: 0, amostra: [] };
    const texto = folhaDeClassesDeMod(this.escopo, classes, conta);
    // A amostra das classes é a desta declaração (`nos-recusados`).
    this.amostraDeRecusados = conta.amostra.map(({ motivo, campos }) => ({ motivo, ...campos }));
    if (texto === this.textoDaFolha) return conta.recusados;
    this.textoDaFolha = texto;
    if (!texto) {
      this.soltarAFolha();
      return conta.recusados;
    }
    if (!this.folha) {
      try {
        this.folha = new CSSStyleSheet();
      } catch (falha) {
        // Dito, e não engolido: sem folha construível as classes do MOD não
        // desenham, e ele precisa saber por quê em vez de ver nada acontecer.
        console.warn(`MOD ${this.id}: este motor não constrói folhas de estilo`, falha);
        return conta.recusados;
      }
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, this.folha];
      // Registrada como recurso: uma folha que sobrevive à saída pinta a
      // sessão seguinte com as cores da anterior.
      this.dono.instancia?.registrar(
        `${this.id}: a folha de ${this.escopo}`,
        () => this.soltarAFolha(),
      );
    }
    this.folha.replaceSync(texto);
    return conta.recusados;
  }

  /** Tira a folha do documento. Idempotente. */
  soltarAFolha() {
    if (!this.folha) return;
    const minha = this.folha;
    this.folha = null;
    this.textoDaFolha = "";
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((f) => f !== minha);
  }

  /**
   * O que o MOD declarou, virado numa lista de planos — **antes** de virar DOM.
   *
   * Planejar antes de montar é o que faz o teto ser conferido sem custo: um
   * plano é um objeto pequeno, e um nó é layout. Recusar na montagem faria a
   * árvore de dez mil nós ser paga antes de ser negada.
   */
  planejar(no, fundura, orcamento, permitidas = null, posicao = "0") {
    const teto = this.perfil.fundura;
    if (no === null || no === undefined) return [];
    // **O que passa da fundura é recusado, e dito** (`nos-recusados`: «um
    // teto»). Devolver `[]` calado cortava os galhos de baixo de uma árvore
    // funda demais sem que o MOD ouvisse nada — a auditoria do `v6.json`,
    // passo 7. Uma recusa por galho cortado, com a chave dele na amostra; e
    // fora do `foraDoTeto`, que é a conta do orçamento de nós.
    if (fundura > teto) {
      for (const galho of Array.isArray(no) ? no : [no]) {
        if (galho === null || galho === undefined) continue;
        this.anotarRecusado("teto-de-fundura", typeof galho === "object" ? chaveDoNo(galho) : {});
      }
      return [];
    }
    if (Array.isArray(no)) {
      return no.flatMap((um, indice) => this.planejar(
        um, fundura, orcamento, permitidas, `${posicao}.${indice}`,
      ));
    }
    if (typeof no === "string") {
      if (orcamento.nos <= 0) { this.anotarRecusado("teto-de-nos"); this.foraDoTeto += 1; return []; }
      orcamento.nos -= 1;
      return [{ texto: no.slice(0, LIMITES_DA_REGIAO.texto) }];
    }
    if (typeof no !== "object") return [];

    let forma = FORMAS_DA_REGIAO[no.forma] ? no.forma : "";
    // Uma forma que a API não conhece não vira `div` por conveniência: virar
    // seria a gramática crescer sem ninguém decidir.
    //
    // E num cartão, uma forma que a **região** conhece mas o cartão não é
    // recusada do mesmo jeito, e contada: o MOD precisa saber que pôs um botão
    // onde botão não entra, em vez de vê-lo sumir.
    //
    // **E numa região também** (o achado 5 da auditoria): a forma que a API
    // não tem sumia calada fora do cartão, e uma contribuição com ela não
    // dizia nada ao MOD. Uma superfície a recusa antes, pelo nome
    // (`forma-desconhecida`); aqui ela conta, e a amostra diz qual.
    const conhecida = Boolean(forma);
    if (forma && permitidas && !permitidas.has(forma)) forma = "";
    if (!forma) {
      this.anotarRecusado(conhecida ? "forma-fora-do-lugar" : "forma-desconhecida",
        { forma: String(no.forma ?? "").slice(0, 64), ...chaveDoNo(no) });
      return [];
    }
    if (orcamento.nos <= 0) { this.anotarRecusado("teto-de-nos", chaveDoNo(no)); this.foraDoTeto += 1; return []; }
    orcamento.nos -= 1;

    // A chave é o que faz a atualização ser incremental. Sem uma, a posição
    // serve — e um MOD que não dá chave nenhuma continua funcionando, só perde
    // o reaproveitamento quando reordena.
    const chave = typeof no.chave === "string" && no.chave
      ? `k:${no.chave}`
      : `p:${forma}:${posicao}`;
    return [{
      forma,
      chave,
      no,
      // **De quem são os tetos deste nó.** Uma mídia de cartão não conta no
      // orçamento da região, e o contrário também não: os dois desenham em
      // telas diferentes, com números diferentes, e somá-los faria um retrato
      // na lista tirar um som da região sem explicação nenhuma.
      cartao: Boolean(permitidas),
      dentro: this.planejar(no.dentro, fundura + 1, orcamento, permitidas),
    }];
  }

  /**
   * Põe os planos no lugar, mexendo no mínimo.
   *
   * O laço anda pelos filhos que já existem em vez de refazê-los. Um nó que
   * continua no mesmo lugar **não é tocado**, e é nisso que o foco sobrevive:
   * tirar um elemento com foco do documento tira o foco dele, e devolvê-lo
   * depois não o devolve.
   */
  reconciliar(pai, planos, fundura, orcamento) {
    const porChave = new Map();
    for (const filho of Array.from(pai.children)) {
      const chave = filho.dataset?.chave;
      if (chave !== undefined && !porChave.has(chave)) porChave.set(chave, filho);
    }

    let anterior = null;
    for (const plano of planos) {
      let no;
      if (plano.texto !== undefined) {
        // Um nó de texto não tem chave nem foco: a posição basta, e reaproveitá-lo
        // é uma escrita em `data` em vez de um nó novo.
        const candidato = anterior ? anterior.nextSibling : pai.firstChild;
        if (candidato && candidato.nodeType === Node.TEXT_NODE) {
          if (candidato.data !== plano.texto) candidato.data = plano.texto;
          no = candidato;
        } else {
          no = document.createTextNode(plano.texto);
        }
      } else {
        const velho = porChave.get(plano.chave);
        if (velho && velho.dataset.forma === plano.forma
          && this.fontesDeMidia.get(velho) === fonteDaMidia(plano)) {
          porChave.delete(plano.chave);
          no = velho;
          this.atualizar(no, plano);
        } else {
          // Solta o carregamento anterior antes de abrir o novo, inclusive
          // quando a imagem ainda estava em voo ou ocupava o último lugar.
          if (velho) {
            porChave.delete(plano.chave);
            this.soltarSubarvore(velho);
            velho.remove();
          }
          no = this.criar(plano);
          if (!no) { this.anotarRecusado("teto", { forma: plano.forma, ...chaveDoNo(plano.no) }); continue; }
        }
        if (FORMAS_COM_FILHOS.has(plano.forma)) {
          this.reconciliar(no, plano.dentro, fundura + 1, orcamento);
        }
      }
      const atual = anterior ? anterior.nextSibling : pai.firstChild;
      // **Só move o que precisa mover.** `insertBefore` de um nó que já está
      // na posição ainda o remove e reinsere, e remover é o que tira o foco.
      if (atual !== no) pai.insertBefore(no, atual);
      anterior = no;
    }

    // O que sobrou depois do último plano sai, e solta o que segurava —
    // menos o que é do produto (`data-do-produto`), como os botões do
    // formulário (Step 6f): eles moram no fim, e os nós do MOD entram antes.
    let sobra = anterior ? anterior.nextSibling : pai.firstChild;
    while (sobra) {
      const seguinte = sobra.nextSibling;
      if (sobra.nodeType !== Node.ELEMENT_NODE || sobra.dataset.doProduto !== "sim") {
        this.soltarSubarvore(sobra);
        sobra.remove();
      }
      sobra = seguinte;
    }
  }

  /** Monta um nó novo, ou nada quando ele não cabe num teto. */
  criar(plano) {
    // Uma mídia de cartão tem contador e teto próprios: ver `plano.cartao`.
    const classe = plano.cartao && (plano.forma === "midia" || plano.forma === "retrato")
      ? "midiasDeCartao"
      : FORMAS_COM_TETO[plano.forma];
    const limite = classe === "midiasDeCartao"
      ? LIMITES_DO_CARTAO.midias
      : this.perfil[classe];
    if (classe && this.contagem[classe] >= limite) return null;

    // Por `elemento`, que é o construtor desta casa — `createElement` mais
    // `textContent` — e é também por onde o guarda de CSS enxerga as classes
    // que um script aplica. Montar por fora dele põe classe sem regra na tela
    // e nada avisa: foi assim que uma lista inteira perdeu o padding dela.
    const elem = elemento(FORMAS_DA_REGIAO[plano.forma], "regiao-de-mod-parte");
    elem.dataset.chave = plano.chave;
    elem.dataset.forma = plano.forma;
    this.fontesDeMidia.set(elem, fonteDaMidia(plano));
    // A chave que o MOD deu, guardada à parte da chave de reconciliação: é ela
    // que `valoresDoFormulario` lê para montar o envio. Cortada em 120 pontos
    // de código, e não por índice: um corte por índice parte ao meio o par
    // substituto da posição 120, e a chave volta ao MOD terminando em meio
    // caractere. Sem trocar substituto nenhum: ela volta como ele a escreveu.
    if (typeof plano.no.chave === "string" && plano.no.chave) {
      elem.dataset.chaveDoMod = [...plano.no.chave].slice(0, 120).join("");
    }
    if (classe) this.contagem[classe] += 1;

    if (plano.forma === "caixa" && plano.no.fundoDeMidia) this.montarFundoDeMidia(elem, plano);
    switch (plano.forma) {
      case "campo": this.montarCampo(elem, plano); break;
      case "escolha": this.montarEscolha(elem, plano); break;
      case "botao": this.montarBotao(elem, plano); break;
      case "arquivo": this.montarArquivo(elem, plano); break;
      case "tela": this.montarTela(elem, plano); break;
      case "midia": this.montarMidia(elem, plano); break;
      // ---- API 4 ----
      case "formulario": this.montarFormulario(elem, plano); break;
      case "abas": this.montarAbas(elem, plano); break;
      case "textoLongo": this.montarTextoLongo(elem, plano); break;
      case "numero": this.montarNumero(elem, plano); break;
      case "deslizante": this.montarDeslizante(elem, plano); break;
      case "marca":
      case "interruptor": this.montarMarca(elem, plano); break;
      case "cor": this.montarCor(elem, plano); break;
      case "retrato": this.montarRetrato(elem, plano); break;
      case "link": this.montarLink(elem, plano); break;
      default: break;
    }
    this.atualizar(elem, plano);
    return elem;
  }

  /** Reescreve o que mudou num nó que já existe. */
  atualizar(elem, plano) {
    // **Estilo e classe primeiro, e para toda forma.** Eles são a parte da API
    // 4 que não é uma forma nova: um `texto` com `estilo` é a diferença entre
    // «o MOD escreve o nome» e «o MOD apresenta a identidade» — que foi o que
    // U27 disse faltar.
    //
    // O que o validador não reconhecer é contado como recusa, pela regra de
    // sempre: um MOD que escreveu `corDeFundo` em vez de `fundo` descobre onde
    // escreveu, em vez de ver a cor não aparecer e não saber por quê.
    if (plano.no.estilo) {
      const conta = { recusados: 0, amostra: [] };
      aplicarEstiloDeMod(elem, plano.no.estilo, conta);
      for (const recusa of conta.amostra) this.anotarRecusado(recusa.motivo, { ...chaveDoNo(plano.no), ...recusa.campos });
      this.recusados += conta.recusados - conta.amostra.length;
    } else if (elem.dataset.estiloDeMod) {
      // O estilo saiu da declaração: o que ele escreveu sai da tela junto.
      aplicarEstiloDeMod(elem, null);
    }
    this.vestirClasses(elem, plano.no.classe);
    const rotuloAcessivel = typeof plano.no.nomeAcessivel === "string"
      ? plano.no.nomeAcessivel.slice(0, 200)
      : "";
    if (rotuloAcessivel) elem.setAttribute("aria-label", rotuloAcessivel);

    switch (plano.forma) {
      case "campo": this.atualizarCampo(elem, plano); break;
      case "escolha": this.atualizarEscolha(elem, plano); break;
      case "botao": this.atualizarBotao(elem, plano); break;
      case "arquivo": this.atualizarArquivo(elem, plano); break;
      case "tela": this.pintarTela(elem, plano); break;
      case "midia": this.atualizarMidia(elem, plano); break;
      // ---- API 4 ----
      case "formulario": this.atualizarFormulario(elem, plano); break;
      case "abas": this.atualizarAbas(elem, plano); break;
      case "aba": this.atualizarAba(elem, plano); break;
      case "textoLongo": this.atualizarTextoLongo(elem, plano); break;
      case "numero": this.atualizarNumero(elem, plano); break;
      case "deslizante": this.atualizarDeslizante(elem, plano); break;
      case "marca":
      case "interruptor": this.atualizarMarca(elem, plano); break;
      case "cor": this.atualizarCor(elem, plano); break;
      case "retrato": this.atualizarRetrato(elem, plano); break;
      case "link": this.atualizarLink(elem, plano); break;
      case "grade": break;
      // **`fixas` precisa chegar ao DOM.**
      //
      // Marcador semântico; o destino é resolvido em aplicar, antes do DOM.
      case "acoes": {
        const fixas = plano.no.fixas === true ? "sim" : "nao";
        if (elem.dataset.fixas !== fixas) elem.dataset.fixas = fixas;
        break;
      }
      default: break;
    }
  }

  /**
   * As classes do MOD num nó, sem tocar nas do produto.
   *
   * `classList` e não `className`: a classe do produto — `regiao-de-mod-parte`
   * — é a régua de espaçamento e o que o guarda de CSS enxerga. Trocar a lista
   * inteira a apagaria, e foi assim que uma lista perdeu o padding dela uma vez.
   */
  vestirClasses(elem, declarado) {
    const querem = classesDeMod(declarado);
    const tinham = elem.dataset.classesDeMod ? elem.dataset.classesDeMod.split(" ") : [];
    for (const antiga of tinham) {
      if (antiga && !querem.includes(antiga)) elem.classList.remove(antiga);
    }
    for (const nova of querem) elem.classList.add(nova);
    if (querem.length) elem.dataset.classesDeMod = querem.join(" ");
    else delete elem.dataset.classesDeMod;
  }

  /** O botão, com a variante que o MOD pediu e o estado de ação em curso. */
  atualizarBotao(elem, plano) {
    elem.disabled = plano.no.desligado === true || plano.no.emProgresso === true;
    const consequencia = typeof plano.no.confirmar === "string" ? plano.no.confirmar.trim().slice(0, 300) : "";
    if (consequencia) this.confirmacoes.set(elem, consequencia);
    else this.confirmacoes.delete(elem);
    const variantes = ["primaria", "secundaria", "perigo", "discreta"];
    const variante = variantes.includes(plano.no.variante) ? plano.no.variante : "secundaria";
    if (elem.dataset.variante !== variante) elem.dataset.variante = variante;
    // **«Em progresso» é um estado da ação, e não um botão desligado.** §7 do
    // plano: «Botão em progresso impede duplicata conforme regra da operação;
    // mantém feedback visual imediato.» Sem o atributo, um clique duplo vira
    // duas campanhas e a pessoa não vê nada acontecer entre os dois.
    if (plano.no.emProgresso === true) {
      elem.dataset.progresso = "sim";
      elem.setAttribute("aria-busy", "true");
    } else {
      delete elem.dataset.progresso;
      elem.removeAttribute("aria-busy");
    }
    // Por que está indisponível, quando o MOD souber dizer.
    const porque = typeof plano.no.porqueIndisponivel === "string"
      ? plano.no.porqueIndisponivel.slice(0, 200)
      : "";
    if (porque && elem.disabled) elem.title = porque;
    else if (elem.title && elem.dataset.forma === "botao") elem.removeAttribute("title");
  }

  // ------------------------------------------------------------ campo

  /**
   * Um campo editável: rótulo, caixa, e o que a pessoa escreve indo ao MOD.
   *
   * O `<label>` é o nó com chave, e a `<input>` mora dentro: o rótulo precisa
   * estar amarrado à caixa para quem navega por leitor de tela, e amarrar por
   * `for`/`id` exigiria um `id` global escolhido por um MOD.
   */
  montarCampo(elem, plano) {
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    const caixa = elemento("input", "regiao-de-mod-caixa");
    caixa.type = "text";
    caixa.maxLength = LIMITES_DA_REGIAO.valorDoCampo;
    elem.append(rotulo, caixa);
    const aoDigitar = () => {
      this.aoMexerNoCampo(elem, caixa);
      this.dono.falar({
        nome: "campo",
        chave: plano.no.chave ?? "",
        valor: caixa.value.slice(0, LIMITES_DA_REGIAO.valorDoCampo),
      });
    };
    caixa.addEventListener("input", aoDigitar);
    this.guardar(elem, `campo ${plano.chave}`, () => {
      caixa.removeEventListener("input", aoDigitar);
      this.contagem.campos -= 1;
    });
  }

  /**
   * O rótulo e o valor, e **o valor só quando a caixa não está sendo usada**.
   *
   * Reescrever `value` numa caixa com foco move o cursor para o fim e apaga a
   * seleção, mesmo quando o texto é igual ao que já estava. Um MOD que ecoa o
   * que recebe — que é o que um MOD que grava no servidor faz — tornaria a
   * digitação impossível a partir da segunda letra.
   */
  atualizarCampo(elem, plano) {
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    const caixa = elem.querySelector(".regiao-de-mod-caixa");
    if (!rotulo || !caixa) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    this.marcarValidade(elem, caixa, plano);
    this.pintarContador(elem, caixa);
    if (this.protegida(caixa, plano)) return;
    const valor = typeof plano.no.valor === "string"
      ? plano.no.valor.slice(0, LIMITES_DA_REGIAO.valorDoCampo)
      : "";
    if (caixa.value !== valor) {
      caixa.value = valor;
      this.pintarContador(elem, caixa);
    }
  }

  // ------------------------------------------------------------ escolha

  /**
   * Uma escolha entre opções que o MOD declara.
   *
   * **Não é um campo com validação.** Um campo aceita qualquer texto e o MOD
   * precisa conferir; aqui o produto só deixa sair um dos valores declarados, e
   * é isso que faz uma paleta, uma fonte ou uma densidade não precisarem de
   * conferência do outro lado.
   */
  montarEscolha(elem, plano) {
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    const caixa = elemento("select", "regiao-de-mod-escolha");
    elem.append(rotulo, caixa);
    const aoTrocar = () => {
      this.aoMexerNoCampo(elem, caixa);
      this.dono.falar({
        nome: "escolha",
        chave: plano.no.chave ?? "",
        valor: caixa.value,
      });
    };
    caixa.addEventListener("change", aoTrocar);
    this.guardar(elem, `escolha ${plano.chave}`, () => {
      caixa.removeEventListener("change", aoTrocar);
      this.contagem.campos -= 1;
    });
  }

  /**
   * As opções e a escolhida — e a escolhida **só quando a caixa não tem foco**.
   *
   * Pela mesma razão do campo: reescrever uma lista aberta a fecha, e quem
   * estava percorrendo as opções com o teclado perde onde estava.
   */
  atualizarEscolha(elem, plano) {
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    const caixa = elem.querySelector(".regiao-de-mod-escolha");
    if (!rotulo || !caixa) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    // O `erro` da escolha, como o do campo (Step 6e).
    this.marcarValidade(elem, caixa, plano);
    if (this.protegida(caixa, plano)) return;

    const opcoes = (Array.isArray(plano.no.opcoes) ? plano.no.opcoes : [])
      .slice(0, LIMITES_DA_REGIAO.opcoes)
      .map((o) => ({
        valor: String(o?.valor ?? "").slice(0, 64),
        dentro: String(o?.dentro ?? o?.valor ?? "").slice(0, 120),
      }));
    // Refeitas só quando mudaram: refazer a lista a cada desenho fecharia a
    // caixa aberta de quem está escolhendo, mesmo sem foco no elemento.
    const assinatura = opcoes.map((o) => `${o.valor}\u0000${o.dentro}`).join("\u0001");
    if (caixa.dataset.opcoes !== assinatura) {
      caixa.dataset.opcoes = assinatura;
      const nos = opcoes.map((o) => {
        const item = elemento("option", "regiao-de-mod-opcao", o.dentro);
        item.value = o.valor;
        return item;
      });
      caixa.replaceChildren(...nos);
    }
    const valor = String(plano.no.valor ?? "");
    if (caixa.value !== valor) caixa.value = valor;
  }

  // ------------------------------------------------------------ botão

  montarBotao(elem, plano) {
    elem.type = "button";
    const aoApertar = () => {
      const falar = () => {
        // **O bilhete de gesto sai do clique, aqui** (API 8, `SeeleUI.tunel`):
        // o clique de quem usa é a prova, e a casca a emite no instante em que
        // o evento sai — depois da confirmação, quando há. Só o MOD com o poder
        // `porta` o recebe; para os outros o evento é o de sempre.
        const gesto = this.dono.emitirGesto?.();
        this.dono.falar({ nome: "botao", chave: plano.no.chave ?? "", ...(gesto ? { gesto } : {}) });
      };
      const consequencia = this.confirmacoes.get(elem);
      if (consequencia) this.confirmarAntes(elem, consequencia, falar);
      else falar();
    };
    elem.addEventListener("click", aoApertar);
    this.guardar(elem, `botao ${plano.chave}`, () => {
      elem.removeEventListener("click", aoApertar);
    });
  }

  /**
   * **A ação destrutiva é confirmada pelo produto** (rascunho da API 6, §5;
   * tarefa 7, Step 6d; o A13 e o B7 do ESTILO): a caixa de confirmação da
   * moderação — a mesma do «FECHAR SEM GRAVAR?» —, com o nome do botão, a
   * consequência que o MOD escreveu e as palavras do produto. O evento só
   * sai no sim; cancelar não manda nada.
   *
   * A caixa é acordada da pilha de inércia enquanto pergunta, como no
   * descarte: com um diálogo modal aberto, ela é irmã do ramo adormecido. Sem
   * a camada de confirmação carregada, a ação **não** sai: uma ação que pede
   * um sim não acontece sem ele.
   */
  confirmarAntes(botao, consequencia, executar) {
    if (typeof abrirConfirmacao !== "function") return;
    const confirmacao = document.getElementById("moderar");
    const readormecer = typeof acordarDaPilha === "function" ? acordarDaPilha(confirmacao) : () => {};
    const nome = (botao.textContent ?? "").trim().slice(0, 60) || "Confirmar";
    abrirConfirmacao(`${nome}?`, `${consequencia} (pedido pelo mod ${this.id})`, nome, () => {
      readormecer();
      if (this.solta) return;
      executar();
    }, readormecer);
  }

  // ------------------------------------------------------------ arquivo

  /**
   * **Escolher um arquivo é um ato de quem usa, e o produto é quem o media.**
   *
   * Um botão, e o seletor do sistema atrás dele. O MOD não lista pasta, não
   * abre caminho e não recebe nome de arquivo: ele recebe um **identificador**
   * e o que o produto provou sobre os bytes — o tipo, saído deles, e o tamanho.
   *
   * É a diferença entre mediar e entregar o disco. Sem o botão, um MOD que
   * precisa de um retrato não tem caminho nenhum; com acesso ao disco, ele tem
   * o caminho errado.
   */
  montarArquivo(elem, plano) {
    elem.type = "button";
    let escolhendo = false;
    const aoApertar = () => {
      // Um seletor de cada vez: dois diálogos abertos pelo mesmo botão é uma
      // janela que quem usa não sabe qual fechar.
      if (escolhendo) return;
      escolhendo = true;
      elem.disabled = true;
      elem.dataset.escolhendo = "sim";
      Promise.resolve(this.dono.escolherArquivo(pedidoDeArquivo(plano.no)))
        .then((escolhido) => {
          // **Cancelar é uma resposta.** Quem fecha o seletor sem escolher faz
          // o MOD receber `null`, e não um silêncio que o deixa esperando.
          this.dono.falar({
            nome: "arquivo",
            chave: plano.no.chave ?? "",
            arquivo: escolhido ?? null,
            // «Não escolhi» e «não deu» são respostas diferentes, e antes elas
            // chegavam iguais: as duas como `arquivo: null`. Um MOD que quisesse
            // dizer «o formato não serve» não tinha como distinguir do silêncio
            // de quem fechou o seletor — e a auditoria pediu cancelamento
            // «neutro e silencioso quando apropriado», que só é possível quando
            // o MOD sabe que foi cancelamento.
            resultado: escolhido ? "escolhido" : "cancelado",
          });
        })
        .catch((falha) => {
          // Na API 6, a recusa pelo nome, com os campos dela (`detectado:
          // 'heic'`); até a 5, o `porque` de antes, com a frase de tela.
          const recusa = this.dono.recusaParaOMod?.(falha) ?? {
            porque: typeof fraseDeErro === "function" ? fraseDeErro(falha) : String(falha?.message ?? falha),
          };
          this.dono.falar({
            nome: "arquivo",
            chave: plano.no.chave ?? "",
            arquivo: null,
            resultado: "falhou",
            ...recusa,
          });
        })
        .finally(() => {
          escolhendo = false;
          delete elem.dataset.escolhendo;
          elem.disabled = plano.no.desligado === true;
        });
    };
    elem.addEventListener("click", aoApertar);
    this.guardar(elem, `arquivo ${plano.chave}`, () => {
      elem.removeEventListener("click", aoApertar);
      // O seletor aberto não some daqui — ele é do sistema —, mas a escolha
      // que voltar encontra a região solta e não fala com ninguém.
      escolhendo = false;
    });
  }

  /**
   * O rótulo, a finalidade e o estado — e **por que isto faltava**.
   *
   * `arquivo` não estava em `FORMAS_COM_FILHOS`, e nem `montarArquivo` nem
   * `atualizarArquivo` escreviam texto: um `<button>` vazio, sem nome
   * acessível, saía na tela. O PERFIS declarava `ENVIAR RETRATO` e
   * `ENVIAR FAIXA` e a auditoria de 20/09/2026 encontrou dois botões em
   * branco, um deles abrindo um seletor genérico que não dizia para quê.
   *
   * Não era um pacote que esqueceu o texto: era o renderer que não tinha
   * caminho nenhum para escrevê-lo. Agora `dentro` reconcilia como no `botao`,
   * e `finalidade` vira o nome acessível completo — que é o que um leitor de
   * tela lê antes de o diálogo do sistema abrir.
   */
  atualizarArquivo(elem, plano) {
    elem.disabled = plano.no.desligado === true;
    const finalidade = typeof plano.no.finalidade === "string"
      ? plano.no.finalidade.slice(0, 200)
      : "";
    const rotulo = textoDoRotulo(plano.no);
    // O nome acessível é o rótulo mais a finalidade quando ela existe: «ENVIAR
    // RETRATO» sozinho não diz que o arquivo vai virar o avatar do perfil.
    const nome = finalidade ? `${rotulo} — ${finalidade}` : rotulo;
    if (nome) {
      if (elem.getAttribute("aria-label") !== nome) elem.setAttribute("aria-label", nome);
      if (elem.getAttribute("title") !== nome) elem.setAttribute("title", nome);
    } else {
      elem.removeAttribute("aria-label");
      elem.removeAttribute("title");
    }
    // Os tipos e o teto ficam legíveis na própria tela, e não só no diálogo do
    // sistema: quem decide se tem o arquivo decide **antes** de abrir o seletor.
    // **Cada papel com o nome dele** (2.0.2): o `p === "som" ? "som" : "imagem"`
    // de antes chamava de «imagem» tudo o que não era som, e o `.mrpack` do
    // MULTIPLAYER saía «(imagem)». O pack sozinho diz também o teto do produto
    // (64 MiB), que vale mesmo sem `limiteDeBytes`: é o que o Rust recusa.
    const papeis = papeisDeArquivo(plano.no);
    const soPack = papeis.length > 0 && papeis.every((p) => p === "pack");
    const teto = tetoDeArquivo(plano.no) || (soPack ? TETO_DO_PACK : 0);
    const exigencia = [
      papeis.length ? papeis.map((p) => NOMES_DOS_PAPEIS[p] ?? "arquivo").join(" ou ") : "",
      teto ? (teto >= 1024 * 1024 ? `até ${Math.round(teto / 1024 / 1024)} MB` : `até ${Math.round(teto / 1024)} KB`) : "",
    ].filter(Boolean).join(" · ");
    if (exigencia) elem.dataset.exigencia = exigencia;
    else delete elem.dataset.exigencia;
  }

  // ------------------------------------------- os controles da API 4
  //
  // Todos seguem a mesma forma dos da API 3, e por um motivo que não é
  // simetria: o que fazia um campo ser utilizável era **não reescrever o
  // valor enquanto a caixa tem foco**. Um MOD que ecoa o que recebe — que é o
  // que um MOD que grava no servidor faz — tornaria a digitação impossível a
  // partir da segunda letra. A regra vale igual para textarea, número,
  // deslizante e cor.

  /**
   * Uma caixa de texto de várias linhas.
   *
   * U20 pediu esta forma pelo nome: «"Sobre mim" é input de uma linha» e
   * «biografia multilinha e prévia». Não era uma escolha do PERFIS — a API 3
   * não tinha como declarar outra coisa.
   */
  montarTextoLongo(elem, plano) {
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    const caixa = elemento("textarea", "regiao-de-mod-area");
    caixa.rows = 4;
    caixa.maxLength = LIMITES_DA_REGIAO.valorDoCampo * 8;
    elem.append(rotulo, caixa);
    const aoDigitar = () => {
      this.aoMexerNoCampo(elem, caixa);
      this.dono.falar({
        nome: "campo",
        chave: plano.no.chave ?? "",
        valor: caixa.value.slice(0, caixa.maxLength),
      });
    };
    caixa.addEventListener("input", aoDigitar);
    this.guardar(elem, `textoLongo ${plano.chave}`, () => {
      caixa.removeEventListener("input", aoDigitar);
      this.contagem.campos -= 1;
    });
  }

  atualizarTextoLongo(elem, plano) {
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    const caixa = elem.querySelector(".regiao-de-mod-area");
    if (!rotulo || !caixa) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    const linhas = Math.min(Math.max(Number(plano.no.linhas) || 4, 2), 24);
    if (caixa.rows !== linhas) caixa.rows = linhas;
    const sugestao = typeof plano.no.sugestao === "string"
      ? plano.no.sugestao.slice(0, 120)
      : "";
    if (caixa.placeholder !== sugestao) caixa.placeholder = sugestao;
    this.marcarValidade(elem, caixa, plano);
    this.pintarContador(elem, caixa);
    if (this.protegida(caixa, plano)) return;
    const valor = typeof plano.no.valor === "string"
      ? plano.no.valor.slice(0, caixa.maxLength)
      : "";
    if (caixa.value !== valor) {
      caixa.value = valor;
      this.pintarContador(elem, caixa);
    }
  }

  /** Um número, com os limites que o MOD declarou e o produto confere. */
  montarNumero(elem, plano) {
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    const caixa = elemento("input", "regiao-de-mod-caixa");
    caixa.type = "number";
    elem.append(rotulo, caixa);
    const aoDigitar = () => {
      // **Vazio é vazio, e não zero.** Um campo apagado no meio da edição não
      // pode virar `0` a caminho do MOD: o MOD gravaria zero.
      const bruto = caixa.value;
      this.aoMexerNoCampo(elem, caixa);
      this.dono.falar({
        nome: "numero",
        chave: plano.no.chave ?? "",
        valor: bruto === "" ? null : Number(bruto),
        texto: bruto,
      });
    };
    caixa.addEventListener("input", aoDigitar);
    this.guardar(elem, `numero ${plano.chave}`, () => {
      caixa.removeEventListener("input", aoDigitar);
      this.contagem.campos -= 1;
    });
  }

  atualizarNumero(elem, plano) {
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    const caixa = elem.querySelector(".regiao-de-mod-caixa");
    if (!rotulo || !caixa) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    for (const [atributo, chave] of [["min", "minimo"], ["max", "maximo"], ["step", "passo"]]) {
      const n = Number(plano.no[chave]);
      if (Number.isFinite(n)) caixa.setAttribute(atributo, String(n));
      else caixa.removeAttribute(atributo);
    }
    this.marcarValidade(elem, caixa, plano);
    if (this.protegida(caixa, plano)) return;
    const valor = plano.no.valor === null || plano.no.valor === undefined
      ? ""
      : String(plano.no.valor);
    if (caixa.value !== valor) caixa.value = valor;
  }

  /** Um deslizante, com o valor legível ao lado — que é o que o torna usável. */
  montarDeslizante(elem, plano) {
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    const caixa = elemento("input", "regiao-de-mod-deslizante");
    caixa.type = "range";
    const lido = elemento("output", "regiao-de-mod-valor");
    elem.append(rotulo, caixa, lido);
    const aoMexer = () => {
      lido.textContent = caixa.value;
      this.aoMexerNoCampo(elem, caixa);
      this.dono.falar({
        nome: "numero",
        chave: plano.no.chave ?? "",
        valor: Number(caixa.value),
      });
    };
    caixa.addEventListener("input", aoMexer);
    this.guardar(elem, `deslizante ${plano.chave}`, () => {
      caixa.removeEventListener("input", aoMexer);
      this.contagem.campos -= 1;
    });
  }

  atualizarDeslizante(elem, plano) {
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    const caixa = elem.querySelector(".regiao-de-mod-deslizante");
    const lido = elem.querySelector(".regiao-de-mod-valor");
    if (!rotulo || !caixa) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    caixa.min = String(Number(plano.no.minimo) || 0);
    caixa.max = String(Number(plano.no.maximo) || 100);
    caixa.step = String(Number(plano.no.passo) || 1);
    if (!this.protegida(caixa, plano)) {
      const valor = String(Number(plano.no.valor) || 0);
      if (caixa.value !== valor) caixa.value = valor;
    }
    if (lido && lido.textContent !== caixa.value) lido.textContent = caixa.value;
    // **Um campo como os outros** (`formularios.erro`: «em toda forma de
    // entrada»; a auditoria do `v6.json`, B4): o erro declarado, o sujo e o
    // `formulario.erros` pela chave.
    this.marcarValidade(elem, caixa, plano);
  }

  /** Uma marca — caixa de seleção ou interruptor, na mesma mecânica. */
  montarMarca(elem, plano) {
    const caixa = elemento("input", "regiao-de-mod-marca");
    caixa.type = "checkbox";
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    elem.append(caixa, rotulo);
    const aoTrocar = () => {
      this.aoMexerNoCampo(elem, caixa);
      marcarEscolhido(elem, caixa.checked);
      this.dono.falar({
        nome: "marca",
        chave: plano.no.chave ?? "",
        valor: caixa.checked,
      });
    };
    caixa.addEventListener("change", aoTrocar);
    this.guardar(elem, `marca ${plano.chave}`, () => {
      caixa.removeEventListener("change", aoTrocar);
      this.contagem.campos -= 1;
    });
  }

  atualizarMarca(elem, plano) {
    const caixa = elem.querySelector(".regiao-de-mod-marca");
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    if (!caixa || !rotulo) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    caixa.disabled = plano.no.desligado === true;
    // `switch` é papel, e não etiqueta: um interruptor e uma caixa de seleção
    // são o mesmo controle com leituras diferentes para quem usa leitor de tela.
    if (plano.forma === "interruptor") caixa.setAttribute("role", "switch");
    else caixa.removeAttribute("role");
    // Um campo como os outros, pela mesma razão do deslizante (B4).
    this.marcarValidade(elem, caixa, plano);
    if (this.protegida(caixa, plano)) {
      marcarEscolhido(elem, caixa.checked);
      return;
    }
    const ligado = plano.no.valor === true;
    if (caixa.checked !== ligado) caixa.checked = ligado;
    marcarEscolhido(elem, caixa.checked);
  }

  /**
   * Uma cor: seletor visual **e** hexadecimal, lado a lado.
   *
   * U23 descreveu o problema exato: «ESTILO usa inputs de hexadecimal em vez
   * de seletor e amostra; a cor muda após gravar, sem prévia reversível». O
   * seletor resolve a escolha, o campo hexadecimal resolve colar um valor
   * conhecido, e a amostra resolve ver o resultado antes de gravar.
   */
  montarCor(elem, plano) {
    const rotulo = elemento("span", "regiao-de-mod-rotulo");
    const seletor = elemento("input", "regiao-de-mod-cor");
    seletor.type = "color";
    const hexa = elemento("input", "regiao-de-mod-caixa regiao-de-mod-hexa");
    hexa.type = "text";
    hexa.maxLength = 9;
    hexa.spellcheck = false;
    hexa.setAttribute("aria-label", "Código da cor (ex.: #F47732)");
    // **A amostra e o hexadecimal na mesma linha.** O nó de um campo é uma
    // coluna — rótulo em cima, controle embaixo —, e os dois soltos ali viravam
    // três linhas: o nome da cor, um quadradinho e uma caixa de texto, cada um
    // no seu andar. Eles são **um** controle, e U23 pediu os dois juntos
    // («seletor e amostra»).
    const dupla = elemento("div", "regiao-de-mod-cor-linha");
    dupla.append(seletor, hexa);
    elem.append(rotulo, dupla);

    const dizer = (valor) => {
      this.dono.falar({ nome: "cor", chave: plano.no.chave ?? "", valor });
    };
    const aoEscolher = () => {
      hexa.value = seletor.value;
      this.coresIncompletas.delete(elem);
      this.aoMexerNoCampo(elem, hexa);
      dizer(seletor.value);
    };
    const aoDigitar = () => {
      const escrito = hexa.value.trim();
      // Um hexadecimal incompleto — `#f2` no meio da digitação — não vira
      // pedido: ele viraria uma cor recusada a cada tecla. Ele fica marcado,
      // sem frase, até completar (`pintarValidade`).
      const completo = /^#[0-9a-f]{6}$/i.test(escrito);
      if (completo || !escrito) this.coresIncompletas.delete(elem);
      else this.coresIncompletas.add(elem);
      this.aoMexerNoCampo(elem, hexa);
      this.pintarValidade(elem, hexa);
      if (completo) {
        seletor.value = escrito;
        dizer(escrito);
      }
    };
    seletor.addEventListener("input", aoEscolher);
    hexa.addEventListener("input", aoDigitar);
    this.guardar(elem, `cor ${plano.chave}`, () => {
      seletor.removeEventListener("input", aoEscolher);
      hexa.removeEventListener("input", aoDigitar);
      this.contagem.campos -= 1;
    });
  }

  atualizarCor(elem, plano) {
    const rotulo = elem.querySelector(".regiao-de-mod-rotulo");
    const seletor = elem.querySelector(".regiao-de-mod-cor");
    const hexa = elem.querySelector(".regiao-de-mod-hexa");
    if (!rotulo || !seletor || !hexa) return;
    const texto = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo.textContent !== texto) rotulo.textContent = texto;
    const valor = typeof plano.no.valor === "string" && /^#[0-9a-f]{6}$/i.test(plano.no.valor)
      ? plano.no.valor
      : "#000000";
    if (!this.protegida(seletor, plano) && seletor.value !== valor) seletor.value = valor;
    if (!this.protegida(hexa, plano) && hexa.value !== valor) hexa.value = valor;
    // O `erro` da cor, no hexadecimal, como o do campo (Step 6e).
    this.marcarValidade(elem, hexa, plano);
  }

  /**
   * Diz a quem hospeda que uma mídia deste MOD não montou, e por quê.
   *
   * **Além do evento, e não no lugar dele.** O evento `midia` é do MOD e diz
   * «recusada» ou «falhou»; esta linha vai ao `seele.log` pelo dono, com o id
   * do MOD em campo próprio. Em 23/09, descobrir que o avatar do PERFIS
   * carregava levou uma hora de medição e um reinício com `RUST_LOG=debug`: a
   * janela sabia o motivo e não o contava a ninguém.
   *
   * **A chave vai cortada em 120**, como `dataset.chaveDoMod`. A região não
   * põe teto nela, e o registro corta a frase inteira em 512 caracteres: uma
   * chave de quinhentos empurrava o motivo, que é o que se veio buscar, para
   * fora da linha. O corte é por ponto de código, e não por índice: metade de
   * um par substituto não passa pela ponte (o `serde_json` recusa a cadeia), e
   * `registrarNoAnfitriao` a troca por «�» antes de mandar — o nome chegaria
   * ao `seele.log` com um caractere que o MOD não escreveu.
   *
   * **A linha do registro não leva a recusa do MOD junto.** `anotarRecusa` é
   * opcional no dono (ver o construtor), e um dono que a não tem, ou cuja
   * `anotarRecusa` lança, não pode fazer esta função lançar: ela é chamada
   * dentro do `then` e do `catch` da mídia, e um lançamento ali trocava o
   * evento do MOD por um «falhou» com o motivo errado e terminava numa
   * promessa que ninguém pegava. É o que os laboratórios dos MODs publicados,
   * com um dono escrito antes dela, mostravam em cada recusa. O tropeço de um
   * dono que lança é dito no `console` da janela.
   *
   * @param {string} chave A chave do nó, como o MOD a declarou.
   * @param {string} oQue O que aconteceu, com o número ou o motivo dentro.
   */
  dizerRecusaDeMidia(chave, oQue) {
    const nome = [...String(chave ?? "")].slice(0, 120).join("");
    try {
      this.dono.anotarRecusa?.(`mídia «${nome}» ${oQue}`);
    } catch (falha) {
      console.warn(`MOD ${this.id}: a recusa de mídia não chegou ao registro`, falha);
    }
  }

  /**
   * Diz no `console` da janela que um passo de uma imagem lançou **depois da
   * busca e do `decode()`**.
   *
   * **Não é uma recusa.** A imagem chegou e abriu; o que lançou foi aplicá-la —
   * um `midiaMudou` de dono que lança, uma repintura que lança — ou o próprio
   * caminho de recusa. Cada caminho de imagem encadeia
   * `.then(aplicar, recusar)`, e é por isso que o tropeço de `aplicar` não cai
   * em `recusar`: lá ele diria «recusada» de uma imagem que está na tela,
   * devolveria os bytes dela e mandaria `falhou` ao MOD — a tela, a conta, a
   * aba e o MOD em desacordo. O estado fica o que o passo deixou, e nenhuma
   * promessa fica sem quem a pegue.
   *
   * **Dito ao `seele.log`, e não só ao `console`.** O `console` da janela
   * ninguém lê; quem opera lê o registro. A linha vai pela mesma porta das
   * outras linhas de mídia (`dizerRecusaDeMidia`, que leva ao
   * `dono.anotarRecusa`): o mesmo `onde`, o id do MOD em campo próprio e a
   * chave cortada do mesmo jeito — e com a palavra «tropeçou», para não ser
   * lida como a recusa que não é. O `console` fica com a pilha, para quem
   * depura a janela.
   *
   * @param {string} onde Qual caminho: «o retrato», «o fundo», «o fundo da tela».
   * @param {string} chave A chave do nó, cortada como em `dizerRecusaDeMidia`.
   * @param {unknown} falha O que lançou.
   */
  dizerTropecoDaMidia(onde, chave, falha) {
    const nome = [...String(chave ?? "")].slice(0, 120).join("");
    console.warn(`MOD ${this.id}: ${onde} «${nome}» tropeçou depois da busca, e o tropeço não foi dito como recusa`, falha);
    this.dizerRecusaDeMidia(
      chave ?? "",
      `— ${onde} tropeçou depois da busca, e não foi uma recusa: ${motivoDaFalha(falha)}`,
    );
  }

  /**
   * O retrato de uma pessoa: imagem quando há, inicial quando não há.
   *
   * Forma própria e não `midia` porque a composição é diferente: um avatar tem
   * recorte, proporção fixa e um estado de ausência que não é um erro. Um
   * `<figure>` com `<img>` quebrada não é a mesma coisa que uma inicial num
   * círculo, e U27 pediu a segunda.
   */
  montarFundoDeMidia(elem, plano) {
    const bolso = plano.cartao
      ? { conta: "bytesDeCartao", quantas: "midiasDeCartao", teto: LIMITES_DO_CARTAO.bytesDeMidia, limite: LIMITES_DO_CARTAO.midias }
      : { conta: "bytesDeMidia", quantas: "midias", teto: this.perfil.bytesDeMidia, limite: this.perfil.midias };
    if (this.contagem[bolso.quantas] >= bolso.limite) { this.anotarRecusado("teto-de-midias", chaveDoNo(plano.no)); return; }
    this.contagem[bolso.quantas] += 1;
    let cancelado = false, bytes = 0;
    this.guardar(elem, `fundo ${plano.chave}`, () => {
      cancelado = true; this[bolso.conta] -= bytes; this.contagem[bolso.quantas] -= 1;
      pintarOFundoDeMidia(elem, null);
      this.esquecerCitacao(elem);
      this.esquecerMidia(elem);
    });
    this.anotarMidia(elem, "carregando", "", Boolean(plano.cartao));
    const fonte = plano.no.fundoDeMidia;
    // O fundo só mostra imagem: o som recusado pelo teto chega como o som que
    // era (`soImagem`). **A citação `daPessoa`** (Step 4b) usa a imagem que a
    // pessoa do destino já tem, sem pedido novo; sem ela, nada.
    const vindo = soImagem(fonte.daPessoa
      ? this.imagemCitada(fonte.daPessoa, pessoaNomeada(fonte))
      : fonte.doServidor
        // **`"fundo"`**: o Rust reduz a imagem ao lugar em que ela aparece
        // antes de ela atravessar a ponte (`reducao::teto_do_uso`). Ela vai
        // morar no estilo do elemento, onde o tamanho do `data:` custa.
        ? this.dono.carregarMidiaDoServidor(Number(fonte.doServidor.canal) || 0, fonte.doServidor.pedido ?? {}, fonte.doServidor.campo || "bytes", "fundo")
        : this.dono.carregarMidia(fonte.fonte, "fundo"));
    // A reserva de quem não chegou a pintar volta à conta. `bytes` fica em
    // zero depois, e o descarte (`guardar`, acima) não a devolve duas vezes.
    const devolver = () => { this[bolso.conta] -= bytes; bytes = 0; };
    // **Aplicar fica fora da recusa** (`.then(aplicar, recusar)`): só a busca
    // e o `decode()` caem em `recusar`. Ver `dizerTropecoDaMidia`.
    const aplicar = (midia) => {
      if (!midia || cancelado || this.solta) return;
      if (!this.dono.podeFalar()) { devolver(); return; }
      // Só quando mudou: a citação reaplica a mesma imagem a cada troca.
      pintarOFundoDeMidia(elem, midia.uri);
      this.anotarMidia(elem, "pronta");
    };
    const recusar = (falha) => {
      if (cancelado || this.solta) return;
      devolver();
      const porque = motivoDaFalha(falha);
      this.anotarMidia(elem, "recusada", porque);
      this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "falhou", porque });
      this.dizerRecusaDeMidia(plano.no.chave ?? "", `falhou no fundo: ${porque}`);
    };
    // A imagem citada que troca (o `atualizar` da contribuição) chega aqui de
    // novo: já decodificada pela contribuição, e sem bytes neste bolso.
    if (fonte.daPessoa) {
      this.lembrarCitacao(elem, fonte.daPessoa, pessoaNomeada(fonte), () => {
        soImagem(this.imagemCitada(fonte.daPessoa, pessoaNomeada(fonte)))
          .then(aplicar)
          .catch((falha) => this.dizerTropecoDaMidia("o fundo citado", plano.no.chave, falha));
      });
    }
    vindo.then(midia => {
      if (cancelado || this.solta || !this.dono.podeFalar()) return;
      // A citação de uma imagem que a pessoa não tem: o fundo fica liso, e
      // isso não é recusa.
      if (!midia) { this.esquecerMidia(elem); return; }
      // **As duas recusas são anotadas, além de ditas ao registro.** A linha
      // do `seele.log` é de quem investiga; a anotação é o que «quem pinta
      // cada lugar» soma — sem ela, o fundo que não veio seria só uma caixa
      // lisa na gestão também.
      // **E as duas recusas são ditas ao MOD**, como as da `midia`: «são
      // recusados», diz o `v6.json`, e o MOD não ouvia nada (a auditoria,
      // passo 7). Uma só por caso: o `falhou` do K2 é do `recusar`, abaixo.
      if (midia.papel !== "imagem") {
        const porque = `o fundo precisa ser imagem, e os bytes são ${midia.papel}`;
        this.anotarMidia(elem, "recusada", porque);
        this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "recusada", porque });
        this.dizerRecusaDeMidia(plano.no.chave ?? "", `recusada no fundo: o arquivo é ${midia.papel}, e fundo só mostra imagem`);
        return;
      }
      if (this[bolso.conta] + midia.bytes > bolso.teto) {
        // Os números vão à anotação também, e não só ao registro: a aba
        // DIAGNÓSTICO é onde quem escreve o MOD pergunta se a mídia era grande
        // demais ou se o lugar já estava cheio.
        const porque = `${midia.bytes} bytes somados aos ${this[bolso.conta]} já montados passam do teto de ${bolso.teto}`;
        this.anotarMidia(elem, "recusada", `${porque} bytes de mídia deste lugar`, undefined, `bytes de mídia:${bolso.teto}`);
        this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "recusada", porque });
        this.dizerRecusaDeMidia(plano.no.chave ?? "", `recusada no fundo: ${porque}`);
        return;
      }
      // **Reservados antes do `decode()`**, como o som em `montarMidia`: duas
      // imagens decodificando juntas passariam as duas pela conferência de
      // cima, cada uma vendo a conta sem a outra. A recusa do `decode()` cai
      // em `recusar`, que devolve.
      bytes = midia.bytes; this[bolso.conta] += bytes;
      return provarImagem(midia.uri).then(() => midia);
    }).then(aplicar, recusar)
      .catch((falha) => this.dizerTropecoDaMidia("o fundo", plano.no.chave, falha));
  }

  montarRetrato(elem, plano) {
    const marca = elemento("span", "regiao-de-mod-retrato-inicial");
    elem.append(marca);
    const estado = { elemento: null, cancelado: false, bytes: 0, naoAbriu: null };
    const conta = plano.cartao ? "bytesDeCartao" : "bytesDeMidia";
    // Tira a imagem e devolve os bytes dela: o descarte, e também a recusa —
    // a inicial volta a ser o que o retrato mostra, e o teto deixa de contar
    // uma imagem que não está na tela.
    const tirarAImagem = () => {
      const img = estado.elemento;
      if (img) {
        if (estado.naoAbriu) img.removeEventListener("error", estado.naoAbriu);
        img.removeAttribute("src");
        img.remove();
      }
      estado.elemento = null;
      estado.naoAbriu = null;
      this[conta] -= estado.bytes;
      estado.bytes = 0;
    };
    this.guardar(elem, `retrato ${plano.chave}`, () => {
      estado.cancelado = true;
      this.esquecerCitacao(elem);
      tirarAImagem();
      this.contagem[plano.cartao ? "midiasDeCartao" : "midias"] -= 1;
      this.esquecerMidia(elem);
    });
    // Falhar num retrato **não** é um erro que a pessoa precise ler: a inicial
    // continua lá e responde a mesma pergunta. Quem escreveu o MOD precisa — e
    // é para ele que a linha vai ao registro, o diagnóstico anota, **e o
    // evento vai**: `midia`/`falhou` com a chave e o motivo, como o fundo. O
    // `v6.json` o promete (`eventos-mudam.midia`, o K2 da F5), e o retrato
    // calava (a auditoria do `v6.json`, B3).
    const recusar = (porque, oQue) => {
      tirarAImagem();
      elem.dataset.estadoDoRetrato = "inicial";
      this.anotarMidia(elem, "recusada", porque);
      this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "falhou", porque });
      this.dizerRecusaDeMidia(plano.no.chave ?? "", `falhou no retrato: ${oQue}`);
    };
    // **Aplicar fica fora da recusa** (`.then(aplicar, …)`): só a busca e o
    // `decode()` caem em `recusar`. Ver `dizerTropecoDaMidia`. O aviso à
    // gestão (`anotarMidia`) vem por último: ele chama o dono, e um dono que
    // lança encontra o `<img>` já montado, com o ouvinte, e os bytes contados.
    const aplicar = (midia) => {
      if (!midia || estado.cancelado || this.solta) return;
      if (!this.dono.podeFalar()) { tirarAImagem(); return; }
      const img = elemento("img", "regiao-de-mod-retrato-imagem");
      img.alt = typeof plano.no.descricao === "string" ? plano.no.descricao : "";
      img.src = midia.uri;
      estado.elemento = img;
      // A imagem que decodificou e depois não abriu vai pelo mesmo caminho de
      // recusa — o molde é `naoAbriu`, em `montarMidia`.
      estado.naoAbriu = () => {
        if (estado.cancelado || this.solta) return;
        recusar("o navegador não decodificou a imagem", "o elemento de imagem não abriu (evento error)");
      };
      img.addEventListener("error", estado.naoAbriu);
      elem.append(img);
      elem.dataset.estadoDoRetrato = "imagem";
      this.anotarMidia(elem, "pronta");
    };
    elem.dataset.estadoDoRetrato = "inicial";
    const doServidor = plano.no.doServidor;
    const caminho = typeof plano.no.fonte === "string" ? plano.no.fonte : "";
    // O retrato só mostra imagem: o som recusado pelo teto chega como o som
    // que era (`soImagem`).
    const vindo = soImagem(plano.no.daPessoa
      ? this.imagemCitada(plano.no.daPessoa, pessoaNomeada(plano.no))
      : doServidor
        ? this.dono.carregarMidiaDoServidor(
            Number(doServidor.canal) || 0,
            doServidor.pedido ?? {},
            typeof doServidor.campo === "string" && doServidor.campo ? doServidor.campo : "bytes",
          )
        : caminho
          ? this.dono.carregarMidia(caminho)
          : null);
    // Sem origem não há mídia: a inicial é o estado natural, e não uma recusa.
    if (!vindo) return;
    // A imagem citada que troca chega aqui de novo, e troca o `<img>`: já
    // decodificada pela contribuição, e sem bytes neste bolso.
    if (plano.no.daPessoa) {
      this.lembrarCitacao(elem, plano.no.daPessoa, pessoaNomeada(plano.no), () => {
        soImagem(this.imagemCitada(plano.no.daPessoa, pessoaNomeada(plano.no)))
          .then((midia) => {
            if (!midia || estado.cancelado || this.solta) return;
            tirarAImagem();
            aplicar(midia);
          })
          .catch((falha) => this.dizerTropecoDaMidia("o retrato citado", plano.no.chave, falha));
      });
    }
    this.anotarMidia(elem, "carregando", "", Boolean(plano.cartao));
    vindo.then((midia) => {
      if (estado.cancelado || this.solta || !this.dono.podeFalar()) return;
      // A citação de uma imagem que a pessoa não tem: a inicial fica, e isso
      // não é recusa.
      if (!midia) { this.esquecerMidia(elem); return; }
      // **E as duas recusas são ditas ao MOD**, como as da `midia` (ver
      // `montarFundoDeMidia`). Uma só por caso: o `falhou` do K2 é do
      // `recusar`, acima.
      if (midia.papel !== "imagem") {
        const porque = `o retrato precisa ser imagem, e os bytes são ${midia.papel}`;
        this.anotarMidia(elem, "recusada", porque);
        this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "recusada", porque });
        this.dizerRecusaDeMidia(plano.no.chave ?? "", `recusada no retrato: o arquivo é ${midia.papel}, e retrato só mostra imagem`);
        return;
      }
      const teto = plano.cartao ? LIMITES_DO_CARTAO.bytesDeMidia : this.perfil.bytesDeMidia;
      if (this[conta] + midia.bytes > teto) {
        elem.dataset.estadoDoRetrato = "cheia";
        const porque = `${midia.bytes} bytes somados aos ${this[conta]} já montados passam do teto de ${teto}`;
        this.anotarMidia(elem, "recusada", `${porque} bytes de mídia deste lugar`, undefined, `bytes de mídia:${teto}`);
        this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "recusada", porque });
        this.dizerRecusaDeMidia(plano.no.chave ?? "", `recusada no retrato: ${porque}`);
        return;
      }
      // **Reservados antes do `decode()`**, como o som em `montarMidia`: dois
      // retratos decodificando juntos passariam os dois pela conferência de
      // cima. A recusa do `decode()` cai em `recusar`, que os devolve.
      estado.bytes = midia.bytes;
      this[conta] += midia.bytes;
      return provarImagem(midia.uri).then(() => midia);
    }).then(aplicar, (falha) => {
      if (estado.cancelado || this.solta) return;
      const porque = motivoDaFalha(falha);
      recusar(porque, porque);
    }).catch((falha) => this.dizerTropecoDaMidia("o retrato", plano.no.chave, falha));
  }

  /**
   * **A imagem que uma pessoa já tem** (`daPessoa`; rascunho da API 6, §4;
   * tarefa 6, Step 4b): `'avatar'` ou `'capa'`. Uma promessa de `null` quando
   * não há o que citar.
   *
   * De quem: da pessoa que a citação nomeia (`pessoa`, D-api-9), em qualquer
   * destino, e só se ela estiver na sessão (`estaNaSessao`, pelo retrato); sem
   * como conferir, ninguém. Sem `pessoa`, da pessoa do destino
   * (`pessoaDoDestino`, que a montagem de uma contribuição de pessoa põe): num
   * canal, ou numa superfície, ninguém.
   *
   * @param {string} qual `'avatar'` ou `'capa'`.
   * @param {string | null | undefined} nomeada O que `pessoaNomeada` leu do nó.
   */
  imagemCitada(qual, nomeada) {
    if (nomeada === null) return Promise.resolve(null);
    if (nomeada !== undefined && this.dono.estaNaSessao?.(nomeada) !== true) return Promise.resolve(null);
    const pessoa = nomeada ?? this.pessoaDoDestino ?? "";
    if (!pessoa || typeof this.dono.imagemDaPessoa !== "function") return Promise.resolve(null);
    return this.dono.imagemDaPessoa(String(qual), pessoa, { parada: this.citacaoParada === true });
  }

  /**
   * Lembra um nó que cita, para a troca da imagem citada o alcançar: a da
   * pessoa que ele nomeia, ou, sem nome, a do destino.
   */
  lembrarCitacao(elem, qual, nomeada, reaplicar) {
    const ponto = qual === "capa" ? "pessoa.capa" : qual === "avatar" ? "pessoa.avatar" : "";
    if (!ponto || nomeada === null) return;
    if (this.citados.size === 0) globalThis.addEventListener?.("seele-mods-citacao", this.aoTrocarACitacao);
    this.citados.set(elem, { ponto, pessoa: nomeada, reaplicar });
  }

  /** Esquece o nó que citava, e o ouvinte com o último. */
  esquecerCitacao(elem) {
    if (!this.citados.delete(elem) || this.citados.size > 0) return;
    globalThis.removeEventListener?.("seele-mods-citacao", this.aoTrocarACitacao);
  }

  atualizarRetrato(elem, plano) {
    const marca = elem.querySelector(".regiao-de-mod-retrato-inicial");
    if (marca) {
      const inicial = String(plano.no.inicial ?? "?").trim().charAt(0).toUpperCase() || "?";
      if (marca.textContent !== inicial) marca.textContent = inicial;
    }
    const formas = ["circulo", "quadrado", "arredondado"];
    const forma = formas.includes(plano.no.formato) ? plano.no.formato : "circulo";
    if (elem.dataset.formato !== forma) elem.dataset.formato = forma;
    const img = elem.querySelector(".regiao-de-mod-retrato-imagem");
    if (img) {
      const alt = typeof plano.no.descricao === "string" ? plano.no.descricao : "";
      if (img.alt !== alt) img.alt = alt;
    }
  }

  /**
   * Um link **mediado**: o MOD nomeia um endereço, e o produto o abre fora.
   *
   * `<button>` e não `<a href>`: um `href` numa janela de aplicativo é uma
   * navegação de verdade, e uma navegação leva a página da conversa embora. O
   * que o produto faz é o que já faz com link de mensagem — abrir no navegador
   * do sistema, depois de a pessoa ter clicado.
   */
  montarLink(elem, plano) {
    elem.type = "button";
    const aoApertar = () => {
      const url = typeof plano.no.endereco === "string" ? plano.no.endereco : "";
      this.dono.abrirEndereco(url, plano.no.chave ?? "");
    };
    elem.addEventListener("click", aoApertar);
    this.guardar(elem, `link ${plano.chave}`, () => {
      elem.removeEventListener("click", aoApertar);
    });
  }

  atualizarLink(elem, plano) {
    const url = typeof plano.no.endereco === "string" ? plano.no.endereco : "";
    // **O endereço fica visível.** Um botão que diz «clique aqui» e leva a
    // outro lugar é a forma mais antiga de enganar alguém, e o MOD não é quem
    // decide se quem lê merece saber para onde vai.
    if (elem.title !== url) elem.title = url;
    elem.disabled = plano.no.desligado === true || !url;
  }

  // ------------------------------------------------------- formulário

  /**
   * Um formulário: valores locais, envio, e o `Enter` que não recarrega nada.
   *
   * `<form>` de verdade e não uma `div` com botões, por três coisas que só o
   * elemento dá: `Enter` num campo envia, leitores de tela anunciam o grupo, e
   * o navegador associa rótulos e erros. O `submit` é interceptado — numa
   * WebView, deixá-lo seguir recarrega a aplicação inteira.
   */
  montarFormulario(elem, plano) {
    // **A validação é do produto, com as palavras dele** (Step 6a): a nativa
    // barrava um número fora de `min`/`max` com a bolha do navegador, e não
    // conhecia as outras regras.
    elem.noValidate = true;
    const aoEnviar = (evento) => {
      evento.preventDefault();
      // Em progresso, o segundo envio não sai — nem pelo Enter (Step 6f).
      if (this.formulariosEmProgresso.has(elem)) return;
      const invalido = this.conferirOFormulario(elem);
      if (invalido) {
        invalido.focus();
        return;
      }
      this.dono.falar({
        nome: "submeter",
        chave: plano.no.chave ?? "",
        valores: this.valoresDoFormulario(elem),
      });
    };
    elem.addEventListener("submit", aoEnviar);
    this.guardar(elem, `formulario ${plano.chave}`, () => {
      elem.removeEventListener("submit", aoEnviar);
    });
  }

  atualizarFormulario(elem, plano) {
    const erro = typeof plano.no.erro === "string" ? plano.no.erro.slice(0, 400) : "";
    if (elem.dataset.erro !== erro) {
      if (erro) elem.dataset.erro = erro;
      else delete elem.dataset.erro;
    }
    if (plano.no.emProgresso === true) this.formulariosEmProgresso.add(elem);
    else this.formulariosEmProgresso.delete(elem);
    this.pintarAcoesDoFormulario(elem, plano);
  }

  /**
   * **Os botões primário e secundário são do produto** (rascunho da API 6,
   * §5; tarefa 7, Step 6f). O MOD dá o texto — `primario`, `secundario` — e o
   * produto, o comportamento: o primário é o `submit` do formulário, e passa
   * pela validação com todos os valores juntos; o secundário pede a saída do
   * produto, que pergunta quando há alteração. Só numa superfície, que é quem
   * dá a saída (`aoCancelar`). `emProgresso` trava o primário.
   *
   * Moram no fim do formulário, marcados `data-do-produto`, e a reconciliação
   * os deixa lá: os nós do MOD entram antes deles.
   */
  pintarAcoesDoFormulario(elem, plano) {
    const texto = (valor) => (typeof valor === "string" ? valor.trim().slice(0, 40) : "");
    const primario = texto(plano.no.primario);
    const secundario = this.aoCancelar ? texto(plano.no.secundario) : "";
    let acoes = elem.querySelector(":scope > .regiao-de-mod-acoes-do-formulario");
    if (!primario && !secundario) {
      acoes?.remove();
      return;
    }
    if (!acoes) {
      acoes = elemento("div", "regiao-de-mod-acoes-do-formulario");
      acoes.dataset.doProduto = "sim";
      const botaoPrimario = elemento("button", "botao");
      botaoPrimario.type = "submit";
      const botaoSecundario = elemento("button", "botao-fantasma");
      botaoSecundario.type = "button";
      const aoCancelar = () => this.aoCancelar?.();
      botaoSecundario.addEventListener("click", aoCancelar);
      this.guardar(acoes, "as ações do formulário", () => {
        botaoSecundario.removeEventListener("click", aoCancelar);
      });
      acoes.append(botaoSecundario, botaoPrimario);
      elem.append(acoes);
    }
    const [botaoSecundario, botaoPrimario] = acoes.children;
    for (const [botao, rotulo] of [[botaoPrimario, primario], [botaoSecundario, secundario]]) {
      if (botao.textContent !== rotulo) botao.textContent = rotulo;
      botao.hidden = !rotulo;
    }
    const ocupado = this.formulariosEmProgresso.has(elem);
    botaoPrimario.disabled = ocupado;
    if (ocupado) botaoPrimario.setAttribute("aria-busy", "true");
    else botaoPrimario.removeAttribute("aria-busy");
  }

  /**
   * O que está escrito no formulário **agora**, por chave.
   *
   * Lido do DOM e não do último estado que o MOD mandou, e a diferença importa:
   * o §5 do plano diz que «a entrada ecoa localmente no host» — o que a pessoa
   * digitou está aqui antes de o MOD ter recebido a última tecla.
   */
  valoresDoFormulario(raiz) {
    const valores = {};
    const campos = raiz.querySelectorAll(
      "[data-forma=\"campo\"],[data-forma=\"escolha\"],[data-forma=\"textoLongo\"],"
      + "[data-forma=\"numero\"],[data-forma=\"deslizante\"],[data-forma=\"marca\"],"
      + "[data-forma=\"interruptor\"],[data-forma=\"cor\"]",
    );
    for (const campo of campos) {
      const chave = campo.dataset.chaveDoMod;
      if (!chave) continue;
      const caixa = campo.querySelector("input,select,textarea");
      if (!caixa) continue;
      if (caixa.type === "checkbox") valores[chave] = caixa.checked;
      else if (caixa.type === "number" || caixa.type === "range") {
        valores[chave] = caixa.value === "" ? null : Number(caixa.value);
      } else valores[chave] = caixa.value;
    }
    return valores;
  }

  /**
   * **As regras declaradas, no envio** (rascunho da API 6, §5; tarefa 7, Step
   * 6a): cada campo do formulário é conferido pelo que declarou, e o violado
   * ganha a frase do produto. Devolve a caixa do primeiro inválido, para o
   * foco ir a ela, ou `null`.
   */
  conferirOFormulario(raiz) {
    let primeiro = null;
    for (const campo of raiz.querySelectorAll("[data-chave-do-mod]")) {
      const regras = this.regrasDoCampo.get(campo);
      const caixa = regras && this.caixasDoCampo.get(campo);
      if (!caixa) continue;
      const frase = fraseDaRegraViolada(regras, caixa);
      if (frase) this.errosDoProduto.set(campo, frase);
      else this.errosDoProduto.delete(campo);
      this.pintarValidade(campo, caixa);
      if (frase && !primeiro) primeiro = caixa;
    }
    return primeiro;
  }

  /**
   * **O controle é de quem o edita?** Duas razões para não reescrever o valor
   * dele a partir do que o MOD declarou:
   *
   * - ele tem o foco (reescrever apaga a seleção e leva o cursor ao fim);
   * - a montagem **por partes** (`superficie.atualizar(chave, …)`) trocou só um
   *   subárvore, e este controle não está nela. «Mantém pela chave o que não
   *   mudou» inclui o que a pessoa escreveu e ainda não gravou: o editor do
   *   PERFIS troca só a prévia a cada tecla, e reaplicar em todos os campos o
   *   `valor` de quando o editor abriu apagava o campo anterior.
   *
   * Uma montagem inteira (`montar`, `aplicar`) não protege ninguém: é o MOD
   * dizendo o valor de todos (o DESCARTAR, o depois do GRAVAR), e esse vale.
   */
  protegida(caixa, plano) {
    if (document.activeElement === caixa) return true;
    const so = this.soAtualizarChaves;
    return so instanceof Set && !so.has(String(plano.no.chave ?? ""));
  }

  /** A pessoa mexeu no campo: a frase do produto e a do servidor saem, e o contador anda. */
  aoMexerNoCampo(elem, caixa) {
    const tinhaDoProduto = this.errosDoProduto.delete(elem);
    const tinhaDoServidor = this.errosDoServidor.delete(elem);
    if (tinhaDoProduto || tinhaDoServidor) this.pintarValidade(elem, caixa);
    this.pintarContador(elem, caixa);
  }

  /**
   * **Algum campo difere do inicial?** O `sujo` derivado (Step 6c): a
   * pergunta ao fechar não depende de o MOD chamar `suja`, e voltar ao valor
   * gravado limpa.
   */
  temAlteracoes() {
    for (const parte of this.raiz?.querySelectorAll("[data-chave-do-mod]") ?? []) {
      if (!this.iniciais.has(parte)) continue;
      const caixa = this.caixasDoCampo.get(parte);
      if (caixa && valorDoCampo(caixa) !== this.iniciais.get(parte)) return true;
    }
    return false;
  }

  /** Os campos desta raiz, pela chave: o nó da parte e a caixa dele. */
  camposPorChave() {
    const campos = new Map();
    for (const parte of this.raiz?.querySelectorAll("[data-chave-do-mod]") ?? []) {
      const caixa = this.caixasDoCampo.get(parte);
      if (caixa && !campos.has(parte.dataset.chaveDoMod)) campos.set(parte.dataset.chaveDoMod, { parte, caixa });
    }
    return campos;
  }

  /** A primeira chave que não é de um campo desta raiz, ou `null`. */
  chaveQueNaoEhCampo(chaves) {
    const campos = this.camposPorChave();
    const falta = chaves.find((chave) => !campos.has(chave));
    return falta === undefined ? null : String(falta).slice(0, 64);
  }

  /**
   * Põe as frases do servidor nos campos, e tira as que o mapa não traz.
   * Devolve a caixa do primeiro marcado, na ordem da declaração, ou `null`.
   */
  marcarErrosDoServidor(erros) {
    let primeira = null;
    for (const [chave, { parte, caixa }] of this.camposPorChave()) {
      const frase = typeof erros[chave] === "string" ? erros[chave].slice(0, 200) : "";
      if (frase) this.errosDoServidor.set(parte, frase);
      else this.errosDoServidor.delete(parte);
      this.pintarValidade(parte, caixa);
      if (frase && !primeira) primeira = caixa;
    }
    return primeira;
  }

  /**
   * O contador do `tamanhoMaximo`, do produto: quantos caracteres há e quantos
   * cabem, e `data-passou` quando passa. Sem a regra, ele sai.
   */
  pintarContador(elem, caixa) {
    const teto = this.regrasDoCampo.get(elem)?.tamanhoMaximo ?? null;
    let contador = elem.querySelector(":scope > .regiao-de-mod-contador");
    if (teto === null) {
      contador?.remove();
      return;
    }
    if (!contador) {
      contador = elemento("span", "regiao-de-mod-contador");
      contador.setAttribute("aria-live", "polite");
      elem.append(contador);
    }
    const tamanho = [...caixa.value].length;
    const texto = `${tamanho}/${teto}`;
    if (contador.textContent !== texto) contador.textContent = texto;
    const passou = tamanho > teto ? "sim" : "nao";
    if (contador.dataset.passou !== passou) contador.dataset.passou = passou;
  }

  /**
   * Marca um controle como inválido, para a folha de classes poder pintá-lo:
   * o `erro` que o MOD declarou e as regras do campo ficam guardados, e a
   * pintura junta o erro do MOD ao do produto.
   */
  marcarValidade(elem, caixa, plano) {
    // **O inicial, para o sujo derivado** (rascunho da API 6, §5; Step 6c): o
    // MOD que declara `inicial` (o gravado) ao lado de `valor` (o rascunho)
    // tem um campo que nasce sujo; sem `inicial`, vale o valor da montagem.
    // Numa marca, o inicial é o ligado («true»/«false»): o `value` dela é
    // sempre «on», e o sujo nunca a veria (`valorDoCampo`).
    const comoTexto = caixa?.type === "checkbox"
      ? (valor) => String(valor === true)
      : (valor) => (valor === null || valor === undefined ? "" : String(valor));
    if (Object.hasOwn(plano.no, "inicial")) this.iniciais.set(elem, comoTexto(plano.no.inicial));
    else if (!this.iniciais.has(elem)) this.iniciais.set(elem, comoTexto(plano.no.valor));
    this.errosDoMod.set(elem, typeof plano.no.erro === "string" ? plano.no.erro.slice(0, 200) : "");
    this.regrasDoCampo.set(elem, regrasDeclaradas(plano.no));
    this.caixasDoCampo.set(elem, caixa);
    this.pintarValidade(elem, caixa);
  }

  pintarValidade(elem, caixa) {
    const erro = this.errosDoProduto.get(elem) || this.errosDoServidor.get(elem)
      || this.errosDoMod.get(elem) || "";
    // A cor com o hexadecimal pela metade é inválida sem frase: quem digita
    // vê a borda, e não um erro a cada tecla.
    if (!erro && this.coresIncompletas.has(elem)) {
      elem.dataset.invalido = "sim";
      caixa.setAttribute("aria-invalid", "true");
      delete elem.dataset.mensagemDeErro;
      return;
    }
    if (erro) {
      elem.dataset.invalido = "sim";
      caixa.setAttribute("aria-invalid", "true");
      if (elem.dataset.mensagemDeErro !== erro) elem.dataset.mensagemDeErro = erro;
    } else {
      delete elem.dataset.invalido;
      delete elem.dataset.mensagemDeErro;
      caixa.removeAttribute("aria-invalid");
    }
  }

  // ------------------------------------------------------------- abas

  /**
   * Abas com teclado, e **ativação manual**.
   *
   * O APG da WAI-ARIA descreve as duas: automática (a seta já troca o painel)
   * e manual (a seta move o foco, Enter troca). A escolha aqui é manual porque
   * o painel de um MOD pode custar caro para montar — uma ficha inteira, um
   * tabuleiro — e percorrer cinco abas com a seta montaria os cinco.
   *
   * Só o painel ativo é montado, pela mesma razão. O §5 do plano é explícito:
   * «Abas não podem montar todos os conteúdos pesados antecipadamente só para
   * navegar por setas.»
   */
  montarAbas(elem, plano) {
    const tiras = elemento("div", "regiao-de-mod-tiras");
    tiras.setAttribute("role", "tablist");
    const palco = elemento("div", "regiao-de-mod-palco");
    elem.append(tiras, palco);
    // As tiras podem sair de dentro de `elem`: o diálogo largo as leva para a
    // coluna da esquerda (`arrumarANavegacao`, em `mods-superficies.js`). Os
    // dois mapas são o caminho de ida e de volta que não depende de onde elas
    // estão na árvore.
    TIRAS_DAS_ABAS.set(elem, tiras);
    ABAS_DAS_TIRAS.set(tiras, elem);
    const aoTeclar = (evento) => {
      const botoes = Array.from(tiras.querySelectorAll("[role=\"tab\"]"));
      const atual = botoes.indexOf(document.activeElement);
      if (atual < 0) return;
      // As setas de baixo e de cima valem também: na coluna do diálogo largo
      // as abas ficam uma embaixo da outra (`aria-orientation`).
      const passo = evento.key === "ArrowRight" || evento.key === "ArrowDown" ? 1
        : evento.key === "ArrowLeft" || evento.key === "ArrowUp" ? -1
          : evento.key === "Home" ? -atual
            : evento.key === "End" ? botoes.length - 1 - atual
              : 0;
      if (!passo) return;
      evento.preventDefault();
      const destino = (atual + passo + botoes.length) % botoes.length;
      botoes[destino]?.focus();
    };
    tiras.addEventListener("keydown", aoTeclar);
    this.guardar(elem, `abas ${plano.chave}`, () => {
      tiras.removeEventListener("keydown", aoTeclar);
    });
  }

  atualizarAbas(elem, plano) {
    const tiras = TIRAS_DAS_ABAS.get(elem) ?? elem.querySelector(".regiao-de-mod-tiras");
    const palco = elem.querySelector(".regiao-de-mod-palco");
    if (!tiras || !palco) return;
    const abas = plano.dentro.filter((p) => p.forma === "aba");
    const escolhida = String(plano.no.valor ?? abas[0]?.no?.chave ?? "");

    // As tiras são refeitas só quando a lista mudou: refazê-las a cada desenho
    // tiraria o foco de quem está percorrendo com as setas.
    const assinatura = abas
      .map((a) => `${a.no.chave}\u0000${a.no.rotulo ?? ""}\u0000${a.no.desligado === true}`)
      .join("\u0001");
    if (tiras.dataset.abas !== assinatura) {
      tiras.dataset.abas = assinatura;
      const botoes = abas.map((aba) => {
        const botao = elemento("button", "regiao-de-mod-tira", String(aba.no.rotulo ?? aba.no.chave ?? ""));
        botao.type = "button";
        botao.setAttribute("role", "tab");
        botao.dataset.aba = String(aba.no.chave ?? "");
        botao.disabled = aba.no.desligado === true;
        return botao;
      });
      tiras.replaceChildren(...botoes);
      // Um ouvinte na tira, e não um por botão: refazer a lista jogaria fora
      // um ouvinte por aba a cada desenho.
      if (!tiras.dataset.ouvindo) {
        tiras.dataset.ouvindo = "sim";
        const aoApertar = (evento) => {
          const alvo = evento.target.closest?.("[data-aba]");
          if (!alvo || alvo.disabled) return;
          this.dono.falar({ nome: "aba", chave: plano.no.chave ?? "", valor: alvo.dataset.aba });
        };
        tiras.addEventListener("click", aoApertar);
        this.guardar(tiras, `tiras ${plano.chave}`, () => {
          tiras.removeEventListener("click", aoApertar);
        });
      }
    }
    for (const botao of tiras.children) {
      const ativa = botao.dataset.aba === escolhida;
      botao.setAttribute("aria-selected", ativa ? "true" : "false");
      // Uma parada de tabulação para o grupo inteiro, como o APG pede: Tab
      // entra nas abas e sai delas, e as setas percorrem por dentro.
      botao.tabIndex = ativa ? 0 : -1;
    }

    // **Só o painel escolhido é montado.** Ver a razão em `montarAbas`.
    const ativa = abas.find((a) => String(a.no.chave ?? "") === escolhida) ?? abas[0];
    this.reconciliar(palco, ativa ? [ativa] : [], 0, { nos: this.perfil.nos });
  }

  atualizarAba(elem, plano) {
    // Só a aba ativa é montada (`montarAbas`): a que está aqui é a escolhida.
    marcarEscolhido(elem, true);
    elem.setAttribute("role", "tabpanel");
    elem.tabIndex = 0;
    const rotulo = typeof plano.no.rotulo === "string" ? plano.no.rotulo : "";
    if (rotulo) elem.setAttribute("aria-label", rotulo);
  }

  // ------------------------------------------------------------ tela

  /**
   * Uma tela de desenho: o arraste vira evento, e o traço vira pintura.
   *
   * **O MOD não desenha aqui; ele declara traços e recebe pontos.** É a mesma
   * regra da árvore: o que atravessa é dado, e quem pinta é o produto. Um
   * `CanvasRenderingContext2D` na mão do MOD seria a página de volta por outro
   * caminho — `drawImage` de um elemento desta janela lê pixels dela.
   */
  montarTela(elem, plano) {
    // **O fundo da cena, carregado uma vez e guardado com a tela.**
    //
    // A auditoria de 20/09/2026 anotou o defeito exato: «O mapa é montado como
    // mídia separada do canvas, em vez de fundo sob as peças.» Um `<img>` ao
    // lado de um `<canvas>` é um mapa que não tem relação nenhuma com onde as
    // peças estão — zoom, deslocamento e coordenadas ficam em dois planos que
    // ninguém alinha.
    //
    // O MOD não desenha a imagem: ele nomeia a origem — o pacote dele ou o
    // servidor dele —, e quem a busca, reconhece e pinta é o produto, na mesma
    // tela e antes de tudo.
    const fundo = { imagem: null, pedido: "", cancelado: false };
    elem.__fundoDaTela = fundo;
    let arrastando = false;
    let pendente = null;
    let quadro = 0;
    // Qual figura foi pega ao descer o dedo. Ela viaja nas três fases: quem
    // arrasta uma peça precisa saber qual peça está arrastando enquanto o dedo
    // já saiu de cima dela.
    let pego = null;

    const ponto = (evento) => {
      const caixa = elem.getBoundingClientRect();
      // Nas coordenadas da tela declarada, e não nas da janela: o MOD não sabe
      // onde a região dele está, e não precisa saber.
      return {
        x: Math.round(((evento.clientX - caixa.left) / (caixa.width || 1)) * elem.width),
        y: Math.round(((evento.clientY - caixa.top) / (caixa.height || 1)) * elem.height),
      };
    };

    /** A figura mais em cima sob este ponto, ou nada. */
    const sob = ({ x, y }) => {
      for (const area of this.acertoDaTela.get(elem) ?? []) {
        if (
          typeof area.chave === "string" &&
          x >= area.x &&
          x <= area.x + area.largura &&
          y >= area.y &&
          y <= area.y + area.altura
        ) {
          return area.chave;
        }
      }
      return null;
    };

    const mandar = (fase, evento) => {
      const onde = ponto(evento);
      this.dono.falar({
        nome: "traco",
        chave: plano.no.chave ?? "",
        fase,
        ...onde,
        // `null` quando o toque caiu no vazio, e não ausente: «não peguei
        // nada» é uma resposta, e um campo que some é uma pergunta sem ela.
        alvo: pego,
      });
    };

    // **O movimento é agregado por quadro.** Um arraste produz centenas de
    // eventos por segundo, e cada um deles é uma mensagem na fila do executor.
    // Sem isto, arrastar é a forma mais fácil de saturar a fila — e o MOD
    // receberia um histórico que ele não consegue consumir na velocidade em
    // que ele chega.
    const escoar = () => {
      quadro = 0;
      if (!pendente || !arrastando) return;
      const evento = pendente;
      pendente = null;
      mandar("moveu", evento);
    };
    const aoDescer = (evento) => {
      arrastando = true;
      elem.setPointerCapture?.(evento.pointerId);
      // Decidido **aqui**, e não a cada movimento: o que se pega é o que estava
      // debaixo do dedo quando ele desceu. Recalcular no meio do arraste faria
      // a peça trocar de identidade ao passar por cima de outra.
      pego = sob(ponto(evento));
      mandar("comecou", evento);
    };
    const aoMover = (evento) => {
      if (!arrastando) return;
      pendente = evento;
      if (!quadro) quadro = requestAnimationFrame(escoar);
    };
    // **O fim do gesto tem dois desfechos** (MESA M14; rascunho da API 6,
    // §7.1). Soltar é `terminou`, com o ponto onde o dedo saiu. O gesto que o
    // sistema toma — uma ligação, a notificação, o gesto de voltar, o que no
    // celular é comum — é `cancelou`: chegava como `terminou`, e um jogo
    // movia a peça para onde ninguém a soltou. O movimento que esperava o
    // quadro não sai depois de nenhum dos dois.
    const aoAcabar = (fase) => (evento) => {
      if (!arrastando) return;
      arrastando = false;
      pendente = null;
      mandar(fase, evento);
      pego = null;
    };
    const aoSubir = aoAcabar("terminou");
    const aoCancelar = aoAcabar("cancelou");
    // **No toque, só o que se arrasta prende o dedo** (D-api-8, item 6;
    // `celular.toque-na-tela`). A folha deixa a página rolar (`touch-action:
    // pan-x pan-y`), e é aqui, no dedo que desce, que o produto decide: sobre
    // uma figura com chave, o gesto é do desenho, e a rolagem é impedida; no
    // vazio, a página rola, e o arraste que tinha começado chega ao MOD como
    // `cancelou`. Era `touch-action: none` no canvas inteiro, e um tabuleiro
    // no celular prendia a página.
    const aoTocar = (evento) => {
      const toque = evento.touches?.[0];
      if (toque && sob(ponto(toque)) !== null) evento.preventDefault();
    };
    elem.addEventListener("touchstart", aoTocar, { passive: false });
    elem.addEventListener("pointerdown", aoDescer);
    elem.addEventListener("pointermove", aoMover);
    elem.addEventListener("pointerup", aoSubir);
    elem.addEventListener("pointercancel", aoCancelar);
    this.guardar(elem, `tela ${plano.chave}`, () => {
      elem.removeEventListener("pointerdown", aoDescer);
      elem.removeEventListener("pointermove", aoMover);
      elem.removeEventListener("pointerup", aoSubir);
      elem.removeEventListener("pointercancel", aoCancelar);
      elem.removeEventListener("touchstart", aoTocar);
      // **O quadro pendente também é recurso.** Um `requestAnimationFrame` que
      // sobrevive à saída roda uma vez depois de a sessão ter acabado, e o que
      // ele faz é falar com um executor que não existe mais.
      if (quadro) cancelAnimationFrame(quadro);
      quadro = 0;
      arrastando = false;
      pendente = null;
      pego = null;
      // A lista de acerto sai com a tela: ela descreve pixels que não existem
      // mais, e guardá-la manteria a região viva pelo próprio mapa.
      this.acertoDaTela.delete(elem);
      // O fundo sai com a tela: uma imagem decodificada presa a um canvas que
      // já não existe é memória que ninguém mais alcança para soltar.
      fundo.cancelado = true;
      fundo.imagem = null;
      delete elem.__fundoDaTela;
      // E a anotação dele: a aba que contasse o mapa de uma tela que saiu
      // estaria mentindo.
      this.esquecerMidia(elem);
      this.contagem.telas -= 1;
    });
  }

  /**
   * Busca o fundo desta tela, **uma vez por origem**.
   *
   * A chave é a declaração inteira: um MOD que redesenhe a cada quadro pede o
   * mesmo mapa a cada quadro, e sem esta comparação seriam sessenta idas ao
   * servidor por segundo. Trocar de cena troca a chave, e aí sim há busca.
   *
   * **O fundo diz em que pé está**, como as outras mídias (`anotarMidia`):
   * «carregando» ao pedir, «pronta» depois do `decode()`, «recusada» nas três
   * saídas — o papel errado, a carga que falhou e a imagem que não
   * decodificou. Sem nada pedido, a anotação sai. Era a lacuna T2 m4 do Plano
   * 1D: um mapa recusado não era contado por bloco nenhum da aba DIAGNÓSTICO.
   */
  buscarFundoDaTela(elem, plano) {
    const fundo = elem.__fundoDaTela;
    if (!fundo || fundo.cancelado) return;
    const declarado = plano.no.fundo;
    const chave = declarado ? JSON.stringify(declarado) : "";
    if (chave === fundo.pedido) return;
    fundo.pedido = chave;
    fundo.imagem = null;
    if (!declarado) {
      this.esquecerMidia(elem);
      return;
    }

    // O fundo da tela só mostra imagem: o som recusado pelo teto chega como o
    // som que era (`soImagem`).
    const vindo = soImagem(declarado.doServidor
      ? this.dono.carregarMidiaDoServidor(
          Number(declarado.doServidor.canal) || 0,
          declarado.doServidor.pedido ?? {},
          typeof declarado.doServidor.campo === "string" && declarado.doServidor.campo
            ? declarado.doServidor.campo
            : "bytes",
        )
      : typeof declarado.fonte === "string" && declarado.fonte
        ? this.dono.carregarMidia(declarado.fonte)
        : null);
    // Um fundo sem origem não é mídia nenhuma: a anotação do pedido anterior
    // não pode ficar valendo por ele.
    if (!vindo) {
      this.esquecerMidia(elem);
      return;
    }
    this.anotarMidia(elem, "carregando", "", Boolean(plano.cartao));

    // **Aplicar fica fora da recusa** (`.then(aplicar, recusar)`): só a busca
    // e o `decode()` caem em `recusar`. Uma repintura que lança encontra o
    // mapa posto e anotado «pronta», e não vira «fundo-falhou» — ver
    // `dizerTropecoDaMidia`.
    const aplicar = (img) => {
      if (!img || fundo.cancelado || this.solta || !this.dono.podeFalar()) return;
      if (fundo.pedido !== chave) return;
      fundo.imagem = img;
      this.anotarMidia(elem, "pronta");
      // Repinta **agora**: a imagem chegou depois do desenho que a pediu, e
      // esperar o próximo deixaria o mapa aparecendo quatro segundos tarde.
      this.pintarTela(elem, plano);
    };
    const recusar = (falha) => {
      if (fundo.cancelado || this.solta) return;
      const porque = motivoDaFalha(falha);
      // A anotação é a do pedido **de agora**: a recusa de um fundo que o MOD
      // já trocou continua dita a ele e ao registro, como sempre foi, mas não
      // pisa o «carregando» ou o «pronta» do fundo que veio depois.
      if (fundo.pedido === chave) this.anotarMidia(elem, "recusada", porque);
      this.dono.falar({
        nome: "tela",
        chave: plano.no.chave ?? "",
        estado: "fundo-falhou",
        porque,
      });
      this.dizerRecusaDeMidia(plano.no.chave ?? "", `falhou no fundo da tela: ${porque}`);
    };
    vindo.then((midia) => {
      // As três perguntas de sempre, depois do `await`: a tela pode ter saído,
      // a região pode estar solta, e a sessão pode ter acabado.
      if (fundo.cancelado || this.solta || !this.dono.podeFalar()) return;
      if (fundo.pedido !== chave) return;
      if (midia.papel !== "imagem") {
        this.anotarMidia(elem, "recusada", `o fundo precisa ser imagem, e os bytes são ${midia.papel}`);
        this.dizerRecusaDeMidia(plano.no.chave ?? "", `recusada no fundo da tela: o arquivo é ${midia.papel}, e fundo só mostra imagem`);
        return;
      }
      // O `onload` virou o `decode()` da própria imagem que se pinta. Ele não
      // tinha par: a imagem que o navegador não abria não chegava a lugar
      // nenhum, e a tela ficava sem o mapa e sem uma palavra. A recusa do
      // `decode()` cai em `recusar`, que a diz ao MOD e ao registro.
      return provarImagem(midia.uri);
    }).then(aplicar, recusar)
      .catch((falha) => this.dizerTropecoDaMidia("o fundo da tela", plano.no.chave, falha));
  }

  /** Pinta os traços que o MOD declarou, e só eles. */
  pintarTela(elem, plano) {
    const lado = (valor, padrao) => {
      const n = Number(valor);
      if (!Number.isFinite(n) || n <= 0) return padrao;
      return Math.min(Math.round(n), LIMITES_DA_REGIAO.ladoDaTela);
    };
    const largura = lado(plano.no.largura, 240);
    const altura = lado(plano.no.altura, 160);
    // Mexer em `width`/`height` limpa a tela, então só quando mudou de verdade.
    if (elem.width !== largura) elem.width = largura;
    if (elem.height !== altura) elem.height = altura;

    const pincel = elem.getContext?.("2d");
    if (!pincel) return;
    pincel.clearRect(0, 0, elem.width, elem.height);

    // **O fundo primeiro, e dentro da mesma tela.** Ver `montarTela`.
    this.buscarFundoDaTela(elem, plano);
    const fundo = elem.__fundoDaTela;
    if (fundo?.imagem) {
      // Esticado para a tela declarada: as coordenadas das figuras são as da
      // cena, e um mapa desenhado noutra escala poria a peça fora da sala.
      pincel.drawImage(fundo.imagem, 0, 0, elem.width, elem.height);
    }

    const estilo = getComputedStyle(elem);
    pincel.strokeStyle = estilo.getPropertyValue("color") || "#ffffff";
    pincel.lineWidth = 2;
    pincel.lineCap = "round";
    pincel.lineJoin = "round";
    // **As figuras primeiro, os traços por cima.** Um tabuleiro é figura e o
    // que se rabisca nele é traço; pintar na outra ordem esconderia o rabisco
    // atrás da peça que veio depois.
    this.pintarFiguras(pincel, elem, plano);

    const tracos = Array.isArray(plano.no.tracos) ? plano.no.tracos : [];
    for (const traco of tracos.slice(0, LIMITES_DA_REGIAO.tracos)) {
      const pontos = Array.isArray(traco) ? traco.slice(0, LIMITES_DA_REGIAO.pontos) : [];
      if (pontos.length < 2) continue;
      pincel.beginPath();
      pontos.forEach((ponto, i) => {
        const x = Number(ponto?.x);
        const y = Number(ponto?.y);
        if (!Number.isFinite(x) || !Number.isFinite(y)) return;
        if (i === 0) pincel.moveTo(x, y);
        else pincel.lineTo(x, y);
      });
      pincel.stroke();
    }
    if (tracos.length > LIMITES_DA_REGIAO.tracos) this.anotarRecusado("teto-de-tracos", chaveDoNo(plano.no));
  }

  /**
   * As figuras que o MOD declarou, pintadas e **guardadas para o acerto**.
   *
   * É o que separa uma tela de rabisco de um tabuleiro. Um traço é o gesto de
   * quem desenha; uma figura é uma coisa que está lá — uma peça, uma parede,
   * uma sala — e que pode ser **pega**. O MOD declara a figura com uma chave, o
   * produto guarda onde ela ficou, e o evento de arraste diz qual foi pega.
   *
   * Sem isto, arrastar uma peça só dava ao MOD um par de coordenadas, e cabia a
   * ele descobrir o que havia ali — refazendo o acerto que o produto acabou de
   * fazer para pintar, e refazendo-o pior, porque ele não sabe a ordem em que
   * as figuras ficaram na tela.
   *
   * A gramática é pequena pela mesma razão da outra: cada tipo novo é uma
   * decisão de API em vez de um MOD descobrir que consegue.
   */
  pintarFiguras(pincel, elem, plano) {
    const declaradas = Array.isArray(plano.no.figuras) ? plano.no.figuras : [];
    const figuras = declaradas.slice(0, LIMITES_DA_REGIAO.figuras);
    if (declaradas.length > figuras.length) this.anotarRecusado("teto-de-figuras", chaveDoNo(plano.no));
    // A lista de acerto é refeita a cada pintura: ela **é** o que está na tela,
    // e uma lista velha faria o arraste pegar uma peça que já saiu.
    const acerto = [];
    const num = (valor, padrao = 0) => {
      const n = Number(valor);
      return Number.isFinite(n) ? n : padrao;
    };
    for (const figura of figuras) {
      if (!figura || typeof figura !== "object") continue;
      const x = num(figura.x);
      const y = num(figura.y);
      const largura = Math.max(0, num(figura.largura));
      const altura = Math.max(0, num(figura.altura));
      const cor = COR_DA_FIGURA.test(figura.cor ?? "") ? figura.cor : null;
      pincel.save();
      if (cor) {
        pincel.fillStyle = cor;
        pincel.strokeStyle = cor;
      }
      switch (figura.tipo) {
        case "retangulo":
          if (figura.preenchida === false) pincel.strokeRect(x, y, largura, altura);
          else pincel.fillRect(x, y, largura, altura);
          acerto.push({ chave: figura.chave, x, y, largura, altura });
          break;
        case "circulo": {
          const raio = Math.max(0, num(figura.raio));
          pincel.beginPath();
          pincel.arc(x, y, raio, 0, Math.PI * 2);
          if (figura.preenchida === false) pincel.stroke();
          else pincel.fill();
          acerto.push({ chave: figura.chave, x: x - raio, y: y - raio, largura: raio * 2, altura: raio * 2 });
          break;
        }
        case "texto": {
          const texto = String(figura.dentro ?? "").slice(0, 120);
          if (!texto) break;
          const corpo = Math.min(Math.max(num(figura.corpo, 12), 6), 64);
          pincel.font = `${corpo}px ${getComputedStyle(elem).fontFamily || "monospace"}`;
          pincel.textBaseline = "top";
          pincel.fillText(texto, x, y);
          acerto.push({
            chave: figura.chave,
            x,
            y,
            largura: pincel.measureText(texto).width,
            altura: corpo,
          });
          break;
        }
        case "linha": {
          pincel.beginPath();
          pincel.moveTo(x, y);
          pincel.lineTo(num(figura.ate_x, x), num(figura.ate_y, y));
          pincel.stroke();
          // Uma linha não é pega: ela é parede, régua, grade. Dar-lhe área de
          // acerto faria uma grade roubar o toque de toda peça em cima dela.
          break;
        }
        default:
          // Um tipo que a API não conhece não vira retângulo por conveniência.
          this.anotarRecusado("figura-desconhecida", { ...chaveDoNo(plano.no), tipo: String(figura?.tipo ?? "").slice(0, 32) });
          break;
      }
      pincel.restore();
    }
    // **A última declarada está por cima**, e é ela que o toque encontra
    // primeiro: o acerto percorre ao contrário da pintura.
    this.acertoDaTela.set(elem, acerto.reverse());
  }

  // ------------------------------------------------------------ mídia

  /**
   * Mídia **gerenciada**: o produto monta, toca, para e solta.
   *
   * O MOD nomeia um arquivo que o manifesto dele declarou, e o produto o lê, o
   * reconhece pelos bytes e o monta. O MOD nunca tem o elemento na mão.
   *
   * Três coisas que só existem por ser gerenciada:
   *
   * - **o tipo vem dos bytes**, e o elemento sai do tipo — um MOD não escolhe
   *   o decodificador em que seus bytes caem;
   * - **a conta é por região**, em número e em bytes, e é ela que impede um MOD
   *   de montar mídia até a memória acabar. O som conta duas vezes: o arquivo,
   *   aqui, e o som decodificado, que o WebAudio segura inteiro, em
   *   `carregarSom` — os bytes comprimidos sozinhos deixariam dez MiB de MP3
   *   virarem centenas de MB;
   * - **o carregamento tem dono**. Sair durante o carregamento é o caso que a
   *   diretriz manda exercitar, e a resposta que chega depois da saída não
   *   monta nada: ela encontra a região já solta.
   */
  montarMidia(elem, plano) {
    // De qual bolso esta mídia sai. Decidido **aqui**, e guardado na closure:
    // decidi-lo depois do `await` exigiria um campo de instância, e um campo
    // de instância estaria valendo a mídia errada quando duas carregam juntas.
    const bolso = plano.cartao
      ? {
          conta: "bytesDeCartao", teto: LIMITES_DO_CARTAO.bytesDeMidia, quantas: "midiasDeCartao",
          contaDoSom: "bytesDeSomDeCartao", tetoDoSom: LIMITES_DO_CARTAO.bytesDeSomDecodificado,
        }
      : {
          conta: "bytesDeMidia", teto: LIMITES_DA_REGIAO.bytesDeMidia, quantas: "midias",
          contaDoSom: "bytesDeSomDecodificado", tetoDoSom: LIMITES_DA_REGIAO.bytesDeSomDecodificado,
        };
    // `carga` conta as cargas do som (`carregarSom`): a que um destino
    // devolveu no meio do caminho não vira tocador (`devolverOsSons`).
    const estado = {
      elemento: null, som: null, cancelado: false, bytes: 0, bytesDoSom: 0, bolso, ouvintes: [], recusaDita: null,
      carga: 0,
    };
    this.somDaMidia.set(elem, {
      tocador: null, tocar: null, recusar: null, declarado: undefined, quer: false, terminou: false,
      cartao: Boolean(plano.cartao), montagem: null, adiado: null, carregando: false,
    });
    this.guardar(elem, `midia ${plano.chave}`, () => {
      estado.cancelado = true;
      const tocador = estado.elemento;
      // **Os ouvintes saem por nome**, e não por o nó ser descartado. Um nó
      // solto leva os ouvintes dele embora, mas só quando o coletor passa — e
      // até lá cada um deles segura esta região, que segura a instância.
      for (const [nome, fn] of estado.ouvintes) tocador?.removeEventListener(nome, fn);
      estado.ouvintes.length = 0;
      // **O som para e solta o que decodificou.** Uma fonte de WebAudio está
      // ligada à saída de som, e não ao documento: tirar o nó da página não a
      // cala. É o «som sem dono» do topo deste arquivo, por outra porta.
      estado.som?.soltar();
      estado.som = null;
      this.somDaMidia.delete(elem);
      // Uma imagem solta a fonte: fora do documento com `src`, ela segura os
      // bytes decodificados até o coletor passar.
      tocador?.removeAttribute("src");
      this[bolso.conta] -= estado.bytes;
      this[bolso.contaDoSom] -= estado.bytesDoSom;
      this.somDoMod.bytes -= estado.bytesDoSom;
      estado.bytesDoSom = 0;
      this.contagem[bolso.quantas] -= 1;
      this.esquecerMidia(elem);
    });
    elem.dataset.estado = "carregando";
    this.anotarMidia(elem, "carregando", "", Boolean(plano.cartao));
    // **Duas origens, e só duas.** Do pacote, por um arquivo que o manifesto
    // declara; ou do servidor deste MOD, por uma operação dele. Não há uma
    // terceira, e a que faltaria — um endereço qualquer — é justamente a que
    // faria a janela de quem conversa buscar bytes na rede de um estranho.
    const doServidor = plano.no.doServidor;
    const caminho = typeof plano.no.fonte === "string" ? plano.no.fonte : "";
    const vindo = doServidor
      ? this.dono.carregarMidiaDoServidor(...pedidoAoServidor(doServidor))
      : caminho
        ? this.dono.carregarMidia(caminho)
        : null;
    if (!vindo) {
      elem.dataset.estado = "sem-fonte";
      this.anotarMidia(elem, "recusada", "a declaração não traz «fonte» nem «doServidor»");
      this.dizerRecusaDeMidia(plano.no.chave ?? "", "a declaração não traz «fonte» nem «doServidor»");
      return;
    }

    vindo.then(async (midia) => {
      // **As três perguntas, depois do `await`.** A região pode ter sido
      // solta, o nó pode ter saído da árvore, e a sessão pode ter acabado —
      // e montar mídia em qualquer um dos três casos é tocar som de uma
      // sessão que já não existe.
      if (estado.cancelado || this.solta || !this.dono.podeFalar()) return;
      if (this[bolso.conta] + midia.bytes > bolso.teto) {
        // O porquê vai ao MOD com os números, como no teto do som
        // decodificado (`carregarSom`): sem ele, «recusada» por teto e
        // «recusada» por falta de um gesto chegavam iguais. E vai à anotação
        // que a aba DIAGNÓSTICO lê, com o lugar.
        const porque = `${midia.bytes} bytes somados aos ${this[bolso.conta]} já montados passam do teto de ${bolso.teto}`;
        elem.dataset.estado = "cheia";
        this.anotarMidia(elem, "recusada", `${porque} bytes de mídia deste lugar`, undefined, `bytes de mídia:${bolso.teto}`);
        this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "recusada", porque });
        this.dizerRecusaDeMidia(plano.no.chave ?? "", `recusada: ${porque}`);
        return;
      }
      // Contados **agora**, e não quando o som terminar de decodificar: os
      // bytes do som ainda levam mais duas voltas, e outra mídia que chegasse
      // nesse meio tempo caberia num teto que esta já está ocupando. O que o
      // som ocupa decodificado é contado à parte, em `carregarSom`, quando se
      // sabe.
      estado.bytes = midia.bytes;
      this[bolso.conta] += midia.bytes;
      // O papel veio do Rust, e ele saiu dos bytes: um MOD não escolhe o
      // decodificador em que os bytes dele caem.
      if (midia.papel === "som") {
        await this.montarSom(elem, plano, estado, doServidor ? { uri: midia.uri } : { caminho });
        return;
      }
      const tocador = elemento("img", "regiao-de-mod-tocador");
      tocador.alt = typeof plano.no.descricao === "string" ? plano.no.descricao : "";
      tocador.src = midia.uri;
      estado.elemento = tocador;
      elem.dataset.estado = "pronta";
      this.anotarMidia(elem, "pronta");
      elem.append(tocador);
      // Uma imagem que o navegador não decodifica é dita ao MOD, ao
      // diagnóstico e a quem hospeda, e não fica como um quadrado quebrado sem
      // explicação. É a recusa que nem o Rust nem a conta viram: os bytes
      // chegaram e couberam, e o `<img>` não os abriu.
      const naoAbriu = () => {
        this.anotarMidia(elem, "recusada", "o navegador não decodificou a imagem");
        this.dono.falar({ nome: "midia", chave: plano.no.chave ?? "", estado: "falhou" });
        this.dizerRecusaDeMidia(plano.no.chave ?? "", "o elemento de mídia não abriu (evento error)");
      };
      tocador.addEventListener("error", naoAbriu);
      estado.ouvintes.push(["error", naoAbriu]);
    }).catch((falha) => {
      if (estado.cancelado || this.solta) return;
      // O som do servidor que o Rust recusou pelo teto do som, antes de
      // servi-lo: é o teto, e não uma falha de carga (`carregarSom`).
      const peloTeto = recusaDoSomGrandeDemais(falha);
      if (peloTeto !== null) {
        this.recusarPeloTetoDoSom(elem, plano, estado, peloTeto);
        return;
      }
      elem.dataset.estado = "falhou";
      const porque = motivoDaFalha(falha);
      this.anotarMidia(elem, "recusada", porque);
      this.dono.falar({
        nome: "midia",
        chave: plano.no.chave ?? "",
        estado: "falhou",
        porque,
      });
      this.dizerRecusaDeMidia(plano.no.chave ?? "", `falhou ao carregar: ${porque}`);
    });
  }

  /**
   * O som de um MOD: bytes por `invoke`, decodificados por WebAudio, e um
   * botão do produto para tocar e pausar.
   *
   * Os bytes vêm de dois lugares, como a mídia: do pacote, por
   * `dono.bytesDoSom` (o comando `som_do_mod`, que entrega os bytes crus de um
   * arquivo que o manifesto declara); ou do servidor do MOD, pelo `data:` que
   * `midia_em_bytes` já devolveu — lido como texto, nunca entregue a um
   * elemento de mídia. Quem os pede e decodifica é `carregarSom`.
   *
   * **O som do pacote atravessa a ponte uma vez só**, cru, pelo `som_do_mod`
   * (P49-7b). O `midia_do_mod`, que `montarMidia` chama para saber o papel e
   * os bytes a contar, devolve para um som só esses dois, sem `uri`: a
   * origem do pacote é o caminho, e nunca o `data:`.
   *
   * **O som decodificado tem teto**, somado por bolso
   * (`LIMITES_DA_REGIAO.bytesDeSomDecodificado`, e o do cartão): o WebAudio
   * guarda o som inteiro em float32 desde que o decodifica, e o teto de bytes
   * de `montarMidia` conta o arquivo comprimido. Acima dele, o som é recusado
   * com as palavras daquele teto — figura «cheia», `recusada` ao MOD com os
   * números —, e não vira tocador. **O Rust corta antes o som que sozinho já
   * passaria dele** (P49-7a): os bytes, ou a resposta do servidor, chegam
   * recusados com `som-grande-demais-decodificado`, e a recusa é a mesma do
   * teto, e não uma falha de carga (`recusarPeloTetoDoSom`). O som do pacote
   * chega recusado na montagem, fora de uma contribuição, e no pedido de
   * tocar, numa contribuição; o do servidor, na montagem — numa contribuição,
   * uma vez por destino —, e também no pedido de tocar, quando o destino que
   * tomou a marca sem o `data:` pede o som de novo ao servidor e o arquivo
   * mudou nesse meio tempo.
   *
   * **O botão substitui o `<audio controls>`**, que era o único jeito de uma
   * pessoa tocar um som que o MOD não mandou tocar. Ele não existe num cartão
   * nem numa contribuição: os dois são montados com o perfil do cartão
   * (`plano.cartao`), que não recebe foco (ver `FORMAS_DO_CARTAO`), e o som dali
   * toca só quando o MOD declara `tocando`.
   *
   * **Numa contribuição, os sons moram num destino só.** Uma contribuição sem
   * alvo é montada uma vez por destino — um renderer por canal, ou por pessoa
   * na lista —, e todos recebem o mesmo `sonsDaContribuicao`. O primeiro
   * destino que chega aqui toma os sons dela, e é o único que pede os bytes,
   * decodifica, conta no teto e toca — **todos** os sons da contribuição. Nos
   * outros, a figura assenta sem tocador: num cartão um som não tem o que
   * mostrar, e ela sai das anotações, porque o som não está ali — o
   * diagnóstico o conta uma vez, onde ele está de pé. Por destino, um
   * `pessoa.cartao` sem alvo numa sala de 64 pessoas pedia, decodificava e
   * segurava 64 cópias do mesmo som, e todas tocavam juntas.
   *
   * **E só decodificam quando o MOD manda tocar** (P49-7c). Sem botão, um som
   * de contribuição declarado parado só toca quando o MOD o declara
   * `tocando: true`, e decodificá-lo antes era segurar o som inteiro por nada —
   * em cada uma das até 128 contribuições de pé de um MOD. No destino que
   * toma os sons, a figura assenta «pronta», com o tamanho do arquivo na
   * anotação: o Rust já conferiu o papel e o teto de arquivo, e o arquivo já
   * está contado (`esperarOPedidoDeTocar`). O pedido de tocar é o que pede os
   * bytes e decodifica (`pedirParaTocar`), e o teto do bolso vale ali, com a
   * mesma recusa. O primeiro toque espera a decodificação.
   *
   * A marca é por contribuição, e não por som: uma por som precisaria dizer
   * qual nó é qual em todos os destinos, e a chave do plano não diz — a
   * posição recomeça dentro de cada contêiner, e dois sons diferentes saíam
   * com a mesma, o segundo calado sem aviso. **Ela volta quando o destino que
   * a tomou sai da tela** (P49-8): o nó dele saiu do documento, e a
   * contribuição continua desenhada noutro. Ele solta os tocadores e devolve a
   * marca (`devolverOsSons`), e um destino que desenha a toma na mesma
   * varredura (`tomarOsSonsDevolvidos`) — sem isso, o som ficava preso no lugar
   * que ninguém via, e o `tocando` religado era recusado como fora da tela. O
   * som que tocava recomeça, do começo, no destino que tomou a marca — outro,
   * ou o mesmo que volta à tela sem ninguém a ter tomado —, e os outros ficam
   * calados (`herdarOSom`). Na
   * saída, os destinos saem juntos (`soltarMontagem`, ou a saída da instância),
   * e um destino que não montou é solto antes de um som chegar aqui.
   *
   * **Toda recusa é dita a quem hospeda**, como o `.catch` de `montarMidia` e o
   * `play()` recusado do `<audio>` já eram (`dizerRecusaDeMidia`): o som que
   * não chegou, o que não decodificou e o que não começou — por um caminho só,
   * `recusou`, seja o áudio da janela que não liga no prazo (com o que o
   * navegador respondeu, quando respondeu), seja o pedido de tocar que
   * rejeita.
   *
   * @param {{ uri: string } | { caminho: string }} origem
   */
  async montarSom(elem, plano, estado, origem) {
    const chave = plano.no.chave ?? "";
    const entrada = this.somDaMidia.get(elem) ?? {};
    // **O som que não começou, por um caminho só.** O evento ao MOD — com o
    // motivo, em `porque` — e a anotação saem a cada vez: são deles, e o MOD
    // pode dizer à pessoa que aperte alguma coisa, ou que abra a página. O
    // registro sai **uma vez por motivo**, por tocador
    // (`estado.recusaDita`): um MOD que liga e desliga o `tocando` sem um gesto
    // de quem usa teria uma recusa por alternância, num `seele.log` que só gira
    // na abertura e numa porta da janela sem balde.
    //
    // Quem chama confere antes se o som ainda é de alguém (`estado.cancelado`,
    // `this.solta`): uma recusa que chega depois de a região sair, ou de o MOD
    // tirar o nó, não vai ao registro, nem ao MOD, nem recria a anotação.
    //
    // Amarrada aqui, e não com o tocador: o pedido de tocar que um destino
    // devolve no meio da carga também é dito por ela (`devolverOsSons`).
    const recusou = (motivo) => {
      this.anotarMidia(elem, "recusada", motivo);
      this.dono.falar({ nome: "midia", chave, estado: "recusada", porque: motivo });
      if (estado.recusaDita === motivo) return;
      estado.recusaDita = motivo;
      this.dizerRecusaDeMidia(chave, `não tocou: ${motivo}`);
    };
    const montagem = { plano, estado, origem, recusou };
    entrada.recusar = recusou;
    // Numa contribuição, só o destino que tomou os sons dela segue daqui.
    // Antes de qualquer `await`: dois destinos que chegam juntos não podem os
    // dois achar a marca vaga. Os outros guardam o adiamento: a marca pode
    // voltar, e um deles tomá-la (`tomarOsSonsDevolvidos`).
    //
    // **O que a montagem guardada segura** — e só numa contribuição, onde
    // alguém a lê de novo (o pedido de tocar, e `devolverOsSons`); fora de
    // uma, ela morre com a carga. Do pacote, o caminho: os bytes vêm de
    // `som_do_mod` no pedido de tocar. Do servidor do MOD, o `data:` que
    // `midia_em_bytes` devolveu (`origem.uri`) fica **só no destino que tomou
    // o som, e só enquanto o som espera o pedido de tocar**. Ele sai:
    // - quando a carga tem os bytes (`carregarSom`);
    // - quando a janela não tem WebAudio para carregá-lo
    //   (`esperarOPedidoDeTocar`);
    // - quando o destino devolve a marca (`devolverOsSons`), também de um som
    //   recusado;
    // - quando o som chega a um destino com a marca e herda uma recusa
    //   (`herdarOSom`).
    // Sobra um caminho, que o produto não percorre: a carga que volta antes de
    // ler os bytes — a janela que perde o WebAudio entre a montagem e o pedido,
    // ou um `data:` sem vírgula, que o Rust não devolve —, e aí o texto fica
    // até o destino devolver a marca, ou o nó sair. Fora de uma contribuição,
    // a montagem não é guardada, e nenhum caminho o segura. Antes, guardado em
    // cada destino e pela vida do nó, ele era 1,33 vez o arquivo vezes os
    // destinos — um som de 10 MiB num `pessoa.cartao` de 64 pessoas segurava
    // uns 850 MB de texto. Os outros destinos guardam o plano, que traz o
    // `doServidor`, e o que tomar a marca pede o som de novo ao servidor no
    // pedido de tocar.
    if (this.sonsDaContribuicao) {
      const sons = this.sonsDaContribuicao;
      if (!this.tomouOsSons && (sons.tomados || sons.devolvidos)) {
        const semOData = { ...montagem, origem: origem.caminho === undefined ? {} : origem };
        entrada.montagem = semOData;
        entrada.adiado = semOData;
        elem.dataset.estado = "pronta";
        this.esquecerMidia(elem);
        // **A marca devolvida é tomada por um caminho só**, com todos os sons
        // deste destino e só com o nó dele no documento
        // (`tomarOsSonsDevolvidos`). Tomada aqui, fora da tela, o som herdado
        // que tocava decodificava para ser recusado como fora da tela, e os
        // outros sons da herança ficavam presos nela. Daqui não se pergunta
        // `aContribuicaoPinta`, que é de `base.js`: a segurança depende de o
        // destino que não desenha a contribuição sair do documento, como sai
        // no desenho de hoje.
        if (!sons.tomados) this.tomarOsSonsDevolvidos();
        return;
      }
      if (!this.tomouOsSons) this.tomarAMarca();
      entrada.montagem = montagem;
      entrada.adiado = montagem;
      // Um som que chega depois de este destino tomar uma marca devolvida
      // segue a mesma regra dos que já estavam aqui (`herdarOSom`).
      this.herdarOSom(elem, entrada, this.herdados ? this.lugaresDasMidias() : new Map());
      return;
    }
    await this.carregarSom(elem, montagem);
  }

  /**
   * Assenta o som de uma contribuição no destino que segura os sons dela,
   * **sem pedir os bytes** (P49-7c): a figura diz «pronta», e a anotação diz
   * o tamanho do arquivo, que o Rust já conferiu — o papel e o teto de
   * arquivo — e que `montarMidia` já contou. Quem pede os bytes e decodifica
   * é o pedido de tocar (`pedirParaTocar`), que `aplicarTocando` faz daqui
   * mesmo quando o MOD já declarou `tocando: true` — e aí o som segue
   * «carregando» até decodificar.
   *
   * Uma janela sem WebAudio é dita aqui, e não no pedido de tocar: ela não
   * vai tocar o som nunca, e uma figura «pronta» até lá esconderia isso.
   */
  esperarOPedidoDeTocar(elem) {
    const som = this.somDaMidia.get(elem);
    const montagem = som?.adiado;
    if (!montagem) return;
    const { plano, estado } = montagem;
    if (!janelaTocaSomDeMod()) {
      // O som não vai carregar nunca: o `data:` do servidor que a montagem
      // guardava para o pedido de tocar não tem mais quem o leia.
      som.adiado = null;
      delete montagem.origem.uri;
      this.falharOSom(elem, plano, "esta janela não oferece WebAudio");
      return;
    }
    elem.dataset.estado = "pronta";
    this.anotarMidia(
      elem,
      "pronta",
      `${estado.bytes} bytes de arquivo, já conferidos; o som decodifica quando o MOD mandar tocar`,
      Boolean(plano.cartao),
    );
    // O som que o MOD já declarou `tocando` recebe o pedido agora, e volta a
    // «carregando» até decodificar (`pedirParaTocar`).
    this.aplicarTocando(elem);
  }

  /**
   * Pede os bytes de um som, decodifica, confere o teto do som decodificado e
   * monta o tocador — e aplica o `tocando` que o MOD declarou.
   *
   * Na montagem, para o som de uma região, de uma superfície ou de um cartão
   * (`montarSom`); no pedido de tocar, para o de uma contribuição
   * (`pedirParaTocar`).
   *
   * **Uma carga é desta montagem enquanto `estado.carga` for a dela.** O
   * destino que devolve os sons de uma contribuição no meio do caminho conta
   * mais uma (`devolverOsSons`): os bytes e a decodificação que chegam depois
   * não viram tocador num destino que já não os segura, nem contam no bolso
   * dele.
   *
   * @param {{ plano: object, estado: object, origem: object, recusou: (motivo: string) => void }} montagem
   */
  async carregarSom(elem, montagem) {
    const { plano, estado, origem, recusou } = montagem;
    const chave = plano.no.chave ?? "";
    estado.carga += 1;
    const carga = estado.carga;
    const deAlguem = () => !estado.cancelado && !this.solta && estado.carga === carga;
    const falhou = (motivo) => {
      if (!deAlguem()) return;
      this.falharOSom(elem, plano, motivo);
    };
    // **Nada de áudio da janela aqui.** O som é decodificado num contexto
    // fora do tempo, e o de tempo real — o que segura a saída do sistema — só
    // nasce quando alguém toca: ver `contextoDeSomDeMod`.
    if (!janelaTocaSomDeMod()) {
      falhou("esta janela não oferece WebAudio");
      return;
    }
    // **O dono que não oferece `bytesDoSom` é dito pelo nome** (P51-25): o
    // som de um laboratório com um dono escrito antes do som chegava ao MOD
    // com o `TypeError` do motor, que diz onde a janela tropeçou, e não o
    // que falta no dono.
    if (origem.caminho !== undefined && typeof this.dono.bytesDoSom !== "function") {
      falhou("o dono desta região não oferece bytesDoSom");
      return;
    }
    // **Três origens dos bytes.** Do pacote, por `som_do_mod`; do servidor, o
    // `data:` que a montagem trouxe; ou, num destino de contribuição que tomou
    // o som sem ter guardado o `data:` (ver `montarSom`), o servidor de novo,
    // pelo mesmo pedido da montagem.
    let bytes;
    try {
      if (origem.caminho !== undefined) {
        bytes = bufferDoSom(await this.dono.bytesDoSom(origem.caminho));
      } else if (origem.uri !== undefined) {
        bytes = bufferDaUri(origem.uri);
      } else {
        const midia = await this.dono.carregarMidiaDoServidor(...pedidoAoServidor(plano.no.doServidor ?? {}));
        if (midia?.papel !== "som") throw new Error("o servidor do MOD não devolveu um som no pedido de tocar");
        if (!deAlguem() || !this.dono.podeFalar()) return;
        // **A conta do teto de bytes é a da resposta nova**, e não a da
        // montagem: o servidor do MOD pode ter mudado o arquivo nesse meio
        // tempo. A recusa, quando não cabe, é a de `montarMidia`.
        const { conta, teto } = estado.bolso;
        const novos = Number.isFinite(midia.bytes) && midia.bytes >= 0 ? midia.bytes : estado.bytes;
        const dosOutros = this[conta] - estado.bytes;
        if (dosOutros + novos > teto) {
          const porque = `${novos} bytes somados aos ${dosOutros} já montados passam do teto de ${teto}`;
          const motivo = `${porque} bytes de mídia deste lugar`;
          const tetoDaRecusa = `bytes de mídia:${teto}`;
          const recusado = this.somDaMidia.get(elem);
          if (recusado) recusado.recusa = { figura: "cheia", motivo, teto: tetoDaRecusa };
          elem.dataset.estado = "cheia";
          this.anotarMidia(elem, "recusada", motivo, undefined, tetoDaRecusa);
          this.dono.falar({ nome: "midia", chave, estado: "recusada", porque });
          this.dizerRecusaDeMidia(chave, `recusada: ${porque}`);
          return;
        }
        this[conta] = dosOutros + novos;
        estado.bytes = novos;
        bytes = bufferDaUri(midia.uri);
      }
    } catch (falha) {
      // **O Rust recusou pelo teto do som, antes do pico** (P49-7a): é o
      // mesmo não do teto conferido abaixo, depois de decodificar. Na
      // montagem, para o som de uma região; no pedido de tocar, para o de uma
      // contribuição.
      const peloTeto = recusaDoSomGrandeDemais(falha);
      if (peloTeto !== null) {
        if (deAlguem()) this.recusarPeloTetoDoSom(elem, plano, estado, peloTeto);
        return;
      }
      falhou(motivoDaFalha(falha));
      return;
    }
    // **O `data:` não fica.** Os bytes já estão aqui, e o texto é 1,33 vez o
    // arquivo: guardado na montagem, ele ficava de pé pela vida do nó. Uma
    // carga seguinte do mesmo som — num destino que devolveu a marca e a toma
    // de novo — o pede de novo ao servidor.
    delete origem.uri;
    if (!deAlguem() || !this.dono.podeFalar()) return;
    let som;
    try {
      som = await decodificarSomDeMod(bytes);
    } catch (falha) {
      falhou(`o som não decodificou: ${motivoDaFalha(falha)}`);
      return;
    }
    if (!deAlguem() || !this.dono.podeFalar()) return;
    // **O que o som ocupa decodificado**, somado ao que já está de pé neste
    // bolso. Float32, quatro bytes por amostra, por canal, na taxa da
    // decodificação (`TAXA_DA_DECODIFICACAO`) — é o que o `AudioBuffer` segura
    // enquanto o tocador existir.
    // Acima do teto, o som é largado aqui mesmo: sem tocador, ninguém o segura.
    //
    // A recusa é a do teto de bytes de `montarMidia`, com as mesmas palavras —
    // figura «cheia», `recusada` ao MOD com o porquê e os números, e
    // «recusada» no registro —: os dois são o mesmo tipo de não, e um MOD não
    // tem de tratar um deles como falha de carga. Numa contribuição, ela
    // chega no pedido de tocar, que é quando o som decodifica.
    const { contaDoSom, tetoDoSom } = estado.bolso;
    const ocupa = som.length * som.numberOfChannels * 4;
    if (this[contaDoSom] + ocupa > tetoDoSom) {
      this.recusarPeloTetoDoSom(
        elem,
        plano,
        estado,
        `o som decodificado ocupa ${ocupa} bytes, e com os ${this[contaDoSom]} já de pé passa do teto de ${tetoDoSom} bytes de som deste lugar`,
      );
      return;
    }
    // **E o teto do MOD inteiro**, somando os lugares dele
    // (`LIMITES_DO_MOD.bytesDeSomDecodificado`): cada bolso cabe no dele, e
    // um MOD tem muitos.
    const tetoDoMod = LIMITES_DO_MOD.bytesDeSomDecodificado;
    if (this.somDoMod.bytes + ocupa > tetoDoMod) {
      this.recusarPeloTetoDoSom(
        elem,
        plano,
        estado,
        `o som decodificado ocupa ${ocupa} bytes, e com os ${this.somDoMod.bytes} que o MOD já segura de pé, somando os lugares dele, passa do teto de ${tetoDoMod} bytes de som do MOD`,
        `bytes de som do MOD:${tetoDoMod}`,
      );
      return;
    }
    estado.bytesDoSom = ocupa;
    this[contaDoSom] += ocupa;
    this.somDoMod.bytes += ocupa;

    let pintar = () => {};
    const entrada = this.somDaMidia.get(elem) ?? {};
    const tocador = new TocadorDeSomDeMod(som, (aviso, comGesto, naoLigou, suspensoPeloProduto) => {
      if (estado.cancelado || this.solta) return;
      pintar();
      // Só o fim natural deixa o som pronto para a declaração religar: um
      // pausado — pela pessoa ou pelo produto — e um recusado, não. Ver
      // `aplicarTocando`.
      entrada.terminou = aviso === "terminou";
      if (aviso === "recusada") {
        // Com o clique de quem usa, a frase não diz «sem um gesto»: houve um,
        // e o áudio da janela não ligou mesmo assim. Nem quando quem parou o
        // áudio foi o próprio produto, pelo silêncio: ali não falta gesto
        // nenhum, falta a saída acordar — e «a tempo» só quando o prazo
        // venceu, e não quando o navegador recusou antes dele. E o que o
        // navegador respondeu vai junto, quando ele respondeu.
        const frase = comGesto
          ? "o áudio da janela não ligou, nem com o clique de quem usa"
          : suspensoPeloProduto
            ? `a saída de som, que o produto suspendeu no silêncio, não acordou${naoLigou === undefined ? " a tempo" : ""}`
            : "o som não pôde começar sem um gesto de quem usa";
        recusou(naoLigou === undefined ? frase : `${frase} — ${motivoDaFalha(naoLigou)}`);
        return;
      }
      this.anotarMidia(elem, "pronta");
      this.dono.falar({ nome: "midia", chave, estado: aviso });
    });
    estado.som = tocador;
    // O `tocar` com a recusa já amarrada: o clique e a declaração do MOD
    // (`aplicarTocando`) chamam este, e nunca `tocador.tocar` direto. O
    // `catch` é o pedido que rejeita em vez de avisar — a fonte que o WebAudio
    // não abre —, e ele não podia ficar só na anotação.
    entrada.tocador = tocador;
    // A declaração mais nova de `repetir`, que pode ter chegado antes do som.
    tocador.definirRepetir(entrada.repetir ?? plano.no.repetir === true);
    entrada.tocar = (comGesto) => tocador.tocar(comGesto).catch((falha) => {
      if (estado.cancelado || this.solta) return;
      recusou(motivoDaFalha(falha));
    });
    elem.dataset.estado = "pronta";
    this.anotarMidia(elem, "pronta");

    if (!plano.cartao) {
      const botao = elemento("button", "botao-fantasma regiao-de-mod-som", "Tocar");
      botao.type = "button";
      const nome = typeof plano.no.descricao === "string" && plano.no.descricao
        ? plano.no.descricao.slice(0, 120)
        : "som";
      pintar = () => {
        botao.textContent = tocador.tocando ? "Pausar" : "Tocar";
        botao.setAttribute("aria-label", `${tocador.tocando ? "Pausar" : "Tocar"}: ${nome}`);
      };
      pintar();
      const aoApertar = () => {
        if (tocador.tocando) {
          tocador.pausar();
          return;
        }
        entrada.tocar(true);
      };
      botao.addEventListener("click", aoApertar);
      estado.ouvintes.push(["click", aoApertar]);
      estado.elemento = botao;
      elem.append(botao);
    }
    this.aplicarTocando(elem);
  }

  /**
   * O som que não chegou a tocador, dito: figura «falhou», a anotação, o
   * `falhou` ao MOD com o motivo, e a linha no registro — as palavras do
   * `.catch` de `montarMidia`. Quem chama confere antes se o som ainda é de
   * alguém.
   */
  falharOSom(elem, plano, motivo) {
    const chave = plano.no.chave ?? "";
    const som = this.somDaMidia.get(elem);
    if (som) som.recusa = { figura: "falhou", motivo };
    elem.dataset.estado = "falhou";
    this.anotarMidia(elem, "recusada", motivo);
    this.dono.falar({ nome: "midia", chave, estado: "falhou", porque: motivo });
    this.dizerRecusaDeMidia(chave, `falhou ao carregar: ${motivo}`);
  }

  /**
   * O som recusado pelo teto do som decodificado, **por um caminho só**, com
   * as palavras do teto de bytes de `montarMidia`: figura «cheia», `recusada`
   * ao MOD com os números no `porque`, a anotação com a chave do teto — que a
   * aba DIAGNÓSTICO junta numa vaga só (`contarAMidia`, em `base.js`) — e
   * «recusada» no registro.
   *
   * Duas recusas chegam aqui, e são o mesmo não: a da janela, quando o som
   * decodificado não cabe no que o lugar ainda tem (`carregarSom`); e a do
   * Rust, antes de decodificar, quando o piso do cabeçalho já passa do teto
   * (`recusaDoSomGrandeDemais`). A do Rust chega em momentos diferentes
   * conforme a origem:
   * - **o som do pacote** chega recusado nos bytes (`bytesDoSom`, em
   *   `carregarSom`): na montagem, fora de uma contribuição, e no pedido de
   *   tocar, numa contribuição — uma vez, no destino que segura os sons dela;
   * - **o som do servidor do MOD** chega recusado na resposta
   *   (`montarMidia`), na montagem — numa contribuição, **uma vez por
   *   destino**, como o `falhou` de antes chegava: cada destino pede a mídia
   *   ao servidor, e o MOD ouve `recusada` de cada um, e o registro ganha uma
   *   linha por destino. E pode chegar também no pedido de tocar: o destino
   *   que toma a marca sem ter o `data:` pede o som de novo ao servidor
   *   (`carregarSom`), e, se o servidor trocou o arquivo nesse meio tempo, a
   *   recusa vem ali.
   *
   * A recusa fica guardada no som (`recusa`), e o destino que herda o som de
   * uma contribuição a herda também (`herdarOSom`).
   *
   * **E a do teto do MOD** (`LIMITES_DO_MOD.bytesDeSomDecodificado`), quando o
   * som cabe no lugar e não cabe no que o MOD já segura somando os lugares
   * dele: a mesma recusa, com a chave do teto do MOD em `chaveDoTeto`.
   *
   * Quem chama confere antes se o som ainda é de alguém.
   */
  recusarPeloTetoDoSom(elem, plano, estado, porque, chaveDoTeto = `bytes de som:${estado.bolso.tetoDoSom}`) {
    const chave = plano.no.chave ?? "";
    const teto = chaveDoTeto;
    const som = this.somDaMidia.get(elem);
    if (som) som.recusa = { figura: "cheia", motivo: porque, teto };
    elem.dataset.estado = "cheia";
    this.anotarMidia(elem, "recusada", porque, undefined, teto);
    this.dono.falar({ nome: "midia", chave, estado: "recusada", porque });
    this.dizerRecusaDeMidia(chave, `recusada: ${porque}`);
  }

  /**
   * Aplica o `tocando` que o MOD declarou, **se ele mudou** desde a última vez
   * — ou se o som terminou e o MOD continua o declarando.
   *
   * Um `<audio>` recebia `play()` a cada redesenho em que o MOD declarasse
   * `tocando: true`: um que a pessoa pausou voltava sozinho. Com o botão do
   * produto ao lado, isso seria o MOD desfazendo o que a pessoa acabou de
   * apertar. A declaração vale quando muda; o botão vale entre uma mudança e
   * outra.
   *
   * **A exceção é o som que terminou.** O mesmo `play()` recomeçava do começo
   * um som que tinha chegado ao fim, e a MESA publicada conta com isso: as
   * trilhas dela têm 30 s, ela não escuta «terminou», e redesenha declarando a
   * trilha `tocando` — com o `<audio>`, até a 0.15.0, a trilha voltava a cada
   * redesenho, e só valendo na mudança ela se calava em 30 s (m-4 da revisão
   * ampla do Plano 1D). Por isso um `tocando: true` sobre um som cujo último
   * aviso foi «terminou» toca de novo, do começo. Pausado — pela pessoa ou pelo
   * produto — ou recusado, ele não volta: o último aviso desses não é o fim.
   * A repetição explícita (`repetir`) é decisão da API 6.
   *
   * **Fora da tela, a declaração não liga o som.** Um som cujo nó não está no
   * documento — o de uma página fechada, o de um cartão fora da lista — não
   * toca pelo `tocando` do MOD: ele é recusado, e o motivo
   * (`SOM_FORA_DA_TELA`) vai ao MOD, ao registro e ao diagnóstico, pelo mesmo
   * caminho das outras recusas. É a decisão do I-1 da revisão ampla do Plano
   * 1D: a MESA continua montando a página dela fechada, e uma troca de trilha
   * do mestre começava a tocar numa página que ninguém via. Reaberta, quem
   * liga é o botão do produto, ou o MOD mudando o `tocando`.
   *
   * **Numa contribuição, uma vez, e não uma por destino**: só o destino que
   * segura os sons dela tem tocador (ver `montarSom`). E o som dela só ganha
   * tocador no pedido de tocar: sem tocador, a declaração vai a
   * `pedirParaTocar`, que carrega o som quando ela pede para tocar. O destino
   * que saiu da tela devolve os sons (`devolverOsSons`), e o `tocando` religado
   * toca no que os tomou — e não é recusado como fora da tela no que saiu.
   */
  aplicarTocando(elem) {
    const som = this.somDaMidia.get(elem);
    if (!som) return;
    if (!som.tocador) {
      this.pedirParaTocar(elem, som);
      return;
    }
    const deNovo = som.quer && som.terminou;
    if (som.declarado === som.quer && !deNovo) return;
    som.declarado = som.quer;
    som.terminou = false;
    if (!som.quer) {
      som.tocador.pausar();
      return;
    }
    if (!elem.isConnected) {
      som.recusar(SOM_FORA_DA_TELA);
      return;
    }
    som.tocar(false);
  }

  /**
   * **O pedido de tocar de um som de contribuição que ainda não tem tocador**
   * (P49-7c): é ele, e não a montagem, que pede os bytes e decodifica.
   *
   * Só no destino que segura os sons da contribuição, e só para um som que
   * assentou esperando (`adiado`). A declaração vale na mudança, como com
   * tocador: um `tocando: false` é guardado como aplicado, e o `true` seguinte
   * é o pedido. O som carrega uma vez; quando o tocador existe, `carregarSom`
   * chama `aplicarTocando` de novo, e a declaração daquele momento é a que vale
   * — o MOD pode ter desligado o `tocando` enquanto o som decodificava.
   *
   * O que lança fora dos caminhos de recusa de `carregarSom` é dito como o
   * `.catch` de `montarMidia` diz: o som falhou ao carregar.
   *
   * `carregando` fica de pé enquanto a carga do pedido estiver a caminho: o
   * destino que devolve os sons nesse meio tempo diz o pedido como recusado
   * (`devolverOsSons`), em vez de desfazê-lo em silêncio.
   */
  pedirParaTocar(elem, som) {
    if (!som.adiado || !this.tomouOsSons) return;
    if (som.declarado === som.quer) return;
    if (!som.quer) {
      som.declarado = false;
      return;
    }
    const montagem = som.adiado;
    const { estado } = montagem;
    som.adiado = null;
    som.carregando = true;
    // Até decodificar, o som que o MOD mandou tocar está «carregando», e não
    // «pronta»: quem lê a aba não pode ver de pé um som que ainda não existe.
    elem.dataset.estado = "carregando";
    this.anotarMidia(elem, "carregando", "", Boolean(montagem.plano.cartao));
    const vindo = this.carregarSom(elem, montagem);
    // A carga que `carregarSom` acabou de tomar, antes do primeiro `await`
    // dele: uma devolvida no meio do caminho já não é esta.
    const carga = estado.carga;
    vindo
      .catch((falha) => {
        if (estado.cancelado || this.solta || estado.carga !== carga) return;
        this.falharOSom(elem, montagem.plano, motivoDaFalha(falha));
      })
      .finally(() => {
        if (estado.carga === carga) som.carregando = false;
      });
  }

  /** O MOD declara «tocando»; o produto guarda, e aplica quando o som existir. */
  atualizarMidia(elem, plano) {
    const som = this.somDaMidia.get(elem);
    if (!som) return;
    som.repetir = plano.no.repetir === true;
    som.tocador?.definirRepetir(som.repetir);
    som.quer = plano.no.tocando === true;
    this.aplicarTocando(elem);
  }

  /**
   * Pausa o som de MOD que saiu da tela sem sair da declaração.
   *
   * Pelos «removing steps» do HTML, um `<audio>` pausava sozinho quando saía do
   * documento; uma fonte de WebAudio não, porque está ligada à saída de som e
   * não ao documento. O descarte já cala o som (`montarMidia`), mas o produto
   * também tira nós da tela **sem** descartá-los: a página fechada pelo VOLTAR
   * ou, quando é imersiva, pelo Escape, a contribuição que perde a disputa, o
   * destino de quem saiu da sala (e o cartão da API 3 sob «o SEELE desenha»,
   * até sair com ela). Nos cinco caminhos que a revisão ampla do Plano 1D mediu
   * (I-1), o som seguia até o fim, sem controle à vista e sem `pausada` ao MOD.
   *
   * Um som está fora da tela quando o nó dele saiu do documento, ou quando ele
   * mora num cartão — um destino de contribuição — e `cartoesPintam` diz que
   * aquela montagem não desenha agora.
   *
   * O som fora da tela é pausado: o MOD recebe `pausada`, e a anotação
   * acompanha. Um `tocar` que ainda esperava o áudio da janela é cancelado, e
   * o cancelamento é dito: sem fonte, não há «pausada», e o pedido vira a
   * recusa `SOM_FORA_DA_TELA`, ao MOD, ao registro e ao diagnóstico. E a
   * declaração dele é dada por aplicada, para um redesenho com
   * `tocando: true` não o religar — nem o religar por ter terminado
   * (`aplicarTocando`).
   *
   * **E o destino de contribuição que segura os sons dela e saiu do documento
   * os devolve** (`devolverOsSons`), depois de calá-los: a contribuição pode
   * continuar desenhada noutro destino, e é a segunda volta da varredura de
   * `base.js` que a oferece a ele (`tomarOsSonsDevolvidos`).
   *
   * Quem chama: `SuperficieDeMod#fechar`, e `calarOsSonsQueSairamDaTela`, em
   * `base.js`, no fim de cada desenho que pode tirar um nó de MOD da tela.
   *
   * @param {boolean} [cartoesPintam] Se as mídias de cartão deste renderer
   *   desenham agora — falso para o destino de uma contribuição que não
   *   desenha (`aContribuicaoPinta`, em `base.js`).
   */
  calarSonsForaDaTela(cartoesPintam = true) {
    if (this.solta) return;
    // O destino de contribuição que segura os sons e saiu do documento os
    // devolve, e diz quais **tocavam** antes de esta pausa os calar: é esse som
    // que recomeça no destino que tomar a marca (`devolverOsSons`).
    const devolve = this.tomouOsSons && !this.raiz?.isConnected;
    const tocavam = new Set();
    for (const [elem, som] of this.somDaMidia) {
      if (!som.tocador) continue;
      if (elem.isConnected && (cartoesPintam || !som.cartao)) continue;
      if (devolve && som.tocador.tocando) tocavam.add(elem);
      const esperava = som.tocador.esperando;
      som.declarado = som.quer;
      som.terminou = false;
      som.tocador.pausar();
      // O pedido que ainda esperava o áudio da janela foi cancelado pelo
      // `pausar`, sem fonte para dizer «pausada»: é dito como recusa, e não
      // desfeito em silêncio.
      if (esperava) som.recusar(SOM_FORA_DA_TELA);
    }
    if (devolve) this.devolverOsSons(tocavam);
  }

  /**
   * **O destino que segurava os sons de uma contribuição e saiu da tela os
   * devolve** (P49-8, o S-m7 da revisão do Lote Som).
   *
   * Uma contribuição sem alvo desenha em vários destinos, e os sons dela moram
   * no que os tomou (`montarSom`). Quando a pessoa daquele destino sai da sala,
   * o nó dele sai do documento — e a contribuição continua desenhada nos
   * outros. O som ficava preso ali: um `tocando` religado era recusado com
   * «o lugar deste som saiu da tela», ao lado da contribuição na tela.
   *
   * Calado o som por `calarSonsForaDaTela`, este destino:
   * - solta os tocadores — e cancela a carga que estiver a caminho
   *   (`estado.carga`): os bytes e a decodificação que chegarem depois não
   *   viram tocador aqui. O pedido de tocar que a esperava é dito como a
   *   recusa de quem saiu da tela, como o que esperava o áudio da janela;
   * - devolve ao bolso o que o som decodificado ocupava;
   * - esquece as anotações desses sons: o diagnóstico os conta onde estão;
   * - guarda o adiamento de cada um, como um destino que nunca os tomou, e
   *   devolve a marca, com o lugar dos sons que **tocavam** antes de a pausa os
   *   calar (`tocavam`, que `calarSonsForaDaTela` guarda): esses recomeçam no
   *   destino que a tomar (`herdarOSom`), e os outros continuam calados.
   *
   * Quando a pessoa volta, o nó reaparece com a figura «pronta». Se outro
   * destino tomou a marca, ele fica sem tocador, e só a toma de novo se ela for
   * devolvida outra vez com ele na tela. Se ninguém a tomou, ele a retoma na
   * varredura (`tomarOsSonsDevolvidos`) pela mesma regra de um destino novo: o
   * som que tocava quando ele saiu recomeça, do começo — com o conteúdo de uma
   * contribuição fixo, é o único jeito de o som voltar —, e os outros ficam
   * calados.
   */
  devolverOsSons(tocavam = new Set()) {
    if (!this.sonsDaContribuicao || !this.tomouOsSons) return;
    const lugares = this.lugaresDasMidias();
    // O que este destino herdou e ainda não chegou a ele passa adiante.
    const herdados = {
      lugares: new Set(this.herdados?.lugares ?? []),
      tocavam: new Set(this.herdados?.tocavam ?? []),
      recusados: new Map(this.herdados?.recusados ?? []),
    };
    for (const [elem, som] of this.somDaMidia) {
      const montagem = som.montagem;
      if (!montagem) continue;
      const { estado } = montagem;
      herdados.lugares.add(lugares.get(elem));
      // **O som recusado continua recusado**, aqui e no destino que tomar a
      // marca: a figura fica, e a recusa passa adiante com o motivo. Sem
      // tocador nem carga, não há o que soltar.
      if (som.recusa) {
        herdados.recusados.set(lugares.get(elem), som.recusa);
        // O recusado não carrega mais, aqui nem em quem herdar: o `data:` que
        // ainda estivesse aqui — de uma carga que falhou antes de ler os
        // bytes — não tem quem o leia.
        delete montagem.origem.uri;
        this.esquecerMidia(elem);
        continue;
      }
      if (tocavam.has(elem)) herdados.tocavam.add(lugares.get(elem));
      // O `data:` do servidor que este destino ainda guardava, de um som que
      // esperava o pedido de tocar, sai com a marca: quem a tomar — este
      // destino de volta, ou outro — pede o som de novo ao servidor.
      delete montagem.origem.uri;
      if (som.carregando && som.quer) som.recusar(SOM_FORA_DA_TELA);
      estado.carga += 1;
      som.carregando = false;
      estado.som?.soltar();
      estado.som = null;
      this[estado.bolso.contaDoSom] -= estado.bytesDoSom;
      this.somDoMod.bytes -= estado.bytesDoSom;
      estado.bytesDoSom = 0;
      estado.recusaDita = null;
      som.tocador = null;
      som.tocar = null;
      som.terminou = false;
      som.adiado = montagem;
      elem.dataset.estado = "pronta";
      this.esquecerMidia(elem);
    }
    this.herdados = null;
    this.sonsDaContribuicao.herdados = herdados;
    this.sonsDaContribuicao.tomados = false;
    // A bandeira que abre a segunda volta da varredura (`base.js`): só uma
    // marca devolvida tem quem a tome ali.
    this.sonsDaContribuicao.devolvidos = true;
    this.tomouOsSons = false;
  }

  /**
   * Toma os sons de uma contribuição que o destino que os segurava devolveu
   * (`devolverOsSons`) — **na mesma varredura**, ou quando uma mídia chega.
   *
   * Redesenhar não basta: a montagem de cada destino é guardada e
   * reaproveitada (`montarContribuicao`, em `base.js`), e a figura que assentou
   * sem tocador volta como estava. **Quem chama são dois:**
   * - a segunda volta de `calarOsSonsQueSairamDaTela`, em `base.js`, só nos
   *   destinos em que a contribuição desenha (`aContribuicaoPinta`);
   * - `montarSom`, quando a mídia de um som chega a este destino com a marca
   *   devolvida — sem perguntar `aContribuicaoPinta`, que é de `base.js`.
   *
   * Este confere que o nó dele está no documento e que tem um som que chegou a
   * ele — esperando a marca, ou recusado, que a toma para dizer a recusa onde
   * ela está na tela. A chamada de `montarSom` é segura porque, no desenho de
   * hoje, o destino que não desenha a contribuição — a substituição que perde a
   * disputa, a pessoa que saiu — sai do documento; um destino que ficasse no
   * documento sem desenhar tomaria a marca por ali.
   *
   * **O som que tocava recomeça aqui, e os outros não.** Quem decide, por som,
   * é `herdarOSom`: o que tocava quando o lugar dele saiu da tela recomeça, do
   * começo — o ponto em que o outro parou foi embora com o tocador dele —, sem
   * um `tocando` novo do MOD; o que não tocava (terminado, parado pelo MOD, ou
   * recusado) fica calado, e o `tocando` religado é o pedido de tocar — que
   * agora toca aqui, sem recusa.
   *
   * @returns {boolean} Se tomou a marca.
   */
  tomarOsSonsDevolvidos() {
    if (this.solta || !this.sonsDaContribuicao || this.sonsDaContribuicao.tomados) return false;
    if (!this.raiz?.isConnected) return false;
    const chegados = [...this.somDaMidia].filter(([, som]) => som.montagem);
    if (chegados.length === 0) return false;
    const lugares = this.lugaresDasMidias();
    this.tomarAMarca();
    for (const [elem, som] of chegados) this.herdarOSom(elem, som, lugares);
    return true;
  }

  /**
   * Toma a marca dos sons desta contribuição — e, quando ela foi devolvida,
   * herda o que o destino que saiu disse deles (`devolverOsSons`): quais
   * tocavam. A herança fica com este destino até cada som dela chegar aqui.
   */
  tomarAMarca() {
    const sons = this.sonsDaContribuicao;
    sons.tomados = true;
    sons.devolvidos = false;
    this.tomouOsSons = true;
    this.herdados = sons.herdados ?? null;
    sons.herdados = null;
  }

  /**
   * Assenta um som que este destino tomou de um que saiu da tela, pela regra
   * da troca de destino.
   *
   * **O som que tocava quando o lugar dele saiu recomeça aqui, do começo** —
   * «uma troca de tocador no meio de um som o faz recomeçar», nos riscos do
   * K5: a declaração dele fica por aplicar, e o `tocando: true` que valia é o
   * pedido de tocar. **Os outros continuam calados**: a declaração deles vale
   * como aplicada, como em `calarSonsForaDaTela`, e um som que já tinha
   * terminado, ou que o MOD tinha parado, não volta pela troca. **E o
   * recusado continua recusado**: «falhou» ou «cheia», com o motivo na
   * anotação, sem carregar e sem dizer a recusa outra vez.
   *
   * Qual som é qual nos dois destinos é o lugar dele na declaração
   * (`lugaresDasMidias`): a chave do plano não diz, e os destinos desenham a
   * mesma declaração.
   *
   * **Vale também para o som que chega depois** de este destino tomar a marca
   * — a mídia dele ainda vinha quando a marca mudou (`montarSom`): a herança
   * fica com o destino até o último som dela chegar. Um som num lugar que o
   * destino que saiu não segurava é montado como qualquer outro. E o som que
   * chega a um destino com a marca devolvida o faz tomá-la pelo caminho de
   * toda devolução, `tomarOsSonsDevolvidos`: só com o nó na tela, e com todos
   * os sons dele.
   *
   * **E vale para o mesmo destino que volta à tela** e retoma a marca que ele
   * mesmo devolveu: o que é «o destino que saiu» e o que é «o que toma» são o
   * mesmo renderer, e a regra não os distingue.
   */
  herdarOSom(elem, som, lugares) {
    const herdados = this.herdados;
    const lugar = lugares.get(elem);
    if (herdados?.lugares.delete(lugar)) {
      const recusa = herdados.recusados.get(lugar);
      herdados.recusados.delete(lugar);
      som.declarado = herdados.tocavam.delete(lugar) ? undefined : som.quer;
      // A herança acaba quando o último som dela chega: um som num lugar que o
      // destino que saiu não segurava é montado como qualquer outro.
      if (herdados.lugares.size === 0) this.herdados = null;
      if (recusa) {
        // A recusa já foi dita ao MOD e ao registro por quem a viu: aqui ela
        // só volta à figura e à anotação, e o som não carrega — nem o `data:`
        // que a mídia dele trouxe ao chegar a um destino com a marca fica.
        som.adiado = null;
        som.recusa = recusa;
        if (som.montagem) delete som.montagem.origem.uri;
        elem.dataset.estado = recusa.figura;
        this.anotarMidia(elem, "recusada", recusa.motivo, Boolean(som.montagem?.plano.cartao), recusa.teto);
        return;
      }
    }
    this.esperarOPedidoDeTocar(elem);
  }

  /**
   * O lugar de cada mídia deste renderer na declaração: a ordem dela entre as
   * mídias, no documento.
   *
   * É o que diz qual som é qual entre os destinos de uma contribuição. A chave
   * do plano não diz — a posição recomeça dentro de cada contêiner, e dois sons
   * de contêineres diferentes saem com a mesma —, e a ordem diz: todo destino
   * monta a mesma declaração, com o mesmo perfil e os mesmos tetos.
   *
   * @returns {Map<Element, number>}
   */
  lugaresDasMidias() {
    const lugares = new Map();
    const andar = (no) => {
      for (const filho of Array.from(no?.children ?? [])) {
        if (this.somDaMidia.has(filho)) lugares.set(filho, lugares.size);
        andar(filho);
      }
    };
    andar(this.raiz);
    return lugares;
  }

  // ------------------------------------------------ o estado das mídias

  /**
   * Anota em que pé uma mídia desta região está: `carregando`, `pronta` ou
   * `recusada`, com o motivo quando recusada.
   *
   * **Para quem escreve o MOD**, e não para quem conversa: a figura já diz o
   * estado na tela, o MOD já recebe o evento, e a recusa já vai ao registro
   * (`dizerRecusaDeMidia`). O que faltava era alguém de fora poder perguntar
   * — «quem pinta cada lugar», na gestão de MODs, soma estas anotações por
   * ponto de contribuição e por MOD, e `dono.midiaMudou` é o aviso de que a
   * soma mudou.
   *
   * **Quem lê as anotações.** As duas somas da aba, em `base.js`:
   * - `midiasDoPonto`, por ponto de contribuição: as dos renderers de
   *   contribuição (`montarContribuicao`), no destino em que a contribuição
   *   desenha (`aContribuicaoPinta`);
   * - `midiasDasPaginas`, por MOD: as das superfícies dele (páginas, painéis
   *   e diálogos), sem filtro — é onde o som costuma morar.
   *
   * @param {Element} elem O nó da mídia.
   * @param {"carregando"|"pronta"|"recusada"} situacao
   * @param {string} [motivo] Por que foi recusada, em texto — ou, num som de
   *   contribuição que espera o pedido de tocar, o tamanho do arquivo que já
   *   chegou (`esperarOPedidoDeTocar`). Cortado em 200
   *   pontos de código, e não por índice, como a chave em `dizerRecusaDeMidia`:
   *   um corte que parta um par substituto deixa meio caractere no motivo.
   * @param {boolean} [cartao] Se ela mora num cartão. Dito na primeira
   *   anotação e mantido nas seguintes.
   * @param {string} [teto] Numa recusa por teto, qual: o tipo e o número, como
   *   `"bytes de mídia:10485760"`. A aba junta numa vaga só as recusas pelo
   *   mesmo teto (`contarAMidia`, em `base.js`): o motivo traz os números de
   *   cada uma, e sem a chave cada uma seria um texto e ocuparia uma vaga.
   */
  anotarMidia(elem, situacao, motivo = "", cartao, teto = "") {
    if (this.solta) return;
    const antes = this.estadosDeMidia.get(elem);
    this.estadosDeMidia.set(elem, {
      situacao,
      motivo: [...String(motivo ?? "")].slice(0, 200).join(""),
      cartao: cartao ?? antes?.cartao ?? false,
      ...(teto ? { teto } : {}),
    });
    this.dono.midiaMudou?.();
  }

  /** Esquece a anotação de uma mídia que saiu da tela. */
  esquecerMidia(elem) {
    if (this.estadosDeMidia.delete(elem)) this.dono.midiaMudou?.();
  }

  /** O estado de cada mídia de pé, em cópia: quem lê não escreve aqui. */
  midiasAnotadas() {
    return [...this.estadosDeMidia.values()].map((anotada) => ({ ...anotada }));
  }

  // ------------------------------------------------------- os recursos

  /**
   * Amarra um descarte a um elemento, e o registra na instância.
   *
   * **Os dois, e não um.** No elemento para sair quando o nó sai da árvore; na
   * instância para sair quando a sessão acaba, que é quando não há mais árvore
   * para percorrer.
   */
  guardar(elem, porque, descartar) {
    let soltou = false;
    const umaVez = () => {
      if (soltou) return;
      soltou = true;
      descartar();
    };
    this.recursos.set(elem, { porque, descartar: umaVez });
    this.dono.instancia?.registrar(`${this.id}: ${porque}`, umaVez);
  }

  /** Solta o que esta subárvore segurava, de baixo para cima. */
  soltarSubarvore(no) {
    if (!no || no.nodeType !== Node.ELEMENT_NODE) return;
    for (const filho of Array.from(no.children)) this.soltarSubarvore(filho);
    const recurso = this.recursos.get(no);
    if (!recurso) return;
    this.recursos.delete(no);
    try {
      recurso.descartar();
    } catch (falha) {
      console.warn(`MOD ${this.id}: ${recurso.porque} não saiu`, falha);
    }
  }

  /**
   * Tira a região inteira, e solta tudo.
   *
   * Idempotente de propósito: a saída solta as regiões e o encerramento da
   * instância solta os recursos dela, e os dois caminhos chegam aqui.
   */
  soltar() {
    if (this.solta) return;
    this.solta = true;
    for (const filho of Array.from(this.raiz.children)) this.soltarSubarvore(filho);
    if (this.rodape) {
      for (const filho of Array.from(this.rodape.children)) {
        this.soltarSubarvore(filho);
        filho.remove();
      }
      this.rodape.hidden = true;
    }
    // O que não estava mais na árvore — porque o nó saiu antes — já foi solto
    // pelo mesmo caminho; o que restar aqui é o que a árvore não alcançava.
    for (const [, recurso] of this.recursos) {
      try {
        recurso.descartar();
      } catch (falha) {
        console.warn(`MOD ${this.id}: ${recurso.porque} não saiu`, falha);
      }
    }
    this.recursos.clear();
    // **E a folha adotada.** Ela não está sob a raiz desde que deixou de ser
    // um `<style>` — tirar o nó já não a tira do documento.
    this.soltarAFolha();
    this.estadosDeMidia.clear();
    this.somDaMidia.clear();
    if (this.citados.size > 0) globalThis.removeEventListener?.("seele-mods-citacao", this.aoTrocarACitacao);
    this.citados.clear();
    this.raiz.remove();
  }
}

// ------------------------------------------------------------ o som de um MOD
//
// **Depois de `RegiaoDeMod`, e não antes.** `TocadorDeSomDeMod` tem um
// `soltar()`, e `o_cartao_de_um_mod_e_declarado_e_quem_desenha_e_o_produto`,
// em `tests/frontend.rs`, acha o `soltar()` da região pelo primeiro que
// aparece neste arquivo. Nada daqui roda na carga além de criar o conjunto
// vazio dos tocadores: a região chama estas peças quando um som chega, e aí o
// arquivo inteiro já foi lido.

/**
 * Quanto a declaração de um MOD espera o áudio da janela ligar.
 *
 * Sem um gesto de quem usa, o navegador cria o WebAudio parado, e `resume()`
 * não resolve nem recusa: fica esperando um clique que talvez nunca venha. Um
 * segundo e meio transforma a espera em resposta — `recusada`, a palavra que o
 * `<audio>` já usava —, e o MOD pode dizer à pessoa que aperte alguma coisa.
 *
 * Só para o áudio que o navegador parou. O que o próprio produto suspendeu
 * pelo silêncio (`suspenderOSomCalado`) não espera gesto nenhum, e sim a saída
 * acordar: espera `ESPERA_COM_GESTO_MS`.
 */
const ESPERA_SEM_GESTO_MS = 1500;

/**
 * Quanto um clique no botão do produto espera o áudio ligar — e quanto
 * qualquer pedido espera o áudio que o próprio produto suspendeu.
 *
 * Com gesto o navegador deixa, e a espera é só a do sistema abrir a saída — um
 * fone Bluetooth acordando leva mais que o prazo de cima, e recusar um clique
 * de verdade seria o botão mentindo. Depois de uma suspensão do produto a
 * espera é a mesma, e pela mesma razão: o áudio já tocou nesta janela, e quem
 * falta acordar é a saída.
 */
const ESPERA_COM_GESTO_MS = 5000;

/**
 * Por que a declaração de um MOD não liga um som cujo lugar saiu da tela.
 *
 * O motivo vai ao MOD, em `porque`, ao registro e ao diagnóstico — ver
 * `aplicarTocando` e `calarSonsForaDaTela`. Ele nomeia o caso comum, a página
 * fechada, porque é o que quem escreve o MOD precisa reconhecer.
 *
 * Diz só o que o código faz: um som cujo lugar saiu da tela não é ligado. Não
 * promete que o produto não toca o que ninguém vê — uma página oculta continua
 * no documento, e o som dela toca, como o de um `<audio>` escondido tocava.
 */
const SOM_FORA_DA_TELA = "o lugar deste som saiu da tela — uma página fechada, ou um cartão que o SEELE "
  + "não desenha agora —, e o produto não liga um som cujo lugar saiu da tela";

/**
 * O contexto de áudio que **toca** os sons de MOD: um por janela, criado no
 * primeiro tocar.
 *
 * # Por que WebAudio, e não `<audio>`
 *
 * A política desta janela é `default-src 'self'` e não declara `media-src`,
 * então um `<audio>` só toca o que vem do pacote. O som de um MOD chegava como
 * `data:` — o `uri` de `midia_do_mod` —, e a política o recusava: medido no
 * Chromium com a política exata, o motor do WebView2; a medida no WKWebView é
 * a Task 1 (antes) e a Task 9 (depois) do Plano 1D. Afrouxar `media-src` para
 * `data:` abriria a política para todo `data:` de som que um terceiro mande, e
 * a especificação de 23/09 diz que ela não afrouxa
 * (`o_som_de_mod_nao_abre_a_csp_para_midia_de_data_nem_de_blob`, em
 * `tests/frontend.rs`).
 *
 * `decodeAudioData` recebe **bytes**, e bytes não passam por `media-src`: a
 * política governa de onde um elemento de mídia busca, e aqui nada é buscado.
 *
 * # Por que um contexto só
 *
 * Cada contexto segura uma linha de áudio do sistema, e os navegadores
 * limitam quantos uma página abre. Um por som faria o quinto MOD com trilha
 * ficar mudo sem aviso. Um por janela, com um ganho por som, é o desenho que a
 * própria API sugere.
 *
 * # Por que no primeiro tocar, e só enquanto há som
 *
 * Um contexto de tempo real de pé segura a saída de som do sistema aberta,
 * mesmo calado. Fora de uma sala de voz a saída do SEELE está fechada, e era
 * este contexto que a abria: no WKWebView, a asserção do `coreaudiod` que
 * impede o repouso por ociosidade ficou de pé enquanto ele existiu — medida até
 * 302 s — e só `suspend()` a soltou (I-2 da revisão ampla do Plano 1D). Um
 * `<audio>` parado não segurava nada, e uma trilha declarada e parada é o caso
 * comum. Por isso:
 *
 * - a decodificação mora num contexto fora do tempo (`decodificarSomDeMod`), e
 *   montar um som não abre a saída;
 * - este contexto nasce no primeiro tocar (`TocadorDeSomDeMod#tocar`);
 * - calado por `SILENCIO_ANTES_DE_SUSPENDER_MS`, ele é suspenso, e o tocar
 *   seguinte o acorda pelo mesmo `resume()` da política de áudio;
 * - ele fecha quando o último tocador sai, e na saída da sessão
 *   (`encerrarOSomDosMods`). Fechado, ele é esquecido (`fecharOSomDosMods`), e
 *   o próximo tocar cria outro.
 *
 * `webkitAudioContext` porque o pacote aceita o macOS 11.0, e o WebKit das
 * primeiras versões dele só conhecia o nome com prefixo — o sem prefixo chegou
 * com o Safari 14.1.
 */
let contextoDosSonsDeMod = null;
function contextoDeSomDeMod() {
  if (contextoDosSonsDeMod) return contextoDosSonsDeMod;
  const Construtor = globalThis.AudioContext ?? globalThis.webkitAudioContext;
  if (typeof Construtor !== "function") return null;
  contextoDosSonsDeMod = new Construtor();
  return contextoDosSonsDeMod;
}

/**
 * Quanto o áudio da janela fica de pé, calado, antes de ser suspenso.
 *
 * Dez segundos. Curto diante de qualquer prazo de repouso do sistema, que se
 * conta em minutos: o Mac volta a dormir na hora dele. E longo o bastante para
 * os sons curtos de uma mesma jogada, um atrás do outro, acharem a saída ainda
 * aberta.
 *
 * **O custo de suspender é o som seguinte esperar a saída acordar.** Ele só
 * começa quando o áudio volta a ligar — num fone Bluetooth, mais de um segundo
 * e meio depois —, e começa atrasado, e não cortado: a fonte só nasce com o
 * áudio ligado (`TocadorDeSomDeMod#tocar`). A espera é a de um clique
 * (`ESPERA_COM_GESTO_MS`), com clique ou sem, porque a suspensão foi do
 * produto e não falta gesto nenhum. Se a saída não acordar nesse prazo, o som
 * é recusado dizendo que ela não acordou a tempo — ou, quando o pedido veio
 * de um clique, com a frase do clique: o áudio da janela não ligou, nem com
 * ele. Se o navegador recusar o `resume()` antes do prazo, a recusa vem quando
 * ele responde, sem «a tempo», e leva o que ele respondeu.
 *
 * O Chromium, o motor do WebView2, solta a saída sozinho depois de uns 30 s
 * de silêncio; o WKWebView não a soltou em 302 s (os dois medidos na revisão
 * ampla do Plano 1D). É pelo segundo que este prazo existe.
 */
const SILENCIO_ANTES_DE_SUSPENDER_MS = 10000;

/** Os tocadores de pé, de todas as regiões: quando o último sai, o áudio da janela fecha. */
const tocadoresDeSomDeMod = new Set();
/** O prazo de silêncio correndo, quando corre. */
let silencioDosSonsDeMod = null;
/** A suspensão em curso: quem pede para tocar espera ela terminar antes de acordar o áudio. */
let suspensaoDosSonsDeMod = null;
/**
 * O áudio da janela que o próprio produto suspendeu pelo silêncio, até ele
 * voltar a ligar. Quem pede para tocar sobre ele espera a saída acordar, e não
 * um gesto — ver `ESPERA_COM_GESTO_MS`.
 */
let contextoSuspensoPeloProduto = null;

/** Algum som de MOD está tocando agora? */
function algumSomDeModTocando() {
  for (const tocador of tocadoresDeSomDeMod) {
    if (tocador.tocando) return true;
  }
  return false;
}

/** Para o prazo de silêncio. */
function adiarASuspensaoDoSom() {
  clearTimeout(silencioDosSonsDeMod);
  silencioDosSonsDeMod = null;
}

/**
 * Começa — ou recomeça — o prazo de silêncio.
 *
 * Chamado sempre que um som para ou não começa: pausa, fim, recusa, uma
 * fonte que não abriu, um pedido superado, a saída de um tocador. Quem confere
 * se ainda há som é o fim do prazo (`suspenderOSomCalado`), e não quem chama:
 * dois sons parando juntos dão um prazo só, e um que voltou a tocar no meio do
 * prazo mantém o áudio de pé.
 */
function agendarASuspensaoDoSom() {
  adiarASuspensaoDoSom();
  if (!contextoDosSonsDeMod) return;
  silencioDosSonsDeMod = setTimeout(() => {
    silencioDosSonsDeMod = null;
    suspenderOSomCalado();
  }, SILENCIO_ANTES_DE_SUSPENDER_MS);
}

/**
 * Suspende o áudio da janela — se ele está ligado e calado.
 *
 * Conferido aqui, no fim do prazo, e não em quem o começou: um som pode ter
 * voltado a tocar no meio dele. Um `tocar` que espera o áudio ligar espera com
 * o contexto parado, e um contexto parado não é suspenso.
 */
function suspenderOSomCalado() {
  const contexto = contextoDosSonsDeMod;
  if (!contexto || contexto.state !== "running") return;
  if (algumSomDeModTocando()) return;
  contextoSuspensoPeloProduto = contexto;
  const suspensao = Promise.resolve(contexto.suspend?.()).catch(() => {});
  suspensaoDosSonsDeMod = suspensao;
  suspensao.then(() => {
    if (suspensaoDosSonsDeMod === suspensao) suspensaoDosSonsDeMod = null;
  });
}

/** Fecha o áudio da janela e o esquece: o próximo tocar cria outro. */
function fecharOSomDosMods() {
  adiarASuspensaoDoSom();
  const contexto = contextoDosSonsDeMod;
  contextoDosSonsDeMod = null;
  contextoSuspensoPeloProduto = null;
  if (contexto) Promise.resolve(contexto.close?.()).catch(() => {});
}

/**
 * Cala o som dos MODs e fecha o áudio da janela, na saída da sessão.
 *
 * Chamado por `encerrarOAmbienteDosMods`, em `base.js`. Cada instância solta os
 * tocadores dela quando o executor confirma que parou, e essa confirmação tem
 * prazo: até lá, o som da sessão que acabou seguia tocando e a saída do sistema,
 * aberta. Aqui o som para e a saída fecha na hora. Os tocadores continuam da
 * instância, que os solta quando acabar; o próximo tocar, já de outra sessão,
 * cria um contexto novo.
 */
function encerrarOSomDosMods() {
  for (const tocador of tocadoresDeSomDeMod) tocador.pausar();
  fecharOSomDosMods();
}

/**
 * A taxa em que o som de MOD é decodificado — e por isso a que o teto do som
 * decodificado conta (`LIMITES_DA_REGIAO.bytesDeSomDecodificado`).
 *
 * Fixa, e não a da saída da máquina: quem decodifica é um contexto fora do
 * tempo, que não tem saída. 48 kHz é a taxa de saída mais comum, e fica dentro
 * da faixa que o WebKit antigo aceita para um contexto (44,1 a 96 kHz). Um som
 * numa taxa diferente da saída é convertido ao tocar, pela própria fonte.
 */
const TAXA_DA_DECODIFICACAO = 48000;

/**
 * O contexto fora do tempo que decodifica os sons de MOD: um por janela,
 * criado na primeira decodificação.
 *
 * Um `OfflineAudioContext` não abre a saída do sistema: ele renderiza em
 * memória, e aqui nem isso faz — só decodifica. Um canal e um quadro, porque o
 * que ele renderizaria não importa.
 *
 * **A assinatura posicional**, `(canais, quadros, taxa)`. O nome sem prefixo
 * chegou com o Safari 14.1, como o do contexto de tempo real; o macOS 11.0 tem
 * só o `webkitOfflineAudioContext`, que conhece só esta assinatura — a de um
 * objeto de opções é do nome novo —, e ela vale nos dois.
 */
let contextoDeDecodificar = null;
function contextoForaDoTempo() {
  if (contextoDeDecodificar) return contextoDeDecodificar;
  const Construtor = globalThis.OfflineAudioContext ?? globalThis.webkitOfflineAudioContext;
  if (typeof Construtor !== "function") return null;
  contextoDeDecodificar = new Construtor(1, 1, TAXA_DA_DECODIFICACAO);
  return contextoDeDecodificar;
}

/** Esta janela toca som de MOD? Ela precisa dos dois contextos: o que decodifica e o que toca. */
function janelaTocaSomDeMod() {
  return typeof (globalThis.AudioContext ?? globalThis.webkitAudioContext) === "function"
    && typeof (globalThis.OfflineAudioContext ?? globalThis.webkitOfflineAudioContext) === "function";
}

/**
 * Decodifica bytes de som, pelos dois jeitos que um WebKit responde — num
 * contexto fora do tempo (`contextoForaDoTempo`), que não abre a saída.
 *
 * O `decodeAudioData` antigo só chama de volta; o novo também devolve
 * promessa. Chamar com os dois retornos e silenciar a promessa cobre os dois
 * sem deixar uma rejeição solta, que a página contaria como erro dela.
 *
 * **Uma cópia dos bytes**, porque `decodeAudioData` desliga o `ArrayBuffer`
 * que recebe: quem o guardasse para tentar de novo guardaria um buffer vazio.
 */
function decodificarSomDeMod(bytes) {
  return new Promise((resolve, reject) => {
    const contexto = contextoForaDoTempo();
    if (!contexto) {
      reject(new Error("esta janela não oferece WebAudio"));
      return;
    }
    const talvez = contexto.decodeAudioData(bytes.slice(0), resolve, reject);
    if (talvez && typeof talvez.catch === "function") talvez.catch(() => {});
  });
}

/**
 * Os bytes que `som_do_mod` devolveu, como um `ArrayBuffer` próprio.
 *
 * O comando responde com `tauri::ipc::Response`, bytes crus: pelo protocolo
 * `ipc:` eles chegam como `ArrayBuffer`; quando o Tauri cai no `postMessage`
 * (no macOS o corpo cru vai por `format_result`), chegam como lista de
 * números. São o mesmo som, e a janela aceita os dois — e também uma vista
 * tipada, que não custa nada aceitar.
 */
function bufferDoSom(resposta) {
  if (resposta instanceof ArrayBuffer) return resposta.slice(0);
  if (ArrayBuffer.isView(resposta)) {
    return resposta.buffer.slice(resposta.byteOffset, resposta.byteOffset + resposta.byteLength);
  }
  if (Array.isArray(resposta)) return Uint8Array.from(resposta).buffer;
  throw new Error("o som não chegou em bytes");
}

/**
 * Os bytes de um `data:…;base64,`, para o som que veio do servidor do MOD.
 *
 * O texto é lido aqui, como texto, e nunca entregue a um elemento de mídia:
 * `midia_em_bytes` já provou pelos bytes que é som, e o que a política recusa
 * é carregar um `data:`, e não ler uma string.
 */
function bufferDaUri(uri) {
  const texto = String(uri);
  const virgula = texto.indexOf(",");
  if (virgula < 0) throw new Error("o som do servidor não veio em base64");
  const binario = atob(texto.slice(virgula + 1));
  const bytes = new Uint8Array(binario.length);
  for (let i = 0; i < binario.length; i += 1) bytes[i] = binario.charCodeAt(i);
  return bytes.buffer;
}

/**
 * Um som de MOD tocando por WebAudio.
 *
 * As quatro coisas que o `<audio>` dava — tocar, pausar, saber que terminou e
 * soltar —, feitas com as peças que o WebAudio tem. Uma fonte de buffer toca
 * uma vez e não volta: pausar é pará-la e lembrar onde, e continuar é uma
 * fonte nova a partir dali. A quinta — parar quando o nó sai do documento —
 * é da região, que sabe onde o nó está: ver `RegiaoDeMod#calarSonsForaDaTela`.
 *
 * **O tocador não abre a saída ao nascer.** Ele recebe o som já decodificado,
 * e o áudio da janela só é pedido no primeiro `tocar` — ver
 * `contextoDeSomDeMod`. Cada parada começa o prazo de silêncio que o suspende,
 * e o último tocador a sair o fecha.
 *
 * `avisar` recebe `"tocando"`, `"pausada"`, `"terminou"` ou `"recusada"` — as
 * palavras que o MOD já recebia do `<audio>`, para nenhum MOD publicado
 * precisar mudar. Na recusa vem junto se o pedido foi um clique de quem usa —
 * quem avisa o registro não pode dizer «sem um gesto» quando houve um —, o
 * que o navegador respondeu, quando `resume()` recusou em vez de esperar, e se
 * quem tinha parado o áudio era o próprio produto, pelo silêncio — aí também
 * não faltou gesto.
 */
class TocadorDeSomDeMod {
  /**
   * @param {AudioBuffer} som O que `decodificarSomDeMod` devolveu.
   * @param {(aviso: string, comGesto?: boolean, naoLigou?: *, suspensoPeloProduto?: boolean) => void} avisar
   *   Quem ouve o som. Na `recusada`, `naoLigou` é o que o navegador
   *   respondeu ao recusar o `resume()` antes do prazo, e `undefined` quando o
   *   prazo venceu sem resposta. É o que separa as duas recusas da saída que o
   *   produto suspendeu: com `undefined`, ela «não acordou a tempo»; com uma
   *   resposta, ela não acordou, sem «a tempo», e a resposta vai junto — ver
   *   `SILENCIO_ANTES_DE_SUSPENDER_MS`.
   */
  constructor(som, avisar) {
    this.som = som;
    this.avisar = avisar;
    /** O áudio da janela em que este som tocou por último, e o ganho dele ali. */
    this.contexto = null;
    this.ganho = null;
    this.fonte = null;
    this.comecou = 0;
    this.deslocamento = 0;
    /** Conta os pedidos: um `tocar` que ainda espera a política e foi superado não toca. */
    this.pedido = 0;
    /** O pedido que espera o áudio da janela ligar, enquanto espera; 0 quando nenhum. */
    this.pedidoEsperando = 0;
    this.solto = false;
    /** Em laço (`repetir: true`, a API 6): a fonte não termina. */
    this.repetir = false;
    tocadoresDeSomDeMod.add(this);
  }

  /** Está tocando agora? */
  get tocando() {
    return this.fonte !== null;
  }

  /**
   * **`repetir: true`** (rascunho da API 6, §5; tarefa 10 da F3): a fonte de
   * buffer toca em laço (`loop`), e o fim natural não acontece. Vale também
   * para a fonte de pé, quando o MOD muda a declaração com o som tocando.
   */
  definirRepetir(sim) {
    this.repetir = sim === true;
    if (this.fonte) this.fonte.loop = this.repetir;
  }

  /**
   * Um pedido de tocar ainda espera o áudio da janela ligar, e não foi
   * superado? É o que `RegiaoDeMod#calarSonsForaDaTela` pergunta antes de
   * cancelá-lo: um cancelamento sem fonte não tem «pausada» para dizer.
   */
  get esperando() {
    return this.pedidoEsperando !== 0 && this.pedidoEsperando === this.pedido;
  }

  /**
   * Toca de onde parou.
   *
   * **O navegador pode dizer não.** Com o áudio da janela parado, criar a
   * fonte faria o MOD receber `tocando` sobre um silêncio; o prazo transforma
   * a espera em `recusada`.
   *
   * O áudio da janela é pedido **aqui**, antes de qualquer espera: num clique,
   * ele nasce dentro do gesto de quem usa, que é o que a política de áudio do
   * navegador quer ver.
   *
   * @param {boolean} comGesto Veio de um clique de quem usa, e não da
   *   declaração do MOD — ver `ESPERA_COM_GESTO_MS`.
   * @returns {Promise<boolean>} Se começou.
   */
  async tocar(comGesto = false) {
    if (this.solto || this.fonte) return this.fonte !== null;
    const pedido = (this.pedido += 1);
    // Sem WebAudio, `carregarSom` já recusou o som antes de existir tocador; o
    // `throw` é a mesma recusa, pelo `catch` de quem pediu, e não a frase do
    // gesto que faltou.
    const contexto = contextoDeSomDeMod();
    if (!contexto) throw new Error("esta janela não oferece WebAudio");
    // O que o navegador respondeu ao pedido de ligar o áudio, quando recusou.
    // **Guardado, e não engolido**: é o motivo que a recusa leva ao registro.
    let naoLigou;
    this.pedidoEsperando = pedido;
    // Uma suspensão em curso termina antes: o contexto diz «running» até ela
    // resolver, e a fonte que começasse ali seria suspensa logo em seguida —
    // o MOD ouviria «tocando», e ninguém ouviria nada.
    if (suspensaoDosSonsDeMod) await suspensaoDosSonsDeMod;
    // Quem parou o áudio foi o produto, pelo silêncio? Então não falta gesto:
    // falta a saída acordar, e a espera é a de um clique.
    const suspensoPeloProduto = contextoSuspensoPeloProduto === contexto;
    if (contexto.state !== "running") {
      const acordou = Promise.resolve(contexto.resume?.()).catch((falha) => {
        naoLigou = falha;
      });
      const prazo = comGesto || suspensoPeloProduto ? ESPERA_COM_GESTO_MS : ESPERA_SEM_GESTO_MS;
      await Promise.race([acordou, new Promise((pronto) => setTimeout(pronto, prazo))]);
    }
    if (this.pedidoEsperando === pedido) this.pedidoEsperando = 0;
    // Ligado de novo, ele deixa de ser o que o produto suspendeu.
    if (contexto.state === "running" && contextoSuspensoPeloProduto === contexto) {
      contextoSuspensoPeloProduto = null;
    }
    if (this.solto || pedido !== this.pedido || this.fonte) {
      agendarASuspensaoDoSom();
      return this.fonte !== null;
    }
    if (contexto.state !== "running") {
      agendarASuspensaoDoSom();
      this.avisar("recusada", comGesto, naoLigou, suspensoPeloProduto);
      return false;
    }
    const de = this.deslocamento < this.som.duration ? this.deslocamento : 0;
    let fonte = null;
    try {
      // O ganho é do contexto em que o som toca: a sessão pode ter acabado
      // entre dois `tocar` (`encerrarOSomDosMods`), e ela fecha o contexto com
      // este tocador de pé — o ganho de antes ficaria ligado a um contexto que
      // não existe mais.
      if (this.contexto !== contexto) {
        if (this.ganho) this.ganho.disconnect();
        this.ganho = contexto.createGain();
        this.ganho.connect(contexto.destination);
        this.contexto = contexto;
      }
      fonte = contexto.createBufferSource();
      fonte.buffer = this.som;
      fonte.loop = this.repetir;
      fonte.connect(this.ganho);
      fonte.start(0, de);
    } catch (falha) {
      // A fonte que não abriu não toca, e o áudio que ela acordou volta a
      // contar o silêncio: quem diz a recusa é o `catch` de quem pediu.
      fonte?.disconnect();
      agendarASuspensaoDoSom();
      throw falha;
    }
    fonte.onended = () => {
      if (this.fonte !== fonte) return;
      this.fonte = null;
      this.deslocamento = 0;
      fonte.disconnect();
      agendarASuspensaoDoSom();
      this.avisar("terminou");
    };
    this.comecou = contexto.currentTime - de;
    this.fonte = fonte;
    this.avisar("tocando");
    return true;
  }

  /** Para, e lembra onde parou. Também cancela um `tocar` que ainda espera. */
  pausar() {
    this.pedido += 1;
    const fonte = this.fonte;
    if (!fonte) return;
    this.fonte = null;
    // Em laço, o tempo tocado passa da duração: onde parou é o resto dele.
    const tocado = Math.max(0, this.contexto.currentTime - this.comecou);
    this.deslocamento = this.repetir && this.som.duration > 0 ? tocado % this.som.duration : tocado;
    fonte.onended = null;
    fonte.stop();
    fonte.disconnect();
    agendarASuspensaoDoSom();
    this.avisar("pausada");
  }

  /**
   * Solta tudo, sem avisar ninguém: quem solta é a saída, e o MOD que
   * receberia o aviso é o que está saindo.
   *
   * O último tocador a sair fecha o áudio da janela: sem som de pé, não há o
   * que ele segure.
   */
  soltar() {
    this.solto = true;
    this.pedido += 1;
    const fonte = this.fonte;
    this.fonte = null;
    if (fonte) {
      fonte.onended = null;
      fonte.stop();
      fonte.disconnect();
    }
    if (this.ganho) this.ganho.disconnect();
    this.som = null;
    tocadoresDeSomDeMod.delete(this);
    if (tocadoresDeSomDeMod.size === 0) fecharOSomDosMods();
    else agendarASuspensaoDoSom();
  }
}
