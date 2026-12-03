// SEELE — a camada comum a toda tela.
//
// Este arquivo desenha e nada mais. `specs/06-clientes-gui.md`: "Nenhuma lógica
// de protocolo em JavaScript. Se o frontend precisa saber o que é um `ssrc`,
// algo está errado." Nada aqui sabe o que é um ssrc, o que faz o sinal ser
// crítico, ou quando reconectar. Tudo isso chega decidido dentro do snapshot.
//
// O padrão é o mesmo de `seele-tui::view`: projetar o snapshot inteiro a cada
// mudança. Não há estado derivado nem cache — a tela é função de um valor que
// chega pronto. ADR 0019 explica por que isso dispensa framework.
//
// ---- o que mora aqui, e o que a divisão exige ----
//
// A ponte para o Rust, os quatro ajudantes de DOM, os formatadores puros e o
// laço que puxa o snapshot. O que só uma tela usa mora em `tela-<nome>.js`.
//
// Não há módulo nem `import` (ADR 0019): os arquivos dividem o mesmo escopo
// global, e o que muda ao dividir não é a visibilidade, é o **instante**. Uma
// função declarada em `tela-sessao.js` já existe quando qualquer coisa a chama
// de dentro de um manipulador — mas não existe enquanto `tela-boot.js` executa
// seu corpo de topo. Daí a regra que `index.html` segue e
// `apps/seele-app/tests/frontend.rs` confere:
//
//   1. `base.js` primeiro: todo o resto o usa em tempo de execução;
//   2. `glifos.js` e `frases.js` antes das telas;
//   3. cada `tela-<nome>.js` registra os **seus** ouvintes no seu próprio rodapé,
//      porque `addEventListener(…, funcao)` lê a função na hora, e não depois.
//
// `let` no topo de um script clássico é ligação de escopo de script, dividida
// entre todos eles: `tela-fim.js` escreve em `desenhado`, que `tela-sessao.js`
// declara. Isso vale porque só acontece dentro de um manipulador, muito depois
// de todos os arquivos terem rodado.

"use strict";

// ------------------------------------------------- várias sessões (E3, 0.17)
//
// **Toda a casca fala com uma sessão pelo carimbo dela** (fronteiras.md v2,
// §3 e §4; o «ISOLAMENTO FUNCIONAL» do contrato). Com três conexões abertas,
// «a sessão» deixou de existir: há a que a janela mostra (a VISTA) e as
// outras, que continuam conectadas. O conserto mora aqui, num lugar só, e não
// em cada uma das centenas de chamadas da casca:
//
// - **o comando leva o carimbo da vista no instante da chamada** — isto é, do
//   clique. Um clique que sai durante a troca de vista vai à sessão em que foi
//   dado (prova 4); um comando de máquina recebe o campo a mais e o ignora;
// - **a resposta que chega depois de a vista mudar não é aplicada à vista
//   nova** (prova 2): ela é recusada com `ForaDaVista`, nomeada, e a placa da
//   sessão de origem é marcada para reler. O efeito no servidor aconteceu onde
//   o clique o mandou; só a tela não o aplica no lugar errado;
// - **o evento de outra sessão, ou de uma geração velha, não chega aos
//   ouvintes da tela** (provas 1 e 3): vai à placa dela na trilha.
//
// Uma ponte que ainda não carimba (a de antes da 0.17, ou uma bancada) passa
// por aqui sem mudança nenhuma: sem vista conhecida não há carimbo a pôr, e um
// evento sem `sessao` é entregue como sempre.

const invocarNaJanela = window.__TAURI__.core.invoke;
const ouvirNaJanela = window.__TAURI__.event.listen;

/** A sessão que a janela mostra, `{ sessao, geracao }`, ou `null`. */
const vistaDaJanela = { sessao: null, geracao: 0 };

/** A maior geração já vista de cada sessão: um evento abaixo dela é velho. */
const geracoesDasSessoes = new Map();

/** Quantas entradas (`connect`) estão em curso: os eventos da chegada passam. */
let entradasEmCurso = 0;

/** Os ids das sessões que a janela conhece (`sessoes()`), para a chegada. */
let sessoesConhecidas = new Set();

/** O que foi recusado ou desviado, para a bancada e o registro. */
const contasDaVista = { foraDaVista: 0, eventosDesviados: 0, eventosVelhos: 0, refeitos: 0 };

/**
 * **Os comandos que falam com um servidor e cuja resposta a tela aplica**:
 * a resposta que chega depois da troca de vista é recusada (`ForaDaVista`).
 * Os de máquina ficam de fora, e uma resposta deles vale onde quer que a
 * janela esteja.
 */
const COMANDOS_DA_SESSAO = new Set([
  "snapshot", "messages", "estado_da_sessao", "membros_fora_do_ar", "open_channel",
  "send_message", "reenviar_mensagem", "descartar_mensagem", "remover_mensagem",
  "dispensar_aviso", "escolher_apelido", "icone_do_server", "imagem_da_pessoa",
  "apagar_linha", "apagar_voice_room", "aplicar_icone_do_server", "banir_pessoa",
  "criar_linha", "criar_voice_room", "expulsar_pessoa", "mover_pessoa",
  "renomear_linha", "renomear_server", "renomear_voice_room", "tirar_icone_do_server",
  "peso_da_linha", "assistir", "pedir_quadro_chave", "enter_voice_room",
  "leave_voice_room", "set_volume", "buscar", "busca_andar", "busca_limpar",
  "volumes_locais", "compartilhar_tela", "parar_de_compartilhar",
  "ajustar_limites_da_tela", "minha_imagem", "destino_do_anexo", "cabecalho_do_anexo",
  "enviar_anexo", "salvar_anexo", "prever_anexo",
  // Os cargos (G e F, 0.17): a resposta que chega depois da troca de vista vira
  // ForaDaVista, e a camada também confere a sessão de origem.
  "pedir_cargos", "explicar_permissoes", "prever_cargo", "criar_cargo", "editar_cargo",
  "mover_cargo", "apagar_cargo", "atribuir_cargo", "revogar_cargo",
  // O perfil público (0.19, `perfis.js`): a lista, os dois verbos e as imagens
  // são da sessão da vista; uma resposta que chega depois da troca não vale.
  "perfis", "gravar_perfil", "tirar_imagem_do_perfil", "enviar_imagem_do_perfil",
  "imagem_do_perfil",
  // O perfil padrão (0.19, `perfil-padrao.js`): o registro do servidor da vista
  // e a subida da foto ou da capa guardadas nesta máquina.
  "seguimento_do_perfil_padrao", "enviar_imagem_do_perfil_padrao",
  // A mesa de texto da 1.0: a edição, e a lista de banidos com o desbanir. A
  // resposta que chega depois da troca de vista é de outro servidor.
  "editar_mensagem", "desbanir_pessoa", "listar_banidos", "banidos",
  // A câmera (1.0): o pedido é da sessão em que foi feito; uma resposta que
  // chega depois da troca de vista é de outro servidor.
  "compartilhar_camera", "codificacao_da_camera",
]);

/**
 * **O número de protocolo em que nasceram editar mensagem, desbanir e a lista
 * de banidos** (a mesa de texto da 1.0).
 *
 * O retrato traz o número que a conexão negociou (`protocolo`), e a tela não
 * oferece o que o servidor não conhece: num servidor da 0.19 o EDITAR e o
 * BANIDOS não aparecem, em vez de aparecerem e responderem `ServidorAntigo`.
 * O número é do `seele-proto` (`vocabulario::desde_do_cliente`), e o guarda
 * `o_numero_da_mesa_de_texto_e_o_do_protocolo` cobra que este seja o mesmo.
 */
const PROTOCOLO_DA_MESA_DE_TEXTO = 13;

/** Se o servidor deste retrato conhece editar, desbanir e a lista de banidos. */
function servidorTemAMesaDeTexto(snapshot) {
  return Number(snapshot?.protocolo ?? 0) >= PROTOCOLO_DA_MESA_DE_TEXTO;
}

/** Comandos que trazem o carimbo deles, ou que não têm sessão a carimbar. */
// A máquina de jogo é do computador, e não da sessão que a janela mostra: o pedido
// de um servidor que não está na vista também precisa ser respondido.
const SEM_CARIMBO_DA_VISTA = new Set([
  "connect", "sessoes", "foco_de_voz",
  // O teste de conexão é da máquina, e não de uma sessão: ele é oferecido na
  // entrada e na tela de fim, onde a sessão da vista pode já ter acabado, e o
  // carimbo dela faria a ponte recusar o aperto como `NotConnected`.
  "abrir_o_teste_de_rede",
  "maquina_aceitar", "maquina_recusar", "maquina_desligar", "maquina_revogar", "maquinas_aceitas", "maquinas_sobras",
]);

/** A vista passa a ser esta sessão (a resposta de `connect` ou `ver_sessao`). */
function porNaVista(carimbo) {
  if (!carimbo || typeof carimbo.sessao !== "number") return;
  vistaDaJanela.sessao = carimbo.sessao;
  vistaDaJanela.geracao = carimbo.geracao ?? 0;
  anotarGeracao(carimbo);
}

/**
 * **A entrada que não passou pelo `invoke("connect")` da casca** (o defeito
 * de isolamento achado pela E2E de cargos, G e browser-signaling): na web, o
 * COLAR UM LINK e o ENTRAR do celular entram pela identidade do navegador, que
 * chama a ponte por dentro. A ponte punha T na vista dela, e a janela ficava
 * com S: a tela mostrava T e todo comando saía carimbado para S. Quem desenha
 * a entrada (`depoisDeConectar`) chama isto antes de desenhar.
 *
 * Com o carimbo de outra sessão: sobe a época, como o `connect` sobe — uma
 * resposta atrasada de S vira `outra-visita`, e não é desenhada em T —, e põe
 * a sessão na vista. Com a mesma sessão (o caminho do desktop, em que o
 * `invoke("connect")` já a pôs), ou sem carimbo, não faz nada.
 */
function porNaVistaAEntrada(resposta) {
  const carimbo = resposta?.carimbo;
  if (!carimbo || typeof carimbo.sessao !== "number") return false;
  if (carimbo.sessao === vistaDaJanela.sessao) return false;
  epocaDaVista += 1;
  sessoesConhecidas.add(carimbo.sessao);
  porNaVista(carimbo);
  return true;
}

/** Anota a geração de uma sessão; responde se ela é velha. */
function anotarGeracao(carimbo) {
  const antes = geracoesDasSessoes.get(carimbo.sessao) ?? 0;
  const geracao = carimbo.geracao ?? 0;
  if (geracao < antes) return true;
  geracoesDasSessoes.set(carimbo.sessao, geracao);
  if (carimbo.sessao === vistaDaJanela.sessao) vistaDaJanela.geracao = geracao;
  return false;
}

/** A placa de uma sessão mudou: a trilha relê `sessoes()` (tela-sessao.js). */
function marcarAPlaca(sessao, motivo) {
  if (typeof aoMudarUmaSessao === "function") aoMudarUmaSessao(sessao, motivo);
}

/** A resposta carimbada: `NaSessao { carimbo, valor }`, ou o retrato achatado. */
function carimboDaResposta(resposta) {
  if (!resposta || typeof resposta !== "object" || Array.isArray(resposta)) return null;
  const carimbo = resposta.carimbo;
  return carimbo && typeof carimbo.sessao === "number" ? carimbo : null;
}

/**
 * **A época da vista**: sobe a cada pedido de troca (`ver_sessao`) e a cada
 * entrada (`connect`), no instante do pedido. Só a resposta da época mais
 * recente muda a vista — antes de qualquer efeito —, e a de uma época velha é
 * descartada com `VistaSuperada`. E toda resposta de sessão leva a época em que
 * foi pedida: uma resposta da primeira visita a A não vale na segunda (A → B →
 * A), mesmo sendo de A.
 */
let epocaDaVista = 0;

/**
 * **O domínio do `pedido` nativo de `ver_sessao`**: a instância desta carga da
 * janela, que o backend emite (`instancia_da_janela`, um número que só sobe no
 * processo), e um contador local. Nada depende de relógio: o `Date.now() +
 * época` de antes saía MENOR que o último pedido depois de recarregar a página
 * ou com o relógio recuando, e o backend recusava pedidos válidos (medido pelo
 * Codex). Não é a época do backend, e não é comparado com ela.
 */
let pedidosDaVista = 0;
let instanciaDaJanela = null;

/** A instância desta carga, pedida uma vez; `null` onde não há (a ponte web). */
function aInstanciaDaJanela() {
  if (instanciaDaJanela === null) {
    instanciaDaJanela = Promise.resolve()
      .then(() => invocarNaJanela("instancia_da_janela"))
      .then((instancia) => (typeof instancia === "number" ? instancia : null))
      .catch(() => null);
  }
  return instanciaDaJanela;
}

/** A recusa de uma resposta que não vale mais na tela, contada e nomeada. */
function respostaQueNaoVale(sessao, comando, motivo) {
  contasDaVista.foraDaVista += 1;
  if (sessao !== null) marcarAPlaca(sessao, "resposta");
  return { ForaDaVista: { sessao, comando, motivo } };
}

/**
 * O `invoke` da casca: o do Tauri (ou o da ponte web), com o carimbo da vista
 * e a conferência da resposta. Ver o começo desta seção.
 */
async function invoke(comando, args) {
  const origem = vistaDaJanela.sessao;
  const trocaDeVista = comando === "connect" || comando === "ver_sessao";
  // A época deste pedido: nova para quem troca a vista, a de agora para o resto.
  const epoca = trocaDeVista ? ++epocaDaVista : epocaDaVista;
  let enviados = args;
  if (origem !== null && !SEM_CARIMBO_DA_VISTA.has(comando) && !(args && "carimbo" in args)) {
    enviados = { ...(args ?? {}), carimbo: { sessao: origem, geracao: vistaDaJanela.geracao } };
  }
  // O backend e a ponte recebem a ordem da troca, e ignoram uma mais velha
  // que a última que aplicaram. A ponte web lê `epoca`; o comando nativo lê
  // `pedido: { instancia, n }`, a instância desta carga da janela (emitida pelo
  // backend) e o número do pedido nela. O número sai AGORA, na ordem dos
  // cliques; a instância é a mesma promessa para todos, e os pedidos saem na
  // mesma ordem em que foram numerados.
  if (comando === "ver_sessao") {
    const n = ++pedidosDaVista;
    const instancia = await aInstanciaDaJanela();
    enviados = { ...(enviados ?? {}), epoca };
    if (instancia !== null) enviados.pedido = { instancia, n };
  }
  // A saída revoga a vista no gesto, antes do IPC: snapshots e listas em voo
  // não podem ressuscitá-la enquanto o nativo encerra a conexão.
  const saiDaVista = (comando === "disconnect" || comando === "encerrar_sessao") &&
    enviados?.carimbo?.sessao === origem && origem !== null;
  const geracaoDaSaida = vistaDaJanela.geracao;
  const epocaDaSaida = saiDaVista ? ++epocaDaVista : null;
  if (saiDaVista) vistaDaJanela.sessao = null;
  if (comando === "connect") entradasEmCurso += 1;
  let resposta;
  try {
    try {
      resposta = await invocarNaJanela(comando, enviados);
    } catch (falha) {
      // **Geração velha da MESMA sessão** (uma reconexão no meio): refeito uma
      // vez, com a geração que o Rust disse, e nunca para outra sessão. O
      // refeito passa pelo MESMO pós-processamento de baixo: a sessão, a
      // geração e a época são conferidas como as de qualquer resposta.
      // O nativo recusa o pedido de vista atrasado como `PedidoVelho`: para a
      // tela é a mesma `VistaSuperada` da ponte web.
      if (falha?.PedidoVelho && comando === "ver_sessao") {
        throw { VistaSuperada: { sessao: enviados.sessao, epoca } };
      }
      const nao = falha?.SessaoNaoConfere;
      if (!(nao && enviados?.carimbo && nao.esperado > enviados.carimbo.geracao)) throw falha;
      contasDaVista.refeitos += 1;
      anotarGeracao({ sessao: enviados.carimbo.sessao, geracao: nao.esperado });
      enviados = { ...enviados, carimbo: { ...enviados.carimbo, geracao: nao.esperado } };
      resposta = await invocarNaJanela(comando, enviados);
    }
  } catch (falha) {
    // Falha de transporte não transforma a saída em sucesso. Uma navegação
    // posterior, porém, continua dona da vista e do foco.
    if (saiDaVista && epocaDaVista === epocaDaSaida && vistaDaJanela.sessao === null) {
      vistaDaJanela.sessao = origem;
      vistaDaJanela.geracao = geracaoDaSaida;
    }
    throw falha;
  } finally {
    if (comando === "connect") entradasEmCurso -= 1;
  }

  // Sair da sessão mostrada deixa a janela sem vista: nada mais leva o
  // carimbo dela, e um evento atrasado dela vai à placa, e não à tela.
  if ((comando === "disconnect" || comando === "encerrar_sessao") &&
      enviados?.carimbo?.sessao === vistaDaJanela.sessao) {
    vistaDaJanela.sessao = null;
  }
  // A entrada nova e a troca de vista põem a sessão na vista — só a mais
  // recente, e antes de devolver a resposta a quem desenha.
  if (trocaDeVista && resposta?.carimbo) {
    if (epoca !== epocaDaVista) {
      if (comando === "ver_sessao") throw { VistaSuperada: { sessao: resposta.carimbo.sessao, epoca } };
      // Uma entrada superada por uma troca depois dela: a sessão nova existe
      // (a placa a mostra), mas a vista é a da troca. Quem chamou o `connect`
      // decide o resto pela tentativa dele (`tela-boot.js`).
      sessoesConhecidas.add(resposta.carimbo.sessao);
      anotarGeracao(resposta.carimbo);
      resposta.superada = true;
      return resposta;
    }
    porNaVista(resposta.carimbo);
    // A época da vista é a `geracao` que os MODs conferem (`entrarNaGeracao`).
    if (resposta.geracao === undefined && resposta.vista !== undefined) resposta.geracao = resposta.vista;
    return resposta;
  }

  const carimbo = carimboDaResposta(resposta);
  const veioDe = carimbo?.sessao ?? (enviados?.carimbo?.sessao ?? null);
  const daSessao = COMANDOS_DA_SESSAO.has(comando) || carimbo !== null;
  if (daSessao && veioDe !== null) {
    if (veioDe !== vistaDaJanela.sessao) throw respostaQueNaoVale(veioDe, comando, "outra-sessao");
    if (epoca !== epocaDaVista) throw respostaQueNaoVale(veioDe, comando, "outra-visita");
    if (carimbo && anotarGeracao(carimbo)) throw respostaQueNaoVale(veioDe, comando, "geracao-velha");
  }
  // `NaSessao { carimbo, epoca, valor }` (ou o legado `{ carimbo, valor }`): a
  // tela recebe o valor, como sempre recebeu — um array, `null` ou um objeto,
  // sem tocar na forma. O retrato achatado tem os campos do `Snapshot` ao lado
  // do carimbo, e passa inteiro.
  if (ehEnvelopeNaSessao(resposta, carimbo)) return resposta.valor;
  return resposta;
}

const CAMPOS_DO_ENVELOPE = new Set(["carimbo", "epoca", "valor"]);

/** `NaSessao`: só `carimbo`, `valor` e (do backend atual) `epoca` — nada mais. */
function ehEnvelopeNaSessao(resposta, carimbo) {
  if (!carimbo || !("valor" in resposta)) return false;
  return Object.keys(resposta).every((chave) => CAMPOS_DO_ENVELOPE.has(chave));
}

/**
 * O `listen` da casca. O `seele://event` chega como `{ sessao, geracao,
 * vista, evento }`; os ouvintes da tela recebem só o `evento` da vista, com a
 * geração em dia. O das outras vai à placa delas.
 */
function listen(nome, ouvinte) {
  if (nome !== "seele://event") return ouvirNaJanela(nome, ouvinte);
  return ouvirNaJanela(nome, (mensagem) => {
    const carga = mensagem?.payload;
    if (!carga || typeof carga !== "object" || typeof carga.sessao !== "number" || !("evento" in carga)) {
      ouvinte(mensagem);
      return;
    }
    const carimbo = { sessao: carga.sessao, geracao: carga.geracao ?? 0 };
    if (anotarGeracao(carimbo)) {
      contasDaVista.eventosVelhos += 1;
      return;
    }
    const daVista = carga.sessao === vistaDaJanela.sessao;
    // Os eventos da chegada de uma sessão que a janela ainda não conhece: a
    // entrada em curso os filtra pela tentativa (`ConnectStageChanged`).
    const daChegada = !daVista && entradasEmCurso > 0 && !sessoesConhecidas.has(carga.sessao);
    if (!daVista && !daChegada) {
      // A abertura e o fim de tela da sessão de fora vão ao registro do palco
      // antes do desvio: a volta à vista religa por ele (`palcoDeFora`).
      if (typeof palcoDeFora === "function") palcoDeFora(carga.sessao, carimbo.geracao, carga.evento);
      contasDaVista.eventosDesviados += 1;
      marcarAPlaca(carga.sessao, "evento");
      return;
    }
    ouvinte({ ...mensagem, payload: carga.evento });
  });
}

const $ = (id) => document.getElementById(id);

// ---------------------------------------------------------------- utilidades

/**
 * O horário local de um instante do servidor.
 *
 * A FFI entrega **segundos** — a unidade está no nome do campo porque errá-la
 * já desenhou toda mensagem como 1970 uma vez.
 */
function relogio(segundos) {
  if (!segundos) return "--:--";
  const quando = new Date(segundos * 1000);
  return quando.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

/**
 * Quanto tempo faz, em palavras curtas.
 *
 * A data exata não ajuda a escolher para onde voltar; "ontem" ajuda.
 */
function quando(segundos) {
  if (!segundos) return "—";
  const dias = Math.floor((Date.now() / 1000 - segundos) / 86400);
  if (dias <= 0) return "hoje";
  if (dias === 1) return "ontem";
  return `${dias} dias`;
}

/**
 * A marca de bloco de uma faixa do sinal.
 *
 * `specs/06-clientes-gui.md`: nenhuma informação transmitida só por cor. A marca
 * é a metade que sobrevive sem cor nenhuma, e é desenhada em toda paleta — uma
 * marca que só aparece quando piora é uma marca que ninguém aprendeu a ler.
 *
 * Três entradas, as mesmas três de `seele-tui::theme` (ADR 0024). A quarta,
 * `Acceptable`, saiu com a faixa: ela não chega mais do core, e o `?? "░"` a
 * levaria para crítico — que é a leitura certa para um nome que este cliente
 * não conhece, e a errada para um que ele conhecia semana passada.
 */
function marcaSync(faixa) {
  return { Nominal: "█", Degraded: "▒", Critical: "░" }[faixa] ?? "░";
}

/**
 * Substitui os filhos de um elemento por uma lista nova.
 *
 * **Os mesmos nós na mesma ordem não são trocados** — nem a lista vazia num pai
 * vazio: o `replaceChildren` registra a troca do mesmo jeito, e o tique de
 * 500 ms repovoa as regiões de MOD (quase sempre vazias) a cada quadro.
 */
function repovoar(pai, filhos) {
  const lista = Array.isArray(filhos) ? filhos : [...filhos];
  const atuais = pai.childNodes;
  if (atuais.length === lista.length && lista.every((filho, i) => atuais[i] === filho)) return;
  pai.replaceChildren(...lista);
}

// ------------------------------------------------- escrever só o que mudou
//
// **A tela parada não muda o DOM.** O retrato é redesenhado inteiro duas vezes
// por segundo (`atualizar`, no tique de 500 ms do `tela-sessao.js`), e cada
// `x.hidden = …`, `x.textContent = …`, `x.title = …`, `x.dataset.y = …`,
// `setAttribute` e `classList.toggle` REGISTRA uma mutação mesmo quando o
// valor é o que já estava lá (medido no Chromium e no WebKit em 11/11/2026: 67 a 75 mutações
// por tique com o retrato igual, ~150 por segundo, numa sessão em que nada
// acontecia; a `area-util.cjs` reprovava quando três tiques caíam na janela
// de 1 s dela). Cada uma acorda os observadores da tela — a fileira estreita
// e a bandeja da chamada (`composicao-0174.js`), os avisos do celular
// (`celular-ajustes.js`) —, que reescreviam o que espelham, e assim por diante.
// É a mesma família do roster refeito a cada meio segundo (`vestirComo`,
// `pintarOFundo`): comparar antes de escrever.
//
// Estas seis são o `=` de sempre com a comparação na frente. Comparam pela
// propriedade, como quem as chama escrevia, e por isso servem também aos
// dublês de elemento dos guardas (`tests/frontend.rs`). Onde o nó de texto tem
// de ser o MESMO de um quadro ao outro (a seleção, o leitor de tela), o texto
// vai por `escreverOTexto` (`tela-sessao.js`), que muda o `nodeValue`.

/** `nodo.hidden = escondido`, só quando muda. */
function porOEscondido(nodo, escondido) {
  if (nodo.hidden !== escondido) nodo.hidden = escondido;
}

/** `nodo.textContent = texto`, só quando muda. */
function porOTexto(nodo, texto) {
  if (nodo.textContent !== texto) nodo.textContent = texto;
}

/** `nodo.title = titulo`, só quando muda. */
function porOTitulo(nodo, titulo) {
  if (nodo.title !== titulo) nodo.title = titulo;
}

/** `nodo.setAttribute(nome, valor)`, só quando muda. */
function porOAtributo(nodo, nome, valor) {
  const texto = String(valor);
  if (nodo.getAttribute(nome) !== texto) nodo.setAttribute(nome, texto);
}

/** `nodo.dataset[chave] = valor`, só quando muda. */
function porODado(nodo, chave, valor) {
  const texto = String(valor);
  if (nodo.dataset[chave] !== texto) nodo.dataset[chave] = texto;
}

/** `nodo.classList.toggle(classe, presente)`, só quando muda. */
function porAClasse(nodo, classe, presente) {
  if (nodo.classList.contains(classe) !== presente) nodo.classList.toggle(classe, presente);
}

function elemento(tag, classe, texto) {
  const nodo = document.createElement(tag);
  if (classe) nodo.className = classe;
  if (texto !== undefined) nodo.textContent = texto;
  return nodo;
}

// ------------------------------------------------------ o teste de conexão
//
// A lacuna 8 da análise para a 1.0: a página de diagnóstico existia e nada
// levava a ela. Quem não conectava por causa de rede lia uma frase e ficava
// sem caminho. As frases e a lista das falhas que a oferecem moram em
// `frases.js` (`FRASES_DO_TESTE_DE_CONEXAO`, `falhaDeRede`).

/**
 * **A oferta do teste de conexão para `erro`**, ou `null` quando `erro` não é
 * uma falha de rede: um botão, a nota que diz o que ele faz, e o lugar onde a
 * tela diz o que aconteceu com o aperto.
 *
 * O aperto pede `abrir_o_teste_de_rede` com o **nome** da falha, e mais nada:
 * nem o endereço, nem o convite, nem o apelido saem daqui. No app o Rust monta
 * o endereço da página publicada e abre o navegador do sistema; na página a
 * ponte abre uma aba da mesma origem. Nos dois, se não abrir, a recusa traz o
 * endereço, e a tela o diz: um botão que falha calado é o defeito que este
 * repositório mais pagou.
 *
 * Sem `href`: nesta janela um clique do meio navegaria o SEELE para a página,
 * sem caminho de volta (o mesmo motivo do link de uma mensagem).
 */
function ofertaDoTesteDeConexao(erro) {
  const falha = falhaDeRede(erro);
  if (falha === null) return null;
  const frases = FRASES_DO_TESTE_DE_CONEXAO;
  const onde = typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI ? "naPagina" : "noApp";
  const oferta = elemento("div", "teste-de-conexao");
  oferta.dataset.falha = falha;
  const botao = elemento("button", "botao-fantasma teste-de-conexao-abrir", frases.abrir);
  botao.type = "button";
  const nota = elemento("p", "teste-de-conexao-nota", frases.nota[onde]);
  // Vazia e à vista: uma região viva anuncia o que entra nela, e não o que
  // já estava escrito quando ela apareceu.
  const estado = elemento("p", "teste-de-conexao-estado");
  estado.setAttribute("role", "status");
  botao.addEventListener("click", () => {
    estado.textContent = "";
    delete estado.dataset.tipo;
    // Sem `await` antes do `invoke`: na página a aba só abre dentro do gesto.
    invoke("abrir_o_teste_de_rede", { erro: falha }).then(
      () => {
        estado.textContent = frases.abriu[onde];
      },
      (recusa) => {
        const endereco = recusa?.NavegadorNaoAbriu?.endereco;
        estado.dataset.tipo = "erro";
        estado.textContent = typeof endereco === "string" && endereco !== ""
          ? frases.naoAbriu[onde](endereco)
          : frases.naoAbriu.semEndereco;
        if (!endereco) console.warn("o teste de conexão não abriu:", recusa);
      },
    );
  });
  oferta.append(botao, nota, estado);
  return oferta;
}

/**
 * Põe em `caixa` a oferta para `erro`, ou a esvazia e esconde quando `erro`
 * não é uma falha de rede. Devolve se ofereceu.
 */
function oferecerOTesteDeConexao(caixa, erro) {
  const oferta = ofertaDoTesteDeConexao(erro);
  caixa.replaceChildren(...(oferta ? [oferta] : []));
  caixa.hidden = oferta === null;
  return oferta !== null;
}

// ----------------------------------------------- os tetos dos campos do fio
//
// Pendência 58, item 55 (lote C55 da F5). Os campos que a janela escreve e o fio
// carrega — o apelido, o nome de um canal ou de uma sala, o nome do servidor e
// o motivo de um banimento — tinham `maxlength`, que conta caracteres, e o fio
// conta **bytes**: um nome acentuado cabia no campo e não no quadro. Desde o
// lote P61 o núcleo recusa um comando assim sem derrubar o enlace, e o registra
// no `seele.log`; mas a janela não ficava sabendo, e o pedido sumia calado.
// Agora cada campo confere aqui antes de mandar, e diz o teto.

/** Quantos bytes UTF-8 este texto ocupa. */
function bytesDe(texto) {
  return new TextEncoder().encode(texto).length;
}

/**
 * Os tetos dos campos (`limites_dos_campos`), pedidos uma vez, ou `null`.
 *
 * Do Rust, que os lê do `seele-proto` pela FFI, e não de um número escrito
 * aqui: são os que o `encode` confere, e o guarda
 * `nenhum_teto_do_fio_dos_campos_e_escrito_a_mao_na_ui`, de `tests/frontend.rs`,
 * reprova uma cópia. Uma pergunta que falhou não fica guardada: a seguinte
 * pergunta de novo.
 */
let tetosPedidos = null;

function tetosDosCampos() {
  tetosPedidos ??= invoke("limites_dos_campos").catch((falha) => {
    console.warn("limites_dos_campos:", falha);
    tetosPedidos = null;
    return null;
  });
  return tetosPedidos;
}

/**
 * A frase de um texto que passa do teto do campo, ou `null` quando ele cabe.
 *
 * `campo` é o nome do teto em `limites_dos_campos`, e o texto é o que vai sair,
 * já aparado. Sem o teto (a ponte não respondeu), nada é dito: avisar a partir
 * de um palpite seria pior que não avisar, e o núcleo continua recusando o que
 * não cabe, como antes.
 */
async function passaDoTeto(campo, texto) {
  const teto = (await tetosDosCampos())?.[campo];
  if (typeof teto !== "number") return null;
  const bytes = bytesDe(texto);
  return bytes > teto ? fraseDoTeto(teto, bytes) : null;
}

// ------------------------------------------------- a casca do navegador (P5)
//
// O que a casca do celular troca no desktop, e só isto (spec da F8, §9.4). Cada
// campo nasce com o comportamento de hoje, e o desktop, que nunca os troca, não
// muda: `celular-*.js` só roda com a marca dele na raiz.
//
//   - `depoisDeDesenhar`: quem redesenha o que é do celular depois de cada
//     quadro (P6, no fim de `desenhar`);
//   - `pedirSenhaDaSala`: a pergunta da senha de uma sala, que devolve a senha
//     ou `null` quando a pessoa desiste (P7);
//   - `enterEnvia`: o Enter do compositor envia; no celular o Return quebra a
//     fileira, e só o ENVIAR envia (P8);
//   - `avisoDeFone`: a frase do aviso de fone (P9);
//   - `avisoDoMicrofonePorVoz`: a frase que diz, a quem entra numa sala com o
//     microfone abrindo sem tecla (sempre aberto, que é o de quem chega, ou
//     por voz: recebe o modo), que ele abre sozinho e onde se troca para a
//     tecla. No celular não há tecla, e a casca dele a devolve vazia: a faixa
//     não acende;
//   - `fraseDoModo`: como o microfone abre, na faixa de contexto de
//     CONFIGURAÇÕES. Recebe o modo e a frase do desktop, e o padrão a devolve:
//     a frase, com o nome da tecla, continua no `tela-server.js`;
//   - `entradaDireta`: se a casca dispensa o aperto da tela de entrada para
//     este veredito (P11, em `entrarNaAutenticacao`; D-celular-3). Devolve
//     `null`, e o aperto aparece como hoje, ou as frases do registro e do
//     anúncio da entrada direta. O passo de entrar roda igual nos dois casos.
//   - `vestirASala`: o que a casca acrescenta ao `li` de uma sala de voz (no
//     `desenharCanais`), sobre a linha **montada** e antes da reconciliação da
//     coluna: o que ela põe ali é casado com o quadro anterior como o resto, e
//     o ENTRAR e o que a casca acrescenta ficam os mesmos nós de um quadro ao
//     seguinte (pendência 63(b) no celular; aprovado pela orquestradora em
//     16/10). **Não mexe na chave da linha** (`chaveNaLista`, a sala), não troca
//     o `li` e veste a mesma sala sempre do mesmo jeito: a reconciliação casa
//     os filhos pela etiqueta e pela primeira classe, e um feitio que mudasse a
//     cada quadro trocaria os nós. Uma chamada só, e no desktop não faz nada.
//   - `esperaNoAparelho`: a sala de espera da portaria volta pela lista do
//     aparelho (as cascas do navegador, onde o endereço sozinho não abre
//     conexão), e não pelo link ou endereço neste computador. Só muda a frase
//     de `perguntarAntesDeSairDaEspera` (0.19).
//   (O `detalhesNaLinha` saiu na 0.19: a linha da pessoa não mostra mais o
//   `pessoa.detalhes` em casca nenhuma; o lugar dele é a ficha da pessoa,
//   `fichaDaPessoa` no tela-sessao.js, nas duas.)
//
// Selado, e não congelado: a casca troca os valores, e ninguém acrescenta
// campo. Um campo novo é um ponto novo, e entra aqui com o nome dele.
const CASCA = Object.seal({
  depoisDeDesenhar: [],
  pedirSenhaDaSala: async () => window.prompt("Senha da sala"),
  enterEnvia: true,
  avisoDeFone: () => AVISO_DE_FONE,
  avisoDoMicrofonePorVoz: (modo) => (modo === "Open" ? AVISO_DO_MICROFONE_ABERTO : AVISO_DO_MICROFONE_POR_VOZ),
  fraseDoModo: (_modo, doDesktop) => doDesktop,
  entradaDireta: (_veredito, _deOnde) => null,
  oferecerLinkDoNavegador: null,
  vestirASala: (_item, _sala, _snapshot) => {},
  esperaNoAparelho: false,
});

// --------------------------------------------------------------- o snapshot

async function atualizar() {
  try {
    desenhar(await invoke("snapshot"));
  } catch (erro) {
    // Sem sessão. Não é uma falha: é o estado antes de conectar e depois de sair.
    if (erro !== "NotConnected") console.warn("snapshot:", erro);
  }
}

function digitando() {
  const ativo = document.activeElement;
  return ativo && (ativo.tagName === "INPUT" || ativo.tagName === "TEXTAREA");
}

/**
 * O nome que uma pessoa lê para o código que o navegador dá.
 *
 * **Este é o único lugar do produto que nomeia teclas**, e é de propósito: o
 * `preferences.rs` diz, por escrito, que o valor atravessa opaco por lá porque
 * «quem lê teclado é a casca, e é o único lugar que pode nomeá-las».
 *
 * Aqui e não em `tela-server.js`, onde morava: a lista de atalhos da
 * configuração deixou de ser a única a nomear a tecla de falar. A linha de
 * estado do operador, a faixa de contexto da configuração e a ajuda dizem
 * «enquanto segura ESPAÇO» com a tecla gravada, e `base.js` é o que carrega
 * antes de todas elas.
 *
 * O que não estiver na tabela sai como o próprio código. Um nome feio é melhor
 * que um nome errado, e melhor ainda que uma tecla que a lista não sabe
 * mostrar.
 */
function nomeDaTecla(codigo) {
  const nomes = {
    Space: "ESPAÇO",
    Enter: "ENTER",
    Tab: "TAB",
    Backquote: "`",
    ShiftLeft: "SHIFT ESQ",
    ShiftRight: "SHIFT DIR",
    ControlLeft: "CTRL ESQ",
    ControlRight: "CTRL DIR",
    AltLeft: "ALT ESQ",
    AltRight: "ALT DIR",
    CapsLock: "CAPS",
  };
  if (nomes[codigo]) return nomes[codigo];
  // `KeyF` vira `F`, `Digit4` vira `4`, `F9` fica `F9`.
  const letra = /^Key([A-Z])$/.exec(codigo);
  if (letra) return letra[1];
  const numero = /^Digit([0-9])$/.exec(codigo);
  if (numero) return numero[1];
  return codigo;
}

// ------------------------------------------------------------ trocar de tela
//
// Toda transição desta janela é um `hidden` que sobe numa `<section class="tela">`
// e desce noutra. Isso desenha certo e deixa o teclado para trás.
//
// Esconder o ancestral do elemento focado devolve o foco ao `<body>`, e nada
// foca nada na tela que entra. As três consequências foram medidas com gente
// usando: quem abre a chamada pelo teclado cai no começo do documento e tabula
// até o botão de volta; quem volta não recebe o botão que apertou; e um leitor
// de tela não anuncia mudança nenhuma, porque do ponto de vista dele nada
// aconteceu. É WCAG 2.4.3 — a ordem do foco tem que preservar sentido.
//
// Três funções fecham isso, e as telas as chamam em volta do `hidden` que já
// escreviam. Nenhuma delas decide qual é a tela seguinte: isso continua sendo
// da tela que troca, e é a única coisa que ela sabe e este arquivo não.

/**
 * Onde o foco estava quando cada tela saiu de cena.
 *
 * Chaveado pela tela **deixada**, porque é isso que a volta pergunta: o que
 * estava focado da última vez que esta tela esteve na frente? Guarda o
 * elemento e não um `id` de propósito — metade dos controles desta janela é
 * desenhada pelo JavaScript e não tem `id` nenhum, e o botão de uma sala de voz
 * é reconstruído a cada snapshot.
 */
const focoDeVolta = new Map();

/**
 * Se dá para pôr o foco nisto agora.
 *
 * `focus()` num elemento escondido não faz nada e não avisa: o foco fica onde
 * estava, que depois de um `hidden` é o `<body>` — exatamente a falha que estas
 * funções existem para consertar, reintroduzida por dentro. Daí a conferência
 * antes, e não um `try`.
 *
 * `getClientRects()` vazio é uma resposta só para os três casos que a volta
 * encontra: escondido, arrancado da árvore no redesenho, e dentro de uma tela
 * que ainda não apareceu.
 */
function focavel(alvo) {
  return (
    Boolean(alvo) &&
    alvo.isConnected &&
    !alvo.disabled &&
    alvo.getClientRects().length > 0
  );
}

/**
 * Diz, para quem não vê, que a tela mudou.
 *
 * Um `role="status"` fora das telas, escrito **depois** de a troca acontecer.
 * Zerar antes não é higiene: uma região viva anuncia o que mudou nela, e
 * escrever a mesma frase por cima dela mesma não é mudança — sem isto, a
 * segunda visita seguida à mesma tela seria silenciosa, que é justo o caso de
 * quem abre e fecha a configuração para conferir uma coisa.
 */
function anunciar(frase) {
  const alvo = $("anuncio");
  alvo.textContent = "";
  // Num quadro à parte: zerar e escrever na mesma volta do laço de eventos é
  // uma mudança só, e o leitor de tela só vê o resultado dela.
  requestAnimationFrame(() => {
    alvo.textContent = frase;
  });
}

/**
 * Lembra o foco de uma tela, antes de escondê-la.
 *
 * Chamada com a tela ainda visível, ou não há foco nenhum para guardar.
 */
function guardarFoco(tela) {
  const raiz = $(tela);
  const ativo = document.activeElement;
  if (ativo && ativo !== document.body && raiz.contains(ativo)) {
    focoDeVolta.set(tela, ativo);
  } else {
    focoDeVolta.delete(tela);
  }
}

/**
 * Entra numa tela: põe o foco nela e anuncia a mudança.
 *
 * Não é o primeiro elemento. Cada tela nomeia o seu alvo em `data-foco`, ao
 * lado de si mesma na marcação, e escolhe o que ela existe para fazer — a
 * autenticação escolhe VERIFICAR IDENTIDADE, o fim escolhe SAIR, a chamada
 * escolhe a chave do microfone. Tabular até lá seria atravessar um cabeçalho
 * inteiro para chegar na única coisa que a tela pede.
 *
 * Sem `data-foco` o foco vai para a própria `<section>`, que carrega
 * `tabindex="-1"`. É o caso da operação, e é escolha e não omissão: aquela tela
 * não tem uma ação, tem quatro colunas — e o único controle plausível ali é um
 * campo de texto, que ligaria `digitando()` e desligaria o push-to-talk da
 * barra de espaço no instante em que a pessoa entra no servidor.
 *
 * Chamada **depois** de a tela desenhar, porque um botão ainda desabilitado
 * não aceita foco; `focavel` cobre o resto e cai na `<section>`.
 */
function abrirTela(tela, frase) {
  const raiz = $(tela);
  const preferido = raiz.dataset.foco ? $(raiz.dataset.foco) : null;
  (focavel(preferido) ? preferido : raiz).focus();
  anunciar(frase ?? raiz.dataset.anuncio ?? "");
}

/**
 * Volta para uma tela, devolvendo o foco a quem saiu dela.
 *
 * A outra metade de `guardarFoco`: quem apertou CHAMADA no cabeçalho recebe o
 * CHAMADA de volta ao fechar, e não o começo do documento. Sem o que guardar —
 * primeira visita, ou um controle que o redesenho arrancou — a tela é aberta
 * como qualquer outra.
 */
function voltarParaTela(tela) {
  const guardado = focoDeVolta.get(tela);
  focoDeVolta.delete(tela);
  if (!focavel(guardado)) {
    abrirTela(tela);
    return;
  }
  guardado.focus();
  anunciar($(tela).dataset.anuncio ?? "");
}

// ---------------------------------------------------- o que saiu daqui
//
// O modo `LEGENDAS SIMPLES` — `legendasSimples`, `aplicarLegendas`, a chave no
// `localStorage`, a classe `legendas-simples` no `body` e o interruptor no
// Terminal servidor — não existe mais. Ele nasceu ligado por omissão e ninguém
// nunca o desligou, então o que ele de fato era é uma segunda forma de a mesma
// frase existir: escondida atrás de uma preferência que só quem construiu o app
// sabia que havia.
//
// O texto que aquele modo carregava **não** saiu junto. O que descreve a
// consequência de um controle é do produto e continua na tela, sempre visível,
// como `.nota` de `base.css`; o que descrevia o mecanismo por trás dele saiu com
// o modo. `apps/seele-app/tests/frontend.rs` prende as duas metades.

/**
 * Fecha uma camada quando se aperta fora da caixa dela.
 *
 * O `Escape` sozinho não bastava, e a razão é de quem usa: ele está longe da
 * mão que acabou de clicar, e quem nunca leu a documentação não tem por que
 * saber que ele fecha. Apertar fora é o gesto que todo mundo já tenta primeiro.
 *
 * # Por que aqui e não quatro vezes
 *
 * São quatro camadas — ajuda, compartilhar, moderação e portaria — e cada uma
 * já repetia o próprio `Escape`. Uma quinta camada escrita amanhã ganha isto de
 * graça ao chamar esta função, e não por lembrar de copiar um ouvinte.
 *
 * # O alvo é o véu, e só ele
 *
 * `evento.target === camada` e não `!caixa.contains(...)`: um clique que começa
 * dentro da caixa e termina fora — arrastar para selecionar um texto e soltar
 * no escuro — dispara no elemento onde **começou**, e fechar ali apagaria da
 * tela o que a pessoa estava lendo. O `mousedown` é conferido junto pelo mesmo
 * motivo: sem ele, soltar o botão fora depois de arrastar de dentro fecharia.
 */
function fecharAoClicarFora(id, fechar) {
  const camada = $(id);
  if (!camada) return;
  let comecouNoVeu = false;
  camada.addEventListener("mousedown", (evento) => {
    comecouNoVeu = evento.target === camada;
  });
  camada.addEventListener("click", (evento) => {
    if (comecouNoVeu && evento.target === camada) fechar();
    comecouNoVeu = false;
  });
}

// --------------------------------------------------- recarregar não é opção
//
// **Recarregar quebra o produto, e o menu do botão direito oferece isso.**
//
// A janela é uma casca sobre uma sessão que vive no Rust. Um `location.reload()`
// não derruba a sessão — ela continua conectada, o áudio continua correndo —,
// mas joga fora tudo que esta camada sabe: em que tela se estava, qual Linha
// estava aberta, o histórico desenhado. O resultado é a tela de entrada por
// cima de uma conversa em andamento, e nada dizendo o que aconteceu.
//
// Num site, recarregar é o gesto universal de «tenta de novo». Aqui é o gesto
// que estraga. Nenhum aviso resolve isso: a pessoa que aperta recarregar já
// decidiu que é inofensivo, porque em todo lugar é.
//
// ---- por que não simplesmente apagar o menu ----
//
// Porque o mesmo menu carrega copiar e colar, e num campo de texto eles são
// úteis de verdade. Apagar tudo trocaria um defeito por outro, e o segundo
// atingiria quem só queria colar um endereço.
//
// Então o menu **fica onde edita e onde há texto escolhido**, e some no resto —
// que é exatamente onde o item «recarregar» mora.
//
// ---- e o teclado ----
//
// F5, Ctrl+R e ⌘R fazem a mesma coisa sem passar por menu nenhum, e são o
// caminho de quem tem o dedo treinado. Ficam bloqueados pelo mesmo motivo.

/** Se este alvo é um lugar onde o menu do sistema serve para alguma coisa. */
function editavel(alvo) {
  if (!alvo || !alvo.closest) return false;
  return Boolean(alvo.closest("input, textarea, [contenteditable='true']"));
}

window.addEventListener("contextmenu", (evento) => {
  if (editavel(evento.target)) return;
  // Texto escolhido com o mouse: o menu é como se copia sem saber o atalho.
  const escolha = window.getSelection();
  if (escolha && !escolha.isCollapsed && String(escolha).trim() !== "") return;
  evento.preventDefault();
});

window.addEventListener(
  "keydown",
  (evento) => {
    const recarrega =
      evento.key === "F5" ||
      ((evento.ctrlKey || evento.metaKey) && (evento.key === "r" || evento.key === "R"));
    if (recarrega) evento.preventDefault();
  },
  // Fase de captura, para chegar antes de qualquer tela que também escute
  // teclado. Um `preventDefault` tardio não impede o navegador de recarregar.
  true,
);

// ------------------------------------------------- a barra da janela
//
// Ela substitui a barra de título do sistema (comp da 0.9.0). O que ela faz
// aqui é pouco e é tudo: descobrir em que sistema está, mover os controles de
// acordo, e ligar os três botões à janela.
//
// **Por que a plataforma vem do Rust e não do `navigator`.** Porque o que se
// quer saber não é qual motor desenha, é qual convenção de janela vale — e o
// `userAgent` de um webview responde a primeira. O comando `plataforma` é o
// mesmo `cfg` que decidiu tirar a decoração, então os dois não podem discordar.

/** Põe na barra a plataforma, que é o que o CSS lê para arrumá-la. */
async function arrumarBarraDaJanela() {
  try {
    const onde = await invoke("plataforma");
    $("barra-janela").dataset.plataforma = onde;
  } catch (falha) {
    // Sem resposta, a barra fica na forma do Windows — os três controles
    // desenhados. É o lado seguro: num Mac eles aparecem duplicados e feios;
    // no Windows, a ausência deles é uma janela que não fecha.
    console.warn("plataforma:", falha);
    $("barra-janela").dataset.plataforma = "windows";
  }
}

arrumarBarraDaJanela();

// O relógio da barra. Local e não do servidor — é a hora de quem está olhando.
setInterval(() => {
  $("barra-relogio").textContent = new Date().toLocaleTimeString();
}, 1000);

/**
 * Liga os três controles à janela desta casca.
 *
 * `getCurrentWindow` do Tauri, e não um comando nosso: minimizar, maximizar e
 * fechar são da janela e não do produto, e escrever três comandos no `main.rs`
 * seria três lugares nossos para um verbo que já existe pronto.
 */
function ligarControlesDaJanela() {
  const janela = window.__TAURI__?.window?.getCurrentWindow?.();
  if (!janela) {
    // Fora do Tauri — um navegador aberto no `index.html` para olhar o
    // desenho. Os botões ficam ali sem fazer nada, que é melhor que rebentar
    // o resto do arquivo.
    console.warn("sem janela do Tauri; os controles da barra não farão nada");
    return;
  }
  $("janela-minimizar").addEventListener("click", () => {
    janela.minimize().catch((falha) => console.warn("minimizar:", falha));
  });
  $("janela-maximizar").addEventListener("click", () => {
    janela.toggleMaximize().catch((falha) => console.warn("maximizar:", falha));
  });
  $("janela-fechar").addEventListener("click", () => {
    janela.close().catch((falha) => console.warn("fechar:", falha));
  });
}

// ------------------------------------------------------------------------ MODs

/**
 * Carrega os MODs que o servidor desta janela exige.
 *
 * ADR 0045. Um MOD roda com acesso à janela inteira, por decisão: as regras do
 * produto base — palheta congelada, movimento diagnóstico, os quatro guardas do
 * vermelho — protegem o produto e **não** alcançam MOD. A defesa é o repositório
 * público obrigatório e a revisão de código de cada versão publicada, e ela não
 * mora aqui.
 *
 * Chamado no fim do arranque, depois de `ligarControlesDaJanela`, de propósito:
 * um MOD que rodasse antes de a página existir não acharia o que veio mexer, e
 * falharia de um jeito que parece defeito do MOD sem ser.
 */
const pedidosDeMod = new Map();
let proximoPedidoDeMod = 0;

/**
 * Quantos pedaços uma mídia do servidor pode pedir antes de o produto desistir.
 *
 * O teto por arquivo é um mega e cada resposta atravessa em partes de 10 KiB,
 * então cento e vinte e oito voltas cobrem o maior arquivo que o produto
 * aceita, com folga. Sem teto, um servidor que devolvesse `proximo` para sempre
 * faria a janela pedir para sempre — e o teto do arquivo não alcançaria, porque
 * ele só é conferido no fim.
 */
const PEDACOS_DE_MIDIA = 256;
const TETO_DE_MIDIA_BASE64 = 4 * Math.ceil(10 * 1024 * 1024 / 3) + 128;

/**
 * Escreve no `seele.log` desta máquina, pelo processo nativo que hospeda esta
 * janela (`registrar_da_janela`, no `main.rs`).
 *
 * **A janela não tinha como.** Todo o caminho de um pedido de MOD é observável
 * no Rust — o executor, a bomba, a ponte, o servidor —, e o pedaço que roda
 * aqui era um vão silencioso no meio dele. Um defeito que morasse nesse vão não
 * deixava rastro nenhum, e foi exatamente onde uma medição parou.
 *
 * Não vai para a tela. Quem lê é quem investiga esta máquina pelo `seele.log`
 * dela, e não a pessoa no meio do que está fazendo: ela não tem o que fazer
 * com a frase. As linhas de MOD são procuradas por quem hospeda a sala que os
 * roda, ou por quem escreve o MOD. Desde o lote W2 da F5 há também uma que não
 * é de MOD: a recusa de uma tentativa de entrada que outra já substituiu
 * (`conectar`, em `tela-boot.js`), que a tela cala. Essa é lida por quem
 * investiga uma entrada nesta máquina — quem usa, ou quem a ajuda com o
 * registro dela.
 */
function registrarNoAnfitriao(onde, o_que, nivel = "aviso", modId = null) {
  // Nunca lança e nunca espera: um registro que derruba o caminho que ele
  // observa é pior que registro nenhum.
  //
  // `modId` é o MOD de quem a frase fala, quando é de um: o Rust o escreve
  // como `mod_id=`, o mesmo campo das linhas dele, e uma busca só acha as duas
  // metades.
  //
  // **Sem substituto UTF-16 solto.** O `JSON.stringify` do `invoke` o escreve
  // `\ud800`, o `serde_json` recusa a cadeia ao ler uma `String`, e o `.catch`
  // abaixo engole a recusa: a linha inteira sumia do `seele.log` por meio
  // caractere de um nome que um MOD escolheu. Com a flag `u`, a classe só casa
  // o substituto solto, e um par — um caractere de verdade — fica como está.
  // Não `toWellFormed()`: ele exige o Safari 16.4, e este app declara o macOS
  // 11. `modId` só quando há um: `bem(null)` daria o texto «null», e o Rust
  // escreveria `mod_id=null`.
  const bem = (texto) => String(texto).replace(/[\uD800-\uDFFF]/gu, "\uFFFD");
  try {
    invoke("registrar_da_janela", {
      nivel,
      onde: bem(onde),
      oQue: bem(o_que),
      modId: modId == null ? null : bem(modId),
    }).catch(() => {});
  } catch {
    /* sem ponte, sem registro — e o caminho segue */
  }
}

// --------------------------------------------------- o que ninguém pegou
//
// **Uma promise recusada sem `catch` some calada**, e um erro solto também. O
// botão vermelho não fechava o app: o `destroy()` da janela era recusado pela
// ACL do Tauri, a recusa caía numa promise que ninguém olhava, e nada chegava
// ao `seele.log` (achado da F7). Os dois ouvintes abaixo levam o motivo e a
// pilha ao registro, com `onde=sem-dono`. A tela não muda: é registro, e não
// aviso à pessoa. O console do navegador segue dizendo o que já dizia, porque
// nenhum deles chama `preventDefault`.
//
// **Com teto.** No Rust, a linha da janela sem MOD gasta do balde do catálogo,
// o mesmo dos outros avisos da janela, e um laço que recusa a cada volta
// calaria todos eles. Passam `SEM_DONO.porMinuto` linhas por minuto; as
// seguintes são contadas, e a conta é dita numa linha só quando o minuto
// acaba.
//
// Só pega o que acontece depois deste arquivo: o que estoura na carga de um
// script anterior a ele (`ponte-web.js`, os `mods-*.js`) já foi notificado.
// O roteiro é `tools/roteiros/recusa-sem-dono.js`.

const SEM_DONO = Object.freeze({ porMinuto: 10, minuto: 60_000, quadrosDaPilha: 6 });

/** O minuto corrente do teto: quando começou, quantas disse e quantas segurou. */
const minutoSemDono = { desde: 0, ditas: 0, seguradas: 0 };

/** O motivo numa linha: o nome e a mensagem, e a pilha quando houver. */
function motivoSemDono(motivo) {
  if (motivo && typeof motivo === "object" && typeof motivo.stack === "string") {
    const cabeca = `${motivo.name ?? "Error"}: ${motivo.message ?? ""}`;
    // Só os quadros: `at …` no V8, `função@lugar` no WebKit. O V8 repete a
    // cabeça no alto da pilha, e o WebKit não.
    const quadros = motivo.stack
      .split("\n")
      .map((linha) => linha.trim())
      .filter((linha) => linha.startsWith("at ") || linha.includes("@"))
      .slice(0, SEM_DONO.quadrosDaPilha);
    return quadros.length > 0 ? `${cabeca} — pilha: ${quadros.join(" ← ")}` : cabeca;
  }
  if (typeof motivo === "string") return motivo;
  try {
    return JSON.stringify(motivo) ?? String(motivo);
  } catch {
    return String(motivo);
  }
}

function registrarSemDono(oQue, motivo) {
  // Nunca lança: um estouro aqui seria mais um para este mesmo ouvinte.
  try {
    const agora = Date.now();
    if (agora - minutoSemDono.desde >= SEM_DONO.minuto) {
      minutoSemDono.desde = agora;
      minutoSemDono.ditas = 0;
    }
    if (minutoSemDono.ditas >= SEM_DONO.porMinuto) {
      minutoSemDono.seguradas += 1;
      if (minutoSemDono.seguradas === 1) {
        setTimeout(dizerAsSeguradasSemDono, minutoSemDono.desde + SEM_DONO.minuto - agora);
      }
      return;
    }
    minutoSemDono.ditas += 1;
    registrarNoAnfitriao("sem-dono", `${oQue}: ${motivoSemDono(motivo)}`, "erro");
  } catch {
    /* sem registro, e o caminho segue */
  }
}

function dizerAsSeguradasSemDono() {
  const { seguradas } = minutoSemDono;
  minutoSemDono.seguradas = 0;
  if (seguradas === 0) return;
  registrarNoAnfitriao(
    "sem-dono",
    `${seguradas} outras seguradas pelo teto de ${SEM_DONO.porMinuto} por minuto`,
    "erro",
  );
}

window.addEventListener("unhandledrejection", (evento) =>
  registrarSemDono("promise recusada sem catch", evento.reason),
);

window.addEventListener("error", (evento) => {
  // Só os erros de script: o de um recurso que não carregou não sobe até a
  // janela. O solto que não é um erro não tem pilha, e vai com o lugar.
  const { error: erro, message, filename, lineno, colno } = evento;
  const comPilha = erro && typeof erro === "object" && typeof erro.stack === "string";
  registrarSemDono(
    "erro solto",
    comPilha ? erro : `${motivoSemDono(erro ?? message)} (${filename}:${lineno}:${colno})`,
  );
});

// ------------------------------------------------------- a geração da sessão
//
// **Qual execução de sessão é esta** — etapa E2 do contrato de API própria.
//
// O Rust é o dono do número: ele sobe a cada tentativa de conexão e a cada
// desmontagem, e nunca desce. A janela guarda uma cópia e a devolve em todo
// comando de MOD, e o Rust recusa a que não for a de pé.
//
// # Por que a janela precisa dela, se o Rust já confere
//
// Porque a maior parte do trabalho que sobra de uma sessão nunca chega ao Rust:
// é um `await` que volta, um worker que termina de subir, um desenho que ia
// para uma região. O número é o que permite a cada um desses perguntar «isto
// ainda é da minha sessão?» antes de tocar em qualquer coisa — que é o que o
// §5 do contrato chama de admitir efeito.
//
// Zero é «nenhuma sessão», e nada é admitido em nome dele.
let geracaoDaSessao = 0;

/** A janela soube de uma sessão nova. */
function entrarNaGeracao(numero) {
  const anterior = geracaoDaSessao;
  geracaoDaSessao = Number(numero) || 0;
  if (geracaoDaSessao && geracaoDaSessao !== anterior) queueMicrotask(pedirCargaDosMods);
  // A faixa dos túneis relê o que está de pé nesta sessão.
  if (geracaoDaSessao && geracaoDaSessao !== anterior) globalThis.dispatchEvent(new CustomEvent("seele-tuneis-reler"));
}

/** Esta geração ainda é a de pé? */
function daGeracaoDePe(numero) {
  return numero !== 0 && numero === geracaoDaSessao;
}

// O aviso da metade de servidor de um MOD, pelo mesmo canal de eventos da
// resposta de um pedido (rascunho da API 6, §7.3).
const ouvirAvisoDeMod = listen("seele://event", ({ payload }) => {
  if (payload?.ModAviso) entregarOAvisoDoMod(payload.ModAviso);
});

const ouvirMod = listen("seele://event", ({ payload }) => {
  const reply = payload?.ModReply;
  if (!reply) return;
  const pending = pedidosDeMod.get(reply.request);
  if (!pending || reply.total > 128 || reply.part >= reply.total) return;
  // **O número do pedido não basta para identificar o pedido.** Ele é um
  // contador desta janela, e ele não reinicia — mas a fila é esvaziada a cada
  // saída, e uma resposta atrasada da sessão anterior pode chegar depois de a
  // seguinte ter começado a numerar. Sem esta linha, ela seria entregue a quem
  // ocupou o número.
  if (!daGeracaoDePe(pending.geracao)) return;
  pending.parts[reply.part] = reply.payload;
  if (pending.parts.filter(v => v !== undefined).length === reply.total) {
    clearTimeout(pending.timer); pedidosDeMod.delete(reply.request);
    try { pending.resolve(JSON.parse(pending.parts.join(""))); }
    catch { pending.reject(new Error("invalid-response")); }
  }
});
/**
 * Leva um pedido de MOD ao servidor e devolve a resposta.
 *
 * **Deixou de ser um global** — ADR 0049. Enquanto o MOD rodava na página,
 * `globalThis.SeeleMods` era a API dele; congelar o objeto congelava aquele
 * objeto, e não os caminhos por onde se chega ao mesmo lugar. Agora o MOD está
 * num worker e não alcança nada daqui: ele **pede**, e quem decide o que
 * responder é esta função.
 *
 * O teto de oito pedidos em voo e o de 12 KiB continuam, e agora existem em
 * dois lugares de propósito: o prelúdio recusa cedo, para o MOD receber o erro
 * onde ele o escreveu, e aqui recusa de novo, porque um prelúdio é código que
 * roda dentro do worker e um worker é de quem escreveu o MOD.
 */
let filaDePedidosDeMod = Promise.resolve();
let pedidosDeModNaFila = 0;

async function aguardarVezDePedidoDeMod(geracao) {
  if (pedidosDeModNaFila >= 128) throw recusaAoMod("too-many-requests");
  pedidosDeModNaFila += 1;
  const vez = filaDePedidosDeMod.then(async () => {
    if (!daGeracaoDePe(geracao)) throw new Error("disconnected");
    await new Promise(resolve => setTimeout(resolve, 125));
  });
  filaDePedidosDeMod = vez.catch(() => {});
  try { await vez; } finally { pedidosDeModNaFila -= 1; }
}

/**
 * Uma recusa de pedido de MOD, dita a quem hospeda antes de ser lançada.
 *
 * O formato de toda recusa de MOD que a janela registra — o id na frente da
 * frase, `"aviso"`, e o id em campo próprio, que o Rust escreve como
 * `mod_id=` —, o mesmo de `anotarRecusa`. Num lugar só: escrito à mão nas
 * quatro recusas de `pedirAoServidor`, um id que escorregasse de posição numa
 * delas tirava a linha da busca por ele no `seele.log`.
 * `toda_recusa_de_mod_que_a_janela_registra_leva_o_id_em_campo_proprio`, em
 * `tests/frontend.rs`, confere este e que `pedirAoServidor` o chama.
 */
function dizerRecusaDoPedido(id, oQue) {
  registrarNoAnfitriao("pedido-de-mod", `${id}: ${oQue}`, "aviso", id);
}

/**
 * `acao`, quando vem, é o nome de uma ação declarada (API 7, capacidade
 * `acoes`): o pedido sai como `AcaoDeMod`, e quem confere a ação e a
 * permissão é o servidor — esta janela só repassa, e a recusa volta como a
 * resposta, `{ ok: false, recusa }`. Sem ela, é o `ModRequest` de sempre.
 */
async function pedirAoServidor(id, canal, valor, acao) {
  const geracaoDoPedido = geracaoDaSessao;
  await ouvirMod;
  await aguardarVezDePedidoDeMod(geracaoDoPedido);
  if (!daGeracaoDePe(geracaoDoPedido)) throw new Error("disconnected");
  // A geração é lida **antes** do `await` do `invoke` e conferida depois: entre
  // as duas coisas a sessão pode ter acabado.
  const geracao = geracaoDaSessao;
  // **Cada recusa é dita antes de ser lançada.** Um `throw` daqui vira, lá
  // dentro, um `catch` do MOD ou uma promessa que ninguém pega — e em nenhum
  // dos dois casos quem hospeda fica sabendo qual das três portas fechou.
  if (!daGeracaoDePe(geracao)) {
    dizerRecusaDoPedido(id, `geração ${geracao} não é a de pé`);
    throw new Error("disconnected");
  }
  if (pedidosDeMod.size >= 8) {
    dizerRecusaDoPedido(id, "oito pedidos em voo, este não cabe");
    throw recusaAoMod("too-many-requests");
  }
  const request = ++proximoPedidoDeMod;
  const payload = JSON.stringify(valor);
  // O nome da ação viaja na mesma mensagem, e conta no mesmo teto.
  const tamanho = new TextEncoder().encode(payload + (acao ?? "")).length;
  if (tamanho > 12 * 1024) {
    dizerRecusaDoPedido(id, `carga de ${payload.length} caracteres não cabe`);
    // O mesmo nome e os mesmos campos da recusa do prelúdio.
    throw recusaAoMod("mensagem-grande", "request-too-large", { tamanho, teto: 12 * 1024 });
  }
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pedidosDeMod.delete(request);
      dizerRecusaDoPedido(id, `pedido ${request} venceu o prazo sem resposta`);
      reject(new Error("timeout"));
    }, 15000);
    pedidosDeMod.set(request, { resolve, reject, timer, parts: [], geracao });
    const pedido = { geracao, request, id, channel: canal, payload };
    if (typeof acao === "string") pedido.acao = acao;
    invoke("mod_request", pedido).catch(error => {
      clearTimeout(timer); pedidosDeMod.delete(request); reject(error);
    });
  });
}
/**
 * Põe um MOD de pé no executor do produto.
 *
 * O código vem pela ponte, e não por uma URL: a conferência de hash acontece
 * onde ela já mora — no Rust — e o que chega aqui é texto que já passou por ela.
 *
 * **Um executor, e só um.** O Worker de `blob:` que o ADR 0049 usou como
 * primeiro desenho foi reprovado por medição: ele herda a origem de quem o
 * criou, e com ela `indexedDB` e `caches` do produto — o que um MOD gravou lá
 * sobreviveu ao encerramento do aplicativo e reapareceu na entrada seguinte.
 * `terminate()` mata o contexto e não toca no armazenamento da origem.
 *
 * O QuickJS nativo não tem nada disso para herdar: o contexto não tem ambiente,
 * e a ausência não é uma jaula construída com cuidado — é o que um contexto de
 * QuickJS **é**. Ele deixou de ser configuração de bancada e passou a ser o
 * caminho normal; manter o outro como reserva seria manter, como reserva,
 * exatamente o que a medição reprovou.
 */
async function montarOMod(mod) {
  // **A geração é lida antes do `await` e conferida depois** — etapa E2.
  //
  // Antes, a conferência era `modsCarregados.has(mod.id)`, e o roteiro nomeia
  // por que ela não basta: «presença de um ID no Map não identifica uma
  // geração». Sair e entrar de novo no mesmo servidor repõe o mesmo
  // identificador no mesmo mapa — e a montagem atrasada da visita anterior
  // encontrava a chave dela lá, achava que ainda era a sua, e subia um worker
  // em cima da sessão nova.
  const geracao = geracaoDaSessao;
  const codigo = await invoke("codigo_do_mod", {
    geracao,
    id: mod.id,
    hash: mod.hash,
  });
  if (!daGeracaoDePe(geracao) || !modsCarregados.has(mod.id)) return;

  const executor = executorDoMod(mod.id, geracao, mod.hash);

  // A instância é a dona de tudo o que este MOD criar — §4.2 do contrato. A
  // geração viaja com ela: quem atende as mensagens precisa saber de que sessão
  // ela é, e não de quem tem o identificador agora.
  const instancia = new InstanciaDeMod(mod.id, mod.hash, geracao, executor);
  // A API do pacote, para quem fala com o MOD fora de um pedido dele — os
  // eventos da tela e o aviso do servidor — saber o que ela tem.
  instancia.api = Number(mod.api) || 0;

  // **Guardada e ativa antes de o executor subir**, e a ordem custou uma
  // medição para ser descoberta.
  //
  // O MOD começa a falar no instante em que o código dele roda. Guardando
  // depois, as primeiras mensagens chegavam a `atenderOMod` antes de a
  // instância estar no mapa — `meu()` respondia falso e elas eram descartadas
  // em silêncio. Com o Worker isso passava despercebido porque a ordem das
  // microtarefas escondia a corrida; com o executor nativo, que é outra
  // thread, o MOD ficava mudo e nada dizia por quê.
  //
  // Ativa antes de rodar não abre janela nenhuma: nada pode produzir efeito
  // antes de o executor começar, e `encerrar` alcança a instância de qualquer
  // estado.
  instancia.estado = ESTADOS_DE_MOD.ativa;
  modsCarregados.set(mod.id, instancia);
  // Os túneis de jogo saem com a instância (desligado, sessão nova, saída).
  ligarOFechoDosTuneis(mod, instancia);

  await executor.iniciar(
    codigo,
    (mensagem) => atenderOMod(mod, instancia, mensagem),
    // **Um MOD que quebra não leva a janela junto** — ADR 0045, «falha
    // isolada». Fora do contexto da janela isso deixou de depender de cuidado.
    (erro) => {
      if (!instancia.admite(geracaoDaSessao)) return;
      console.error(`MOD ${mod.id}: erro`, erro);
      // **Falhar ao subir é diferente de falhar rodando.** A validação nativa
      // de 20/09/2026 encontrou a gestão dizendo «o código não carregou» sobre
      // um MOD que tinha carregado, desenhado a região dele e só então
      // recusado uma mensagem grande demais. A frase mandava reconectar para
      // resolver um problema que reconectar não resolve.
      anotarEstadoDoMod(
        mod.id,
        instancia.subiu ? "falhou-rodando" : "nao-carregou",
        erro ?? "",
      );
    },
  );

  // E se a sessão acabou durante a subida, a instância sai — já guardada, já
  // alcançável, e por isso sem deixar runtime nenhum órfão.
  if (!daGeracaoDePe(geracao)) {
    modsCarregados.delete(mod.id);
    instancia.encerrar().catch(() => {});
    return;
  }
  // **O tema do servidor que chegou antes da janela** (tarefa 17f): o código
  // do MOD já rodou, os ouvintes dele estão de pé, e ele sabe do desfecho.
  entregarODesfechoDoTema(mod.id);
  // **`carregado` diz que os bytes executaram, e só isso.** Se o MOD estourou
  // dentro da própria inicialização, o worker subiu do mesmo jeito — quem sabe
  // disso é ele, e prometer o contrário seria inventar.
  // A partir daqui, uma falha é de uma volta e não da subida — ver `aoFalhar`.
  instancia.subiu = true;
  anotarEstadoDoMod(mod.id, "carregado");
}

/**
 * A mídia de alguma montagem de MOD mudou de estado.
 *
 * Um evento na janela, e não uma chamada: quem escuta é a gestão de MODs
 * («quem pinta cada lugar»), que carrega depois deste arquivo e só redesenha
 * quando está à vista. **Um aviso por volta**, por mais mídias que mudem nela:
 * vinte retratos chegando juntos são um redesenho, e não vinte.
 */
let midiaMudouAgendada = false;
function avisarQueAMidiaMudou() {
  if (midiaMudouAgendada) return;
  midiaMudouAgendada = true;
  queueMicrotask(() => {
    midiaMudouAgendada = false;
    globalThis.dispatchEvent(new CustomEvent("seele-mods-midia"));
  });
}

/**
 * Quem a região chama, e o que ela tem direito de fazer.
 *
 * As três perguntas do §5 do contrato numa função só: esta instância ainda é a
 * deste MOD, ela está ativa, e a geração dela é a de pé. Tudo o que a região
 * faz para fora — falar com o MOD, pedir um arquivo — passa por aqui.
 */
function donoDaRegiao(mod, instancia) {
  const meu = () =>
    modsCarregados.get(mod.id) === instancia && instancia.admite(geracaoDaSessao);
  return {
    instancia,
    geracao: instancia.geracao,
    podeFalar: meu,
    /** A recusa como o MOD a recebe, ou `null` até a API 5 (`recusaParaOMod`). */
    recusaParaOMod: (falha) => recusaParaOMod(mod, falha),
    /**
     * O bilhete de gesto de um clique em botão, ou `null`: só o MOD com o poder
     * `porta` o recebe, e o evento dos outros sai como sempre saiu.
     */
    // O bilhete de gesto: do túnel e do `salvar` (poder `porta`), e do
    // importador, que reabre uma janela recusada só com um clique.
    emitirGesto: () => (temOPoderPorta(mod) || temOPoderImportar(mod) ? emitirGesto(instancia) : null),
    // Uma superfície deste MOD fechou: a prévia do tema que era dela sai (17g).
    aoFecharASuperficie: (chave) => aoFecharASuperficieDaPrevia(mod.id, chave),
    // A API do pacote: as superfícies que ele tem dependem dela — a `folha` na
    // 6, o `painel` até a 5 (rascunho da API 6, §5; tarefa 7, Step 4).
    api: Number(mod.api) || 0,
    // A imagem que uma pessoa já tem, para a citação `daPessoa` (Step 4b).
    imagemDaPessoa: (qual, pessoaId, opcoes) => imagemCitada(qual, pessoaId, opcoes),
    // A pessoa que uma citação nomeia (`pessoa`) está na sessão? (D-api-9)
    estaNaSessao: (pessoaId) => pessoaEstaNaSessao(pessoaId),
    /**
     * Um evento da janela para o MOD.
     *
     * **Sem resposta e sem espera.** Um evento não é um pedido: quem aperta
     * uma tecla não fica esperando o MOD dizer que recebeu, e uma fila cheia
     * não pode travar a digitação. O que a fila recusar é contado e dito uma
     * vez, em vez de virar silêncio.
     */
    falar: (dados) => {
      if (!meu()) return;
      Promise.resolve(instancia.executor.entregar({ tipo: "evento", ...dados })).catch((falha) => {
        // Já saiu? Então a recusa é o desfecho certo, e não um defeito.
        if (!meu()) return;
        anotarEstadoDoMod(mod.id, "carregado", `evento recusado: ${falha?.message ?? falha}`);
      });
    },
    /**
     * Uma recusa que o MOD não vê inteira, dita a quem hospeda.
     *
     * **Além do evento, e não no lugar dele.** O evento diz ao MOD «recusada»
     * ou «falhou»; esta linha diz no `seele.log` **por quê**, com o id do MOD
     * num campo próprio — o mesmo `mod_id=` das linhas do Rust.
     *
     * Só enquanto a instância é a deste MOD e a sessão é a de pé: depois da
     * saída, uma mídia que não montou é o desfecho certo, e não um defeito.
     */
    anotarRecusa: (oQue) => {
      if (!meu()) return;
      registrarNoAnfitriao("recusa-de-mod", `${mod.id}: ${oQue}`, "aviso", mod.id);
    },
    /**
     * Mídia que a **metade de servidor deste MOD** guarda.
     *
     * A da região com `fonte` vem do pacote; esta vem do servidor — a cena de
     * um tabuleiro, o retrato de um perfil. Quem pede é a janela, com o `id`
     * deste MOD, e os bytes vão direto do servidor para o Rust: uma imagem não
     * cabe numa declaração de região, e o MOD não precisa carregá-la na fila
     * dele para mostrá-la.
     */
    // `uso` nomeia o lugar em que a imagem vai aparecer (`"capa"`), e o Rust a
    // reduz a ele e diz quanto ela pesa decodificada (tarefa 6, Step 5).
    carregarMidiaDoServidor: async (canal, pedido, campo, uso) => {
      const geracao = geracaoDaSessao;
      if (!meu()) throw new Error("disconnected");
      if (pedido?.transporte === "volume") {
        const midia = await invoke("ler_imagem_mod", { geracao, id: mod.id, channel: canal, payload: JSON.stringify(pedido), uso });
        if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
        return midia;
      }
      // **A continuação é opaca.** Uma imagem grande não cabe numa resposta só,
      // e o servidor do MOD diz como pedir o resto devolvendo um `proximo` que
      // o produto **não interpreta**: ele apenas o junta ao pedido seguinte.
      //
      // Interpretá-lo seria o produto conhecer a forma de um MOD — e a forma
      // muda por MOD. Esta foi escrita olhando dois deles pedirem paginação de
      // jeitos diferentes, e é a única que serve para os dois sem preferir um.
      let pedidoAtual = pedido;
      let base64 = "";
      for (let voltas = 0; voltas < PEDACOS_DE_MIDIA; voltas += 1) {
        const resposta = await pedirAoServidor(mod.id, canal, pedidoAtual);
        if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
        const pedaco = resposta?.[campo];
        if (typeof pedaco !== "string" || !pedaco) {
          // Dito pelo nome: um MOD cuja operação devolveu outra coisa precisa
          // saber **o quê**, e não «a mídia não carregou».
          throw new Error(`a resposta do servidor não traz «${campo}»`);
        }
        if (base64.length + pedaco.length > TETO_DE_MIDIA_BASE64) {
          throw new Error("A imagem excede 10 MB.");
        }
        base64 += pedaco;
        if (!resposta.proximo || typeof resposta.proximo !== "object") break;
        if (voltas === PEDACOS_DE_MIDIA - 1) throw new Error("Envio de imagem incompleto.");
        pedidoAtual = { ...pedido, ...resposta.proximo };
      }
      const midia = await invoke("midia_em_bytes", { geracao, id: mod.id, base64, uso });
      if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
      return midia;
    },
    /**
     * Abre o seletor do sistema e devolve o que a pessoa escolheu.
     *
     * O caminho no disco **não atravessa**: o que volta é um identificador, o
     * tipo que os bytes provaram ser e o tamanho. Os bytes ficam no Rust e
     * saem em pedaços por `pedacoDoArquivo`.
     */
    /**
     * O seletor do sistema, com o que o MOD declarou sobre o que ele quer.
     *
     * **`pedido` não é uma fronteira**, e o nome dele diz isso: o título e o
     * filtro de extensões orientam quem escolhe, e o teto recusa antes de ler.
     * O que prova o tipo continuam sendo os bytes, do lado do Rust. Quem olhou
     * a auditoria de 20/09/2026 viu um seletor de avatar que dizia «Escolha um
     * arquivo para este MOD» e listava JSONs como escolhíveis; isto é o
     * conserto dessa parte.
     */
    /**
     * Abre um endereço que o MOD nomeou, **fora desta janela**.
     *
     * O mesmo caminho do link de uma mensagem: `abrir_no_navegador`, que é o
     * navegador do sistema. Não é navegação desta WebView — navegar aqui
     * levaria a conversa embora —, e não é `fetch`: o MOD não busca bytes na
     * rede de ninguém pela janela de quem está conversando.
     *
     * Só `http` e `https`. Um `file:`, um `javascript:` ou um esquema de
     * aplicativo qualquer entregariam a esta máquina uma ação que ninguém
     * reviu, e o MOD saberia disso pelo evento em vez de descobrir no silêncio.
     */
    abrirEndereco: (url, chave) => {
      let destino = null;
      try {
        destino = new URL(String(url ?? ""));
      } catch {
        destino = null;
      }
      // Pelo `falar` deste mesmo dono, e não por um caminho paralelo: ele é
      // quem confere a instância e a geração antes de entregar o evento.
      const dizer = (extra) => donoDaRegiao(mod, instancia).falar({ nome: "link", chave, ...extra });
      if (!destino || (destino.protocol !== "http:" && destino.protocol !== "https:")) {
        dizer({ aberto: false, porque: "endereco-nao-serve" });
        return;
      }
      invoke("abrir_no_navegador", { url: destino.href })
        .then(() => dizer({ aberto: true }))
        .catch((falha) => dizer({ aberto: false, porque: String(falha?.message ?? falha) }));
    },
    escolherArquivo: async (pedido = {}) => {
      const geracao = geracaoDaSessao;
      if (!meu()) throw new Error("disconnected");
      const escolhido = await invoke("escolher_para_o_mod", {
        geracao,
        id: mod.id,
        finalidade: typeof pedido.finalidade === "string" ? pedido.finalidade : "",
        papeis: Array.isArray(pedido.papeis) ? pedido.papeis : [],
        extensoes: Array.isArray(pedido.extensoes) ? pedido.extensoes : [],
        limiteDeBytes: Number(pedido.limiteDeBytes) || 0,
      });
      // Depois do `await`: a pessoa pode ter demorado a escolher, e entregar
      // um arquivo a uma sessão que acabou é admitir efeito dela.
      if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
      return escolhido;
    },
    /** Um pedaço de um arquivo escolhido, em base64. */
    pedacoDoArquivo: async (arquivo, inicio) => {
      const geracao = geracaoDaSessao;
      if (!meu()) throw new Error("disconnected");
      const pedaco = await invoke("pedaco_do_escolhido", {
        geracao,
        id: mod.id,
        arquivo,
        inicio,
      });
      if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
      return pedaco;
    },
    /** Solta um arquivo escolhido, a pedido de quem o pediu. */
    soltarArquivo: (arquivo) => {
      const geracao = geracaoDaSessao;
      if (!meu()) return Promise.resolve();
      return invoke("soltar_escolhido", { geracao, id: mod.id, arquivo }).catch(() => {});
    },
    /**
     * Um arquivo que o manifesto deste MOD declarou.
     *
     * `uso` nomeia o lugar em que a imagem vai aparecer (`"fundo"`), como em
     * `carregarMidiaDoServidor`, e o Rust a reduz a ele; sem uso, ao teto
     * geral da mídia de MOD. A imagem do pacote ia à janela do tamanho que o
     * MOD a trouxe (a varredura do incidente da capa em 4K, 11/11/2026).
     */
    carregarMidia: async (caminho, uso) => {
      const geracao = geracaoDaSessao;
      if (!meu()) throw new Error("disconnected");
      const midia = await invoke("midia_do_mod", {
        geracao,
        id: mod.id,
        hash: mod.hash,
        caminho,
        uso,
      });
      // Depois do `await`: a sessão pode ter acabado enquanto os bytes vinham,
      // e montá-los seria tocar som de uma sessão que já não existe.
      if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
      return midia;
    },
    /**
     * Os bytes crus de um som que o manifesto deste MOD declarou.
     *
     * **Bytes, e não `data:`.** O `uri` de `carregarMidia` só serve para
     * imagem: a política desta janela não deixa um elemento de mídia tocar
     * `data:`, e ela não afrouxa. Estes bytes vão para `decodeAudioData`, que
     * não passa por `media-src` — ver `TocadorDeSomDeMod` em `mods-regiao.js`.
     *
     * `som_do_mod` confere o mesmo que `midia_do_mod` — o pacote pelo hash, o
     * hash deste MOD, o arquivo declarado, o teto — e recusa pelo nome o que
     * não é som. Os quatro argumentos são os de `carregarMidia`, pelo mesmo
     * motivo: a geração lida **antes** do `await` e conferida depois, porque
     * um som que chega depois de a sessão acabar não é entregue a ninguém. O
     * hash é o do pacote: na região, o do MOD carregado; numa contribuição,
     * o da instância que a registrou (`montarContribuicao`).
     *
     * **O som do pacote atravessa a ponte uma vez só, e por aqui.** Para um
     * som, `carregarMidia` devolve o papel e os bytes a contar, sem `uri`
     * (P49-7b).
     *
     * **O som que, decodificado, passa do teto do som é recusado antes**, no
     * Rust, por um piso tirado do cabeçalho (P49-7a): a rejeição chega como
     * `{ Recusado: { motivo: "som-grande-demais-decodificado: …" } }`, com os
     * números, e a região a diz como o teto, e não como falha de carga.
     */
    bytesDoSom: async (caminho) => {
      const geracao = geracaoDaSessao;
      if (!meu()) throw new Error("disconnected");
      const bytes = await invoke("som_do_mod", {
        geracao,
        id: mod.id,
        hash: mod.hash,
        caminho,
      });
      if (!daGeracaoDePe(geracao) || !meu()) throw new Error("disconnected");
      return bytes;
    },
    /**
     * A mídia de alguma montagem deste MOD mudou de estado.
     *
     * Só para o diagnóstico: sem este aviso, «quem pinta cada lugar» diria
     * «carregando» para sempre sobre uma imagem que já chegou.
     */
    midiaMudou: avisarQueAMidiaMudou,
  };
}

// ------------------------------------------ as superfícies e as contribuições

/**
 * As superfícies de cada instância de MOD — ADR 0052.
 *
 * Por instância e não por `id`: um MOD
 * recarregado dentro da mesma sessão não herda as janelas da instância
 * anterior. Uma página aberta pela instância de antes, montada de novo pela de
 * agora, seria a instância nova recebendo eventos de uma janela que ela não
 * abriu.
 */
const superficiesDosMods = new Map();

/** O registro de contribuições desta janela, um só. */
const contribuicoesDosMods = new RegistroDeContribuicoes();

/** Onde cada tipo de superfície mora na página. */
function palcosDeSuperficie() {
  return {
    paginas: $("palco-de-paginas"),
    paineis: $("palco-de-paineis"),
    camadas: $("palco-de-camadas"),
    avisos: $("avisos-de-mod"),
  };
}

/** As superfícies desta instância, criando o conjunto na primeira. */
function superficiesDoMod(mod, instancia) {
  let conjunto = superficiesDosMods.get(instancia);
  if (!conjunto) {
    conjunto = new SuperficiesDoMod(mod.id, donoDaRegiao(mod, instancia), palcosDeSuperficie());
    superficiesDosMods.set(instancia, conjunto);
    // Registrado **na criação**: um conjunto criado e não registrado é um
    // modal que a saída não fecha.
    instancia.registrar(`${mod.id}: as superfícies`, () => {
      superficiesDosMods.delete(instancia);
      conjunto.soltarTudo();
    });
  }
  return conjunto;
}

/**
 * Uma superfície pelo nome, ou o erro que diz qual foi pedida.
 *
 * Recusar com o nome é a regra do arquivo inteiro: um MOD que peça para montar
 * numa superfície que ele fechou precisa ler isso, e não ver a montagem sumir.
 */
function superficieDoMod(mod, instancia, chave) {
  const superficie = superficiesDoMod(mod, instancia).de(chave);
  // Pelo nome na 6 (`superficie-desconhecida`, com a chave); até a 5, a frase.
  if (!superficie) {
    throw recusaDaSuperficie("superficie-desconhecida", `a superfície «${chave}» não está de pé`,
      { superficie: String(chave ?? "").slice(0, 64) });
  }
  return superficie;
}

/**
 * Quem desenha o que a contribuição muda, quando o registro muda.
 *
 * A lista de pessoas, a coluna de canais e os avatares se atualizam.
 * Coalescido em `avisar`, uma vez por quadro.
 */
contribuicoesDosMods.aoMudar(() => {
  // Com os nós já recolocados, `redesenharAsPessoas` cala o som de quem saiu
  // da tela: ver `calarOsSonsQueSairamDaTela`. As entradas e os avatares, que
  // vêm depois, não tiram nó de MOD da tela.
  if (typeof redesenharAsPessoas === "function") redesenharAsPessoas();
  if (typeof redesenharAsEntradasDeMod === "function") redesenharAsEntradasDeMod();
  if (typeof redesenharAvatares === "function") redesenharAvatares();
  if (typeof redesenharCapas === "function") redesenharCapas();
});

/**
 * Avatar de servidor compartilhado por todas as aparições da mesma pessoa.
 * A origem vem do MOD; os bytes passam pela ponte de mídia do produto.
 * Uma contribuição carrega uma vez e perde o cache junto com a instância.
 *
 * O retrato guarda também **em que pé a carga está** — `situacao` e `motivo`
 * —, para «quem pinta cada lugar» dizer que o avatar de um MOD está
 * carregando, chegou ou foi recusado. A preferência que decide quem desenha é
 * `preferenciaConsultadaPara`, a mesma que a gestão de MODs lê.
 */
function avatarContribuido(pessoaId) {
  return imagemContribuida("pessoa.avatar", pessoaId)?.uri ?? null;
}

/**
 * **A capa de uma pessoa, contribuída por um MOD** (`pessoa.capa`; rascunho da
 * API 6, §4; tarefa 6). A mesma regra do avatar — a mesma carga, o mesmo
 * cache, a mesma preferência herdada de `pessoa.cartao` —, com o quadro
 * estático que o movimento reduzido usa.
 *
 * @returns {{ url: string, estatico: string|null } | null}
 */
function capaContribuida(pessoaId) {
  const estado = imagemContribuida("pessoa.capa", pessoaId);
  return estado?.uri ? { url: estado.uri, estatico: estado.estatico ?? null } : null;
}

/**
 * **O bolso das capas de um MOD, em bytes decodificados** (rascunho da API 6,
 * §4 e §12; tarefa 6, Step 5b): largura × altura × 4 × quadros, como o Rust os
 * conta depois de reduzir a capa ao lugar dela. 128 MiB é a partida — umas cem
 * capas paradas, ou uma animada inteira e umas quarenta paradas —, e a M3 mede.
 */
const LIMITES_DA_CAPA = Object.freeze({ bytesDecodificados: 128 * 1024 * 1024 });

/**
 * O que cada imagem de pessoa diz no `midia`, quem a redesenha, e o bolso dela:
 * o uso que ela nomeia ao Rust, o teto, e o que ela custa nele. **O avatar não
 * nomeia uso** e conta o arquivo; a capa é reduzida ao lugar dela e conta o
 * quadro decodificado. Bolsos separados: uma capa não gasta o dos avatares.
 */
const IMAGENS_DE_PESSOA = Object.freeze({
  "pessoa.avatar": {
    chave: "avatar",
    // Reduzido ao lugar em que aparece (`reducao::teto_do_uso`), como a capa.
    uso: "avatar",
    teto: () => LIMITES_DO_CARTAO.bytesDeMidia,
    custo: (midia) => midia.bytes,
    redesenhar: () => redesenharAvatares(),
  },
  "pessoa.capa": {
    chave: "capa",
    uso: "capa",
    teto: () => LIMITES_DA_CAPA.bytesDecodificados,
    custo: (midia) => midia.decodificados ?? midia.bytes,
    redesenhar: () => {
      if (typeof redesenharCapas === "function") redesenharCapas();
    },
  },
});

/**
 * **O primeiro quadro de uma imagem**, parado: o que a capa mostra com o
 * movimento reduzido (rascunho §4). `animation: none` não para um GIF; um
 * quadro desenhado num `canvas` para. `null` quando o `canvas` não pôde ser lido.
 */
function quadroEstatico(imagem) {
  try {
    const tela = document.createElement("canvas");
    tela.width = imagem.naturalWidth;
    tela.height = imagem.naturalHeight;
    tela.getContext("2d").drawImage(imagem, 0, 0);
    // Sem tipo escrito: o padrão do `canvas` é PNG, e o que sai daqui são os
    // pixels recodificados, e não bytes de alguém com um tipo juntado a eles.
    return tela.toDataURL();
  } catch {
    return null;
  }
}

/**
 * **A imagem de pessoa que um MOD contribui** — o avatar ou a capa —, com a
 * carga, o cache por contribuição e a troca do `atualizar`. Devolve o estado
 * da carga (`{ uri, estatico, situacao, … }`), ou `null` enquanto não há
 * contribuição ou ela ainda não começou.
 */
/**
 * **A imagem de uma pessoa, citada** por um cartão (`daPessoa`; rascunho da API
 * 6, §4; tarefa 6, Step 4b; o bloqueio A do PERFIS). A que a contribuição dela
 * já carregou, decodificou e contou no bolso — por isso `bytes: 0` aqui —, sem
 * pedido novo. `null` sem contribuição, ou quando ela não carregou. A capa,
 * com o movimento reduzido, é o quadro parado.
 *
 * @returns {Promise<{ papel: string, bytes: number, uri: string } | null>}
 */
function imagemCitada(qual, pessoaId, opcoes = {}) {
  const ponto = qual === "capa" ? "pessoa.capa" : qual === "avatar" ? "pessoa.avatar" : "";
  if (!ponto || pessoaId === "" || pessoaId == null) return Promise.resolve(null);
  // A primeira consulta começa a carga, quando há contribuição; a segunda
  // devolve o estado dela.
  const estado = imagemContribuida(ponto, pessoaId) ?? imagemContribuida(ponto, pessoaId);
  if (!estado) return Promise.resolve(null);
  const comoMidia = () => {
    // A capa parada: com o movimento reduzido, e onde quem cita pede (a lista;
    // `capa.onde.lista`). O avatar não tem quadro parado.
    const parada = ponto === "pessoa.capa" && (opcoes.parada === true || (typeof matchMedia === "function"
      && matchMedia("(prefers-reduced-motion: reduce)").matches));
    const uri = parada ? estado.estatico : estado.uri;
    return uri ? { papel: "imagem", bytes: 0, uri } : null;
  };
  if (estado.situacao !== "carregando") return Promise.resolve(comoMidia());
  return new Promise((resolve) => {
    (estado.aoTerminar ??= []).push(() => resolve(comoMidia()));
  });
}

function imagemContribuida(ponto, pessoaId) {
  const imagem = IMAGENS_DE_PESSOA[ponto];
  const preferido = typeof preferenciaConsultadaPara === "function"
    ? preferenciaConsultadaPara(ponto)
    : "";
  const contribuicao = contribuicoesDosMods.escolherSubstituicao(
    ponto, String(pessoaId), preferido,
  ).escolhida;
  if (!contribuicao) return null;
  const dono = donoDaRegiao({ id: contribuicao.mod }, contribuicao.instancia);
  if (!dono.podeFalar()) return null;
  if (contribuicao.retrato) return contribuicao.retrato;
  const novoRetrato = () => ({ uri: null, bytes: 0, cancelado: false, situacao: "carregando", motivo: "" });
  const estadoInicial = novoRetrato();
  contribuicao.retrato = estadoInicial;
  contribuicao.soltarMontagem = () => {
    for (const um of [contribuicao.retrato, contribuicao.retratoPendente]) {
      if (!um) continue;
      um.cancelado = true;
      um.uri = null;
      um.bytes = 0;
    }
    contribuicao.retrato = null;
    contribuicao.retratoPendente = null;
    avisarQueAMidiaMudou();
  };
  avisarQueAMidiaMudou();
  // **Aplicar fica fora da recusa** (`.then(aplicar, recusar)`): só a busca e
  // o `decode()` caem em `recusar`. Um redesenho que lança depois de o avatar
  // ter virado a imagem da pessoa não o diz «recusado» nem o tira da conta com
  // o `uri` ainda posto: o `.catch` do fim leva o tropeço ao `console` e ao
  // `seele.log`, pelo `dono.anotarRecusa`, e o estado fica o que a tela mostra
  // (ver `RegiaoDeMod#dizerTropecoDaMidia`, em `mods-regiao.js`).
  // **A carga de um retrato**, para o primeiro e para cada `atualizar`. Os
  // ganchos: `aoPronto` roda quando a imagem está decodificada, antes do
  // redesenho; `aoFalhar`, quando ela é recusada; e `substituindo` tira o
  // retrato que esta contribuição já mostra da conta do teto de mídia — ele
  // sai quando o novo entra.
  const carregar = (estado, ganchos = {}) => {
    const substituindo = ganchos.substituindo === true;
    const aplicar = (midia) => {
      if (!midia || estado.cancelado) return;
      if (!dono.podeFalar()) {
        estado.bytes = 0;
        return;
      }
      estado.uri = midia.uri;
      estado.estatico = midia.estatico ?? null;
      estado.situacao = "pronta";
      ganchos.aoPronto?.();
      for (const terminou of estado.aoTerminar?.splice(0) ?? []) terminou();
      avisarQueAMidiaMudou();
      imagem.redesenhar();
    };
    const recusar = (falha) => {
      // A reserva volta antes de qualquer pergunta: um avatar recusado não
      // ocupa o teto de quem vier depois, nem numa sessão que acabou.
      estado.bytes = 0;
      ganchos.aoFalhar?.();
      for (const terminou of estado.aoTerminar?.splice(0) ?? []) terminou();
      if (estado.cancelado || !dono.podeFalar()) return;
      const porque = motivoDaFalha(falha);
      estado.situacao = "recusada";
      estado.motivo = porque;
      avisarQueAMidiaMudou();
      // **Com o ponto e o alvo** (rascunho §7.1): o MOD diz a quem enviou que a
      // imagem não vai aparecer, e para isso precisa saber de quem ela era.
      dono.falar({
        nome: "midia", chave: imagem.chave, ponto, alvo: String(pessoaId), estado: "falhou", porque,
      });
      // **Dito a quem hospeda.** Era este o caminho do avatar do PERFIS em
      // 23/09: a janela sabia por que ele não aparecia e não contava a ninguém.
      dono.anotarRecusa(`${imagem.chave} da pessoa ${pessoaId} não montou — ${porque}`);
    };
    const fonte = contribuicao.conteudo.doServidor;
    // O avatar só mostra imagem: o som recusado pelo teto chega como o som que
    // era, e o «não é imagem» vem antes (`soImagem`, em `mods-regiao.js`).
    soImagem(dono.carregarMidiaDoServidor(
      Number(fonte.canal) || 0, fonte.pedido ?? {}, fonte.campo || "bytes", imagem.uso,
    ))
      .then((midia) => {
        if (estado.cancelado || !dono.podeFalar()) return;
        // O bolso deste ponto, nesta instância: os avatares somam os avatares,
        // e as capas, as capas.
        let ocupados = 0;
        for (const outra of contribuicoesDosMods.porHandle.values()) {
          if (substituindo && outra === contribuicao) continue;
          if (outra.instancia === contribuicao.instancia && outra.ponto === ponto) {
            ocupados += outra.retrato?.bytes ?? 0;
          }
        }
        const custo = midia?.papel === "imagem" ? imagem.custo(midia) : NaN;
        if (!Number.isFinite(custo) || custo < 0 || ocupados + custo > imagem.teto()) {
          throw new Error(`o ${imagem.chave} não é imagem ou excede o limite de mídia`);
        }
        // **Reservados antes do `decode()`** (pendência 51, item 7): a conta de
        // cima soma os `bytes` dos outros retratos desta instância, e dois
        // avatares decodificando juntos passariam os dois por ela se a reserva
        // esperasse. A imagem que não abre os devolve, em `recusar`.
        estado.bytes = custo;
        return provarImagem(midia.uri).then((decodificada) => {
          // A capa guarda o quadro parado, para o movimento reduzido (§4).
          if (ponto === "pessoa.capa") midia.estatico = quadroEstatico(decodificada);
          return midia;
        });
      })
      .then(aplicar, recusar)
      .catch((falha) => {
        console.warn(
          `MOD ${contribuicao.mod}: o ${imagem.chave} da pessoa ${pessoaId} tropeçou depois da busca, e o tropeço não foi dito como recusa`,
          falha,
        );
        // **E ao `seele.log`**, pela porta das outras linhas do avatar
        // (`dono.anotarRecusa`): o `console` ninguém lê. Num `try`, porque um
        // dono que lança aqui terminaria numa promessa que ninguém pega.
        try {
          dono.anotarRecusa(
            `${imagem.chave} da pessoa ${pessoaId} tropeçou depois da busca, e não foi uma recusa — ${motivoDaFalha(falha)}`,
          );
        } catch (tropeco) {
          console.warn(`MOD ${contribuicao.mod}: o tropeço do avatar não chegou ao registro`, tropeco);
        }
      });
  };

  // **Atualizar troca a foto sem passar pelo nativo** (R7 do PERFIS; tarefa 5,
  // Step 6). A nova carrega ao lado; a velha continua na tela até a nova estar
  // decodificada, e só então as duas trocam de lugar. Se a nova falhar, a velha
  // fica — e o MOD sabe, pelo `midia` de sempre.
  contribuicao.aoAtualizar = () => {
    if (contribuicao.retratoPendente) contribuicao.retratoPendente.cancelado = true;
    const nova = novoRetrato();
    contribuicao.retratoPendente = nova;
    carregar(nova, {
      substituindo: true,
      aoPronto: () => {
        const velha = contribuicao.retrato;
        if (velha && velha !== nova) {
          velha.cancelado = true;
          velha.bytes = 0;
        }
        contribuicao.retrato = nova;
        contribuicao.retratoPendente = null;
        // **E a quem cita** (`daPessoa`): o cartão que cita esta foto ou esta
        // capa a troca também, sem remontar (o achado do PERFIS, 15/10). O
        // redesenho de baixo só alcança o nativo.
        globalThis.dispatchEvent?.(new CustomEvent("seele-mods-citacao", {
          detail: { ponto, pessoa: String(pessoaId) },
        }));
      },
      aoFalhar: () => {
        if (contribuicao.retratoPendente === nova) contribuicao.retratoPendente = null;
      },
    });
  };

  carregar(estadoInicial);
  return null;
}

/**
 * **Aplica o conteúdo de uma contribuição num destino, e diz o que não coube.**
 * Na primeira montagem e em cada `atualizar`. Devolve `false` quando a
 * aplicação lançou — e aí quem chamou solta a montagem.
 */
function aplicarAContribuicao(contribuicao, chave, renderer, orcamento, mod, instancia) {
  try {
    const daArvore = renderer.aplicar(contribuicao.conteudo);
    // **O `classes` numa contribuição não pinta nada**: as classes são de
    // superfície (D-api-8, a decisão (b)). Contado, e dito no evento, em vez de
    // ignorado calado.
    const classesFora = contribuicao.classes !== null && contribuicao.classes !== undefined;
    if (classesFora) renderer.anotarRecusado?.("classes-fora-da-superficie");
    const recusados = daArvore + (classesFora ? 1 : 0);
    if (recusados > 0) {
      // Dito ao MOD, e não engolido: ele precisa saber que a declaração dele
      // não coube onde ele a pôs. E dito a quem hospeda, que é quem investiga.
      //
      // **Com o perfil, o teto e o tamanho**, quando foi o teto: «8 recusados»
      // não diz a quem escreveu quanto a declaração tem nem quanto cabe ali.
      const aviso = {
        nome: "contribuicao", ponto: contribuicao.ponto, destino: chave, recusados,
        amostra: Array.isArray(renderer.amostraDeRecusados)
          ? renderer.amostraDeRecusados.map((recusa) => ({ ...recusa }))
          : [],
      };
      if (renderer.foraDoTeto > 0) {
        Object.assign(aviso, {
          motivo: "orcamento",
          perfil: orcamento.nome,
          teto: orcamento.nos,
          tamanho: nosDaDeclaracao(contribuicao.conteudo),
        });
      }
      donoDaRegiao(mod, instancia).falar(aviso);
      registrarNoAnfitriao(
        "recusa-de-mod",
        `${contribuicao.mod}: ${recusados} nó(s) de «${contribuicao.ponto}»`
          + `${chave ? ` para ${chave}` : ""} não couberam nos limites da contribuição`
          + (aviso.motivo
            ? ` — a declaração tem ${aviso.tamanho}, e o teto de «${aviso.perfil}» é ${aviso.teto}`
            : ""),
        "aviso",
        contribuicao.mod,
      );
    }
  } catch (falha) {
    // **No registro, e não no console da janela**: num app empacotado o
    // console não é lugar nenhum, e foi lá que esta falha morava.
    registrarNoAnfitriao(
      "recusa-de-mod",
      `${contribuicao.mod}: «${contribuicao.ponto}» não montou — ${String(falha?.message ?? falha)}`,
      "aviso",
      contribuicao.mod,
    );
    return false;
  }
  return true;
}

/**
 * Monta o `conteudo` de uma contribuição **para um destino**, e devolve o nó.
 *
 * # Por que ela existe
 *
 * R3 da revisão de 20/09/2026: dos dez pontos anunciados, dois tinham
 * aplicação visual, e o caminho que existia consultava `SeeleUI.cartoes` —
 * legado, e por pessoa. O contrato genérico diz que uma contribuição carrega
 * `conteudo`, e nada o montava.
 *
 * # Por que uma montagem **por destino**
 *
 * Porque uma contribuição sem `alvo` vale para todo mundo. `pessoa.cartao` sem
 * alvo é como um MOD apresenta sessenta e quatro pessoas sem registrar sessenta
 * e quatro vezes — e um nó só, devolvido para as duas primeiras, não aparece
 * nas duas: `append` **move**, e a segunda linha rouba o nó da primeira.
 *
 * A revisão de 26ad0c2 nomeia o caso: «conteúdo geral precisa de uma montagem
 * por destino visível». O destino é a chave do mapa, e cada um tem o seu
 * renderer, o seu nó e o seu descartador.
 *
 * # Como ela monta
 *
 * Pelo renderer de sempre, com o **perfil do cartão**: as mesmas formas, os
 * mesmos tetos, a mesma recusa contada. Um ponto de contribuição é conteúdo ao
 * lado de um controle do produto, e o orçamento de uma superfície ali seria a
 * coluna inteira.
 *
 * O nó é guardado e reaproveitado entre desenhos: refazê-lo a cada retrato
 * recriaria a mídia e tiraria o foco, que é o defeito que a reconciliação do
 * renderer existe para não ter. Por isso redesenhar não muda o som de lugar: a
 * figura de um som que assentou sem tocador, num destino que não segura os
 * sons da contribuição, volta como estava. Quem o remonta, quando o destino
 * que os segurava sai da tela, é a varredura (`calarOsSonsQueSairamDaTela`).
 *
 * @param {object} contribuicao Do registro.
 * @param {string|number} destino Para quem, ou `""` num ponto sem alvo.
 * @returns {Element|null} O nó montado, ou nada quando não há o que montar.
 */
function montarContribuicao(contribuicao, destino = "") {
  if (!contribuicao?.conteudo) return null;
  const chave = String(destino ?? "");
  const montadas = contribuicao.montadas ?? new Map();
  contribuicao.montadas = montadas;
  const pronta = montadas.get(chave);
  // Um nó que saiu da árvore num redesenho continua válido e volta: quem o
  // tirou foi o `replaceChildren` de quem desenha, e não um descarte.
  if (pronta) return pronta.raiz;

  const instancia = contribuicao.instancia;
  if (!instancia || !instancia.admite(geracaoDaSessao)) return null;
  // **O orçamento é o do ponto** (`perfil`, na tabela de pontos). Era sempre o
  // do cartão, e o `superficie` de `pessoa.detalhes` nunca valeu (achado da
  // tarefa 5, decidido pela orquestradora em 09/10). Um ponto sem perfil não
  // monta declaração: é recusado pelo nome, e não montado com um orçamento
  // que ninguém escolheu.
  const perfil = PONTOS_DE_CONTRIBUICAO[contribuicao.ponto]?.perfil;
  const orcamento = Object.hasOwn(PERFIS_DE_RENDER, perfil ?? "") ? PERFIS_DE_RENDER[perfil] : null;
  if (!orcamento) {
    registrarNoAnfitriao(
      "recusa-de-mod",
      `${contribuicao.mod}: «${contribuicao.ponto}» não monta declaração`,
      "aviso",
      contribuicao.mod,
    );
    return null;
  }
  // **O hash é o da instância.** O registro guarda só o id do MOD, e o dono
  // pede a mídia com os dois: sem o hash, `midia_do_mod` e `som_do_mod`
  // recusam o pedido antes de ler um byte, e nenhuma mídia de contribuição
  // chega. É o hash com que a instância nasceu — o do pacote que está rodando.
  const mod = { id: contribuicao.mod, hash: instancia.hash };
  const raiz = elemento("div", "contribuicao-de-mod");
  raiz.dataset.mod = contribuicao.mod;
  raiz.dataset.ponto = contribuicao.ponto;
  if (chave) raiz.dataset.destino = chave;

  const renderer = new RegiaoDeMod(
    contribuicao.mod,
    donoDaRegiao(mod, instancia),
    raiz,
    orcamento,
  );
  // De quem é este destino, quando ele é uma pessoa: é o que a citação
  // `daPessoa` cita (Step 4b). Num canal, nada.
  renderer.pessoaDoDestino = contribuicao.ponto.startsWith("pessoa.") ? chave : "";
  // **Na lista, a capa citada fica parada** (`capa.onde.lista`; a auditoria do
  // `v6.json`, B8): o cartão é onde ela aparece vinte vezes de uma vez.
  renderer.citacaoParada = contribuicao.ponto === "pessoa.cartao";
  // **Os sons da contribuição moram num destino só.** Cada destino tem o seu
  // renderer, e cada renderer pedia os bytes, decodificava e segurava a sua
  // cópia de cada som — e tocava, todos juntos. A marca de quem tomou os sons
  // é uma só para todos os destinos, e o primeiro que chega a um som é o que
  // os segura — ver `montarSom`, em `mods-regiao.js` — até sair da tela: aí
  // ele a devolve, e um destino que desenha a toma na varredura
  // (`calarOsSonsQueSairamDaTela`).
  const sons = contribuicao.sons ?? { tomados: false, devolvidos: false };
  contribuicao.sons = sons;
  renderer.sonsDaContribuicao = sons;
  // **Registrada como recurso, e esquecida ao revogar.** O descartador volta
  // para a contribuição: sem isso, revogar deixaria o renderer retido na
  // instância — o mesmo vazamento que R4 fechou do outro lado, e que a revisão
  // de 26ad0c2 encontrou ainda aberto neste caminho.
  const soltar = instancia.registrar(
    `${contribuicao.mod}: o conteúdo de ${contribuicao.ponto}`
    + `${chave ? ` para ${chave}` : ""}`,
    () => {
      montadas.delete(chave);
      renderer.soltar();
      raiz.remove();
    },
  );
  montadas.set(chave, { raiz, renderer, soltar });

  // Uma função só para o registro chamar: ele conhece a contribuição, e não o
  // mapa de destinos nem o renderer de cada um.
  contribuicao.soltarMontagem = () => {
    for (const montagem of Array.from(montadas.values())) montagem.soltar();
    montadas.clear();
  };

  // **Atualizar reaplica no mesmo nó** (R7 do PERFIS; tarefa 5, Step 6): cada
  // destino montado recebe o conteúdo novo pelo mesmo renderer, que reconcilia
  // por chave — sem desmontar, e sem a apresentação nativa entre os dois.
  contribuicao.aoAtualizar = () => {
    for (const [destino, montagem] of Array.from(montadas.entries())) {
      if (!aplicarAContribuicao(contribuicao, destino, montagem.renderer, orcamento, mod, instancia)) {
        montagem.soltar();
      }
    }
  };

  if (!aplicarAContribuicao(contribuicao, chave, renderer, orcamento, mod, instancia)) {
    soltar();
    return null;
  }
  return raiz;
}

/**
 * Os nós de todas as contribuições de um ponto, na ordem de prioridade.
 *
 * O caminho único para os pontos que passaram a ser aplicados. Quem desenha
 * decide **onde** eles entram; esta função decide o que eles são.
 *
 * `alvo` atravessa como destino da montagem: é ele que separa o nó da pessoa 12
 * do nó da pessoa 13 quando a contribuição vale para as duas.
 */
function conteudoDasContribuicoes(ponto, alvo = "") {
  const nos = [];
  for (const contribuicao of contribuicoesDosMods.para(ponto, alvo)) {
    if (contribuicao.modo !== "adicionar") continue;
    const no = montarContribuicao(contribuicao, alvo);
    if (no) nos.push(no);
  }
  return nos;
}

/**
 * Em que pé está a mídia de quem pinta um ponto agora — só leitura.
 *
 * Para «quem pinta cada lugar», na gestão de MODs: soma o que cada renderer de
 * contribuição anotou (`midiasAnotadas`, em `mods-regiao.js`) e o retrato de
 * avatar, que carrega por conta própria (`avatarContribuido`).
 *
 * **Só de quem pinta.** Perder a disputa não desmonta nada: o retrato que
 * chegou antes de a preferência mudar fica no cache da contribuição, e o
 * cartão de um MOD que já valeu fica montado para voltar sem piscar. Contada,
 * essa mídia sairia na gestão ao lado de «o SEELE desenha». (O som de quem
 * perdeu não segue tocando: ele é pausado por `calarOsSonsQueSairamDaTela`,
 * pela mesma regra.) Por isso uma contribuição conta pela regra que a tela usa
 * para desenhá-la — onde `aContribuicaoPinta` diz que ela desenha: uma
 * substituição, no destino em que é escolhida; um acréscimo, sempre.
 *
 * @param {string} ponto Um dos `PONTOS_DE_CONTRIBUICAO`.
 * @returns {{ carregando: number, pronta: number, recusada: number, motivos: string[] }}
 *   `motivos` traz até três, sem repetir, cada um com o MOD na frente.
 */
function midiasDoPonto(ponto) {
  const soma = { carregando: 0, pronta: 0, recusada: 0, motivos: [] };
  const contar = (mod, anotada) => contarAMidia(soma, anotada, mod);
  for (const contribuicao of contribuicoesDosMods.porHandle.values()) {
    if (contribuicao.ponto !== ponto) continue;
    if (contribuicao.retrato && aContribuicaoPinta(contribuicao, contribuicao.alvo)) {
      contar(contribuicao.mod, contribuicao.retrato);
    }
    for (const [destino, montagem] of contribuicao.montadas ?? []) {
      if (!aContribuicaoPinta(contribuicao, destino)) continue;
      for (const anotada of montagem.renderer.midiasAnotadas()) contar(contribuicao.mod, anotada);
    }
  }
  return soma;
}

/**
 * Se esta contribuição desenha neste destino agora — a regra que a tela usa.
 *
 * Uma substituição desenha no destino em que `escolherSubstituicao` a escolhe,
 * com a preferência que a tela consulta (`preferenciaConsultadaPara`) — a
 * mesma pergunta que `avatarContribuido` e a lista de pessoas fazem. Um
 * acréscimo desenha sempre: ele não disputa.
 *
 * **Uma regra para quem pergunta**: `midiasDoPonto` conta a mídia de quem
 * desenha, e `calarOsSonsQueSairamDaTela` cala o som de quem não desenha. Duas
 * cópias seriam duas respostas no dia em que uma mudasse.
 *
 * @param {object} contribuicao Do registro.
 * @param {string} destino Para quem ela foi montada, ou `""` num ponto sem alvo.
 */
function aContribuicaoPinta(contribuicao, destino) {
  if (contribuicao.modo !== "substituir") return true;
  const preferido = typeof preferenciaConsultadaPara === "function"
    ? preferenciaConsultadaPara(contribuicao.ponto)
    : "";
  return contribuicoesDosMods
    .escolherSubstituicao(contribuicao.ponto, destino, preferido)
    .escolhida === contribuicao;
}

/** A vaga de cada teto em cada soma de `contarAMidia`: o índice, o primeiro motivo e quantas mais. */
const vagasDosTetos = new WeakMap();

/**
 * Soma uma anotação de mídia — a regra das duas contas da aba DIAGNÓSTICO.
 *
 * `midiasDoPonto` e `midiasDasPaginas` contam pela mesma: as três
 * situações, e até três motivos, sem repetir. **O motivo é cortado aqui, num
 * lugar só**, e por ponto de código, como `anotarMidia` corta os da região: o
 * do retrato de avatar vem do Rust ou de uma exceção, sem teto, e um corte por
 * índice partiria um par substituto. Duas cópias desta regra seriam duas
 * respostas no dia em que uma mudasse.
 *
 * **As recusas pelo mesmo teto ocupam uma vaga só** (M6 da revisão do K3). O
 * motivo de uma recusa por teto traz os números dela — quanto a mídia tinha,
 * quanto já estava montado —, e cada uma é um texto: três delas ocupavam as
 * três vagas e tiravam da aba o motivo de outro tipo. Com a chave do teto
 * (`anotada.teto`, que `anotarMidia` grava), a vaga é uma por MOD e por teto,
 * e diz os números da **primeira** recusa, na ordem em que as mídias foram
 * montadas, e quantas mais o mesmo teto recusou. A primeira, e não a mais
 * recente, porque a aba se redesenha a cada mudança de mídia e a ordem de
 * montagem é a que não muda entre um desenho e outro; os números de cada
 * recusa estão no `seele.log` e no evento do MOD.
 *
 * @param {{ carregando: number, pronta: number, recusada: number, motivos: string[] }} soma
 * @param {{ situacao: string, motivo?: string, teto?: string }} anotada
 * @param {string} [mod] O MOD, na frente do motivo, quando a soma junta MODs.
 */
function contarAMidia(soma, anotada, mod = "") {
  if (anotada.situacao === "carregando") {
    soma.carregando += 1;
  } else if (anotada.situacao === "pronta") {
    soma.pronta += 1;
  } else if (anotada.situacao === "recusada") {
    soma.recusada += 1;
    const motivo = [...String(anotada.motivo ?? "")].slice(0, 200).join("");
    const texto = `${mod ? `${mod}: ` : ""}${motivo || "sem motivo dito"}`;
    if (!anotada.teto) {
      if (soma.motivos.length < 3 && !soma.motivos.includes(texto)) soma.motivos.push(texto);
      return;
    }
    // Fora da soma, e não um campo dela: quem a lê compara a soma inteira.
    let vagas = vagasDosTetos.get(soma);
    if (!vagas) {
      vagas = new Map();
      vagasDosTetos.set(soma, vagas);
    }
    const chave = `${mod}\u0000${anotada.teto}`;
    const vaga = vagas.get(chave);
    if (vaga) {
      vaga.mais += 1;
      soma.motivos[vaga.indice] = `${vaga.texto} (e mais ${vaga.mais} ${vaga.mais === 1 ? "recusa" : "recusas"} pelo mesmo teto)`;
    } else if (soma.motivos.length < 3) {
      vagas.set(chave, { indice: soma.motivos.length, texto, mais: 0 });
      soma.motivos.push(texto);
    }
  }
}

/**
 * Em que pé está a mídia das páginas de cada MOD — só leitura.
 *
 * A pendência 49, item 5 (m-2 da revisão ampla do Plano 1D). A aba DIAGNÓSTICO
 * contava só a mídia dos onze pontos de contribuição (`midiasDoPonto`), e as
 * superfícies de cada MOD — páginas, painéis e diálogos — anotavam e ninguém
 * lia. É ali que o som costuma morar: a trilha da MESA está numa página. Uma
 * trilha recusada chegava ao `seele.log` e ao evento do MOD, e não à aba. (A
 * faixa da API 3, a região, somava aqui também, e saiu com ela.)
 *
 * Pura: recebe o mapa em vez de lê-lo, e a bancada a mede sem página.
 *
 * @param {Map<object, SuperficiesDoMod>} superficies `superficiesDosMods`: por
 *   instância, cada superfície em `porChave` com o seu `renderer`.
 * @returns {Map<string, { carregando: number, pronta: number, recusada: number, motivos: string[] }>}
 *   Por id de MOD, na ordem em que aparecem; `motivos` traz até três, sem repetir.
 */
function midiasDasPaginas(superficies) {
  const porMod = new Map();
  const somaDe = (id) => {
    if (!porMod.has(id)) porMod.set(id, { carregando: 0, pronta: 0, recusada: 0, motivos: [] });
    return porMod.get(id);
  };
  for (const conjunto of superficies.values()) {
    const soma = somaDe(conjunto.id);
    for (const superficie of conjunto.porChave.values()) {
      for (const anotada of superficie.renderer.midiasAnotadas()) contarAMidia(soma, anotada);
    }
  }
  return porMod;
}

/**
 * Cala o som de MOD que um desenho tirou da tela.
 *
 * Um `<audio>` pausava sozinho ao sair do documento; uma fonte de WebAudio não
 * (ver `RegiaoDeMod#calarSonsForaDaTela`, em `mods-regiao.js`). Quem tira um nó
 * de MOD da tela sem descartá-lo é quem desenha — a lista de pessoas, os
 * canais, a escolha de quem apresenta um lugar —, e por isso esta função roda
 * no fim de dois desenhos, com os nós já recolocados: `desenhar`, o retrato
 * inteiro, e `redesenharAsPessoas`, a lista de pessoas. A escolha de quem
 * apresenta (`escolherApresentacao`) e o `aoMudar` do registro chegam aqui por
 * `redesenharAsPessoas`, que os dois chamam com a escolha e o registro já
 * mudados; o que eles desenham depois dela — os avatares, as entradas de MOD,
 * a gestão e a aba DIAGNÓSTICO — não tira nó de MOD da tela. Uma varredura por
 * caminho: as do fim desses dois repetiam a de `redesenharAsPessoas`, e
 * nenhuma prova via a falta de uma delas (S-m2 da revisão do Lote Som). A
 * página fechada cala o som dela em `SuperficieDeMod#fechar`.
 *
 * Ela alcança o que a revisão ampla do Plano 1D mediu tocando fora da tela
 * (I-1) — a região e os cartões da API 3 também, até saírem com ela: cada
 * destino de cada contribuição, pela regra de `aContribuicaoPinta`. O de quem
 * perdeu a disputa para, e o de quem saiu da sala — que continua em
 * `montadas`, fora do documento — também. Assim o som de uma contribuição sem
 * alvo, que mora só no destino que o tomou (`montarSom`), não fica soando
 * quando esse destino deixa de desenhar (o N1 da Task 8).
 *
 * **E o som de uma contribuição muda de destino, na mesma varredura** (P49-8).
 * O destino que segurava os sons dela e saiu do documento os devolve, na
 * primeira volta (`RegiaoDeMod#devolverOsSons`, pelo `calarSonsForaDaTela`
 * dele). A segunda volta — só quando há marca devolvida (`sons.devolvidos`) —
 * oferece a marca aos destinos em que a contribuição desenha, na ordem de
 * `montadas`, e o primeiro que está no documento com um som esperando a toma
 * (`RegiaoDeMod#tomarOsSonsDevolvidos`) — outro destino, ou o mesmo, de volta à
 * tela; o som que tocava recomeça ali. Duas voltas, e
 * não uma: numa só, um destino visitado antes do que saiu acharia a marca
 * ainda tomada, e o som ficaria sem lugar até o desenho seguinte. Redesenhar
 * não faria isso: a montagem de cada destino é reaproveitada
 * (`montarContribuicao`), e a figura que assentou sem tocador volta como
 * estava.
 */
function calarOsSonsQueSairamDaTela() {
  for (const contribuicao of contribuicoesDosMods.porHandle.values()) {
    for (const [destino, montagem] of contribuicao.montadas ?? []) {
      montagem.renderer.calarSonsForaDaTela(aContribuicaoPinta(contribuicao, destino));
    }
    // **Só a marca devolvida abre a segunda volta** — nesta varredura, ou numa
    // anterior, sem destino na tela para tomá-la. A marca vaga de uma
    // contribuição cujo som ainda não chegou, ou que não tem som, não tem quem
    // a tome aqui, e a pergunta se repetiria a cada desenho, em cada destino.
    // `sons` só existe numa contribuição montada (`montarContribuicao`).
    if (!contribuicao.sons?.devolvidos) continue;
    for (const [destino, montagem] of contribuicao.montadas ?? []) {
      if (aContribuicaoPinta(contribuicao, destino) && montagem.renderer.tomarOsSonsDevolvidos()) break;
    }
  }
}

/**
 * As ações que os MODs acrescentaram a um ponto, como botões do produto.
 *
 * **O botão é do produto, e o rótulo é do MOD.** É a mesma divisão do cartão
 * substituído: o MOD diz o que oferecer, e quem monta o alvo de clique, o nome
 * acessível e o vínculo ao ID real é esta função.
 */
function acoesDasContribuicoes(ponto, alvo = "", contexto = {}) {
  const botoes = [];
  for (const contribuicao of contribuicoesDosMods.para(ponto, alvo)) {
    if (!contribuicao.acaoPrincipal) continue;
    const botao = elemento("button", "acao-de-mod", contribuicao.rotulo || contribuicao.mod);
    botao.type = "button";
    botao.dataset.acaoDeMod = contribuicao.acaoPrincipal;
    botao.dataset.modDaAcao = contribuicao.mod;
    if (contexto.pessoa !== undefined) botao.dataset.pessoaDaAcao = String(contexto.pessoa);
    if (contexto.canal !== undefined) botao.dataset.canalDaAcao = String(contexto.canal);
    botao.setAttribute(
      "aria-label",
      `${contribuicao.nomeAcessivel || contribuicao.rotulo || "ação"} — de ${contribuicao.mod}`,
    );
    botoes.push(botao);
  }
  return botoes;
}

/**
 * Um clique numa apresentação de MOD, a caminho do MOD que a desenhou.
 *
 * **Ouvinte único, e na lista.** Uma faixa com vinte pessoas teria vinte
 * ouvintes criados e jogados fora a cada retrato — e um retrato acontece a cada
 * quatro segundos.
 *
 * O que atravessa é o `id` da pessoa que o **produto** escreveu no botão, e não
 * nada que o MOD tenha desenhado: é a diferença entre apresentar uma identidade
 * e afirmar uma.
 */
function ligarAcoesDeApresentacao(lista) {
  if (!lista || lista.dataset.acoesDeMod === "sim") return;
  lista.dataset.acoesDeMod = "sim";
  lista.addEventListener("click", (evento) => {
    const alvo = evento.target.closest?.("[data-acao-de-mod]");
    if (!alvo) return;
    const instancia = modsCarregados.get(alvo.dataset.modDaAcao);
    if (!instancia) return;
    const mod = { id: alvo.dataset.modDaAcao };
    donoDaRegiao(mod, instancia).falar({
      nome: "acao",
      acao: alvo.dataset.acaoDeMod,
      pessoa: alvo.dataset.pessoaDaAcao ?? "",
      canal: alvo.dataset.canalDaAcao ?? "",
    });
  });
}

// ------------------------------------------------------------ o tema de um MOD

/**
 * O que cada MOD pediu, por `id`, na ordem em que pediu.
 *
 * Guardado em vez de escrito e esquecido porque a pergunta «este token já é de
 * alguém?» só tem resposta com isto aqui — e é ela que faz o segundo MOD ser
 * **recusado pelo nome** em vez de apagar o primeiro em silêncio.
 */
const temaDosMods = new Map();

/**
 * **As prévias do tema** (rascunho da API 6, §9, B4; tarefa 17g): por MOD, os
 * valores e a superfície dona. Valem só nesta máquina, por cima do tema
 * publicado, com o selo «prévia não publicada», e saem quando a superfície
 * fecha, com `SeeleUI.tema(null, { previa: true })`, ou com a sessão.
 */
const previasDoTema = new Map();

/** Os quatro que a API conhece, e o nome do token que cada um redefine. */
const TEMA_DA_API = Object.freeze({
  fundo: "--seele-negro-absoluto",
  texto: "--seele-osso",
  acento: "--seele-laranja-nerv",
  borda: "--seele-linha",
  // **Painel e apagado entraram porque faltavam.** Um MOD de tema guardava os
  // seis no servidor e só conseguia aplicar quatro, e o que ele mostrava na
  // tela era um aviso de que os outros dois «aguardam suporte». Um aviso de
  // indisponibilidade no lugar de um comportamento é a forma mais barata de
  // não entregar uma coisa, e é por isso que ela não vale.
  painel: "--seele-negro-painel",
  apagado: "--seele-rotulo-painel",
});

/**
 * O que a API de tema recusa **por desenho**, e a razão de cada um.
 *
 * Os dois têm token no produto — `--seele-raio` e `--seele-sombra` — e um MOD
 * poderia escrevê-los. A recusa não é falta de implementação: `docs/marca.md`
 * lista «sombra, gradiente, contorno extra, raio» entre o que nunca aparece, e
 * deixar um terceiro ligar qualquer um deles seria deixá-lo quebrar uma regra
 * que este produto publica sobre a própria identidade.
 *
 * Dito pelo nome porque a alternativa é pior: um pedido que não acontece e não
 * explica vira, do outro lado, «isto ainda não existe» — e aí alguém espera.
 */
/**
 * Os números do tema: nome da API, token, e o intervalo que o produto aceita.
 *
 * # Por que número limitado, e não medida livre
 *
 * `--seele-raio` e `--seele-sombra` já existiam em `tokens.css`, valendo `0` e
 * `none`, e três folhas já os liam. O que faltava não era o token: era alguém
 * poder escrevê-los.
 *
 * O intervalo é o que separa «escolher o arredondamento» de «escrever CSS na
 * tela de quem conversa». Um `border-radius` livre aceita `9999px`, que
 * transforma cada painel num comprimido, e aceita `calc(...)` com o que vier
 * dentro. Vinte e quatro é o mesmo teto que o servidor do ESTILO já conferia
 * do lado dele — os dois lados concordando é o que faz a recusa ser rara.
 */
const NUMEROS_DA_API = Object.freeze({
  arredondamento: { token: "--seele-raio", minimo: 0, maximo: 24, unidade: "px" },
});

/**
 * As bandeiras do tema: ligado ou desligado, e nada entre os dois.
 *
 * O brilho **não** é uma sombra que o MOD escreve. Ele é uma sombra que o
 * produto escreve quando o MOD diz «sim», e ela é feita do acento da sessão —
 * que é um token, e não um valor que veio de fora. Aceitar a string faria a
 * API de tema virar a porta de entrada de qualquer `box-shadow`, inclusive um
 * que desenhe fora do painel e cubra a tela.
 */
const BANDEIRAS_DA_API = Object.freeze({
  brilho: {
    token: "--seele-sombra",
    ligado: "0 0 12px var(--seele-laranja-nerv)",
    desligado: "none",
  },
});

/**
 * As medidas que um MOD pode escolher, e os valores que cada escolha vale.
 *
 * **Escolha, e não número.** Uma cor é um valor contínuo e o produto confere o
 * contraste dela; uma medida de espaçamento não tem como ser conferida assim —
 * um MOD que pedisse `0px` deixaria a sessão ilegível sem violar regra nenhuma.
 * Duas densidades, com os números do produto, é o que dá a escolha sem dar a
 * régua.
 */
const MEDIDAS_DA_API = Object.freeze({
  densidade: {
    compacta: { "--seele-celula-x": "6px", "--seele-celula-y": "10px" },
    confortavel: { "--seele-celula-x": "8px", "--seele-celula-y": "16px" },
  },
  // **A tipografia é recurso de sessão, e por isso ela cabe aqui.**
  //
  // O que a fazia ficar de fora era o medo certo: a escala de tipo do produto é
  // medida — tamanho, entrelinha e contraste andam juntos —, e um MOD que
  // escolhesse uma família qualquer moveria os três sem nada conferir o
  // resultado.
  //
  // Escolha resolve isso, como resolveu a densidade: o MOD nomeia, o produto
  // fornece a pilha, e as duas pilhas são as que o produto já usa e já mediu.
  // Escrita no contêiner da sessão como as cores, ela **sai com a sessão** e
  // não toca em preferência nenhuma de quem usa.
  fonte: {
    mono: { "--seele-mono": 'var(--seele-pilha-mono)' },
    sans: { "--seele-mono": 'var(--seele-pilha-sans)' },
  },
  // **O modo** (rascunho da API 6, §9; tarefa 17i, item 2): o `color-scheme`
  // da sessão — as barras de rolagem e os controles nativos claros ou escuros.
  // Tem de concordar com o fundo (`modoDoFundo`), ou é recusado: um modo claro
  // sobre fundo escuro pinta controles nativos que somem nele.
  modo: {
    claro: { "color-scheme": "light" },
    escuro: { "color-scheme": "dark" },
  },
});

const COR_DO_TEMA = /^#[0-9a-f]{6}$/i;

/**
 * **Os tokens por região** (rascunho da API 6, §9; tarefa 17i, item 3): as oito
 * regiões que o tema alcança, cada uma com os contêineres do produto em que as
 * cores dela são escritas. Espelho de `seele_proto::mods::REGIOES_DO_TEMA`,
 * conferido pelo espelho de `frontend.rs` e caso a caso pelo vetor.
 *
 * O contêiner é **o nó do produto que abriga a região**, e não a faixa do MOD
 * dentro dela: o tema por região pinta a coluna de canais, a barra do canal,
 * a lista de pessoas. Os itens do núcleo continuam nas cores do produto: eles
 * leem os `--nucleo-*`, resolvidos na raiz.
 */
const REGIOES_DO_TEMA = Object.freeze({
  "canal.cabecalho": Object.freeze([".linha-barra"]),
  "compositor": Object.freeze(["#compositor-mods", "#form-mensagem"]),
  "conversa.mensagem": Object.freeze(["#lista-mensagens"]),
  "operador.barra": Object.freeze([".operador"]),
  "pessoas.lista": Object.freeze([".painel-pessoas"]),
  "redes": Object.freeze([".trilha"]),
  "servidor.navegacao": Object.freeze([".painel-canais"]),
  "status.barra": Object.freeze(["footer.telemetria"]),
});

/**
 * As cores que uma região redefine: as do contrato, menos o `painel` — uma
 * região é um painel, e o `fundo` dela é o dele. Espelho de
 * `seele_proto::mods::CORES_DA_REGIAO`.
 */
const CORES_DA_REGIAO = Object.freeze(["acento", "apagado", "borda", "fundo", "texto"]);

/**
 * **A ordem dos pontos de código**: com mais de um nome errado, a casca e o
 * servidor nomeiam o mesmo — o servidor lê o objeto num `BTreeMap`, que ordena
 * pelos bytes UTF-8, e o `<` do JavaScript compara unidades UTF-16, que
 * discordam dele acima de U+FFFF.
 */
function porPontoDeCodigo(a, b) {
  const [x, y] = [Array.from(a), Array.from(b)];
  for (let i = 0; i < Math.min(x.length, y.length); i += 1) {
    const diferenca = x[i].codePointAt(0) - y[i].codePointAt(0);
    if (diferenca !== 0) return diferenca;
  }
  return x.length - y.length;
}

/**
 * **Por que as `regioes` de um tema não passam**, ou `null` — a mesma regra de
 * `seele_proto::mods::recusa_das_regioes`, na mesma ordem. A recusa leva o
 * nome e os campos para o MOD da 6 (`recusa`, `camposDaRecusa`), e a frase diz
 * a chave e a região.
 */
/**
 * Uma recusa do tema com o nome e a chave, os do vetor
 * (`crates/seele-proto/tests/vetores/chaves-do-tema.json`) e os que o
 * servidor dá: `chave-desconhecida` ou `valor-invalido`. A frase fica para o
 * registro; o MOD da 6 recebe o nome (a auditoria do `v6.json`, B5).
 */
function recusaDoTema(nome, frase, chave) {
  const erro = new Error(frase);
  erro.recusa = nome;
  erro.camposDaRecusa = { chave };
  return erro;
}

function recusaDasRegioes(valor) {
  const recusa = (nome, frase, chave, regiao) => {
    const erro = new Error(frase);
    erro.recusa = nome;
    erro.camposDaRecusa = regiao === undefined ? { chave } : { chave, regiao };
    return erro;
  };
  if (valor === null || typeof valor !== "object" || Array.isArray(valor)) {
    return recusa("valor-invalido", "«regioes» é um objeto de regiões", "regioes");
  }
  for (const regiao of Object.keys(valor).sort(porPontoDeCodigo)) {
    if (!Object.hasOwn(REGIOES_DO_TEMA, regiao)) {
      return recusa("regiao-desconhecida", `«regioes» não tem a região «${regiao}»`, "regioes", regiao);
    }
    const cores = valor[regiao];
    if (cores === null || typeof cores !== "object" || Array.isArray(cores)) {
      return recusa("valor-invalido", `«regioes»: a região «${regiao}» é um objeto de cores`, "regioes", regiao);
    }
    for (const chave of Object.keys(cores).sort(porPontoDeCodigo)) {
      if (!CORES_DA_REGIAO.includes(chave)) {
        return recusa(
          "chave-desconhecida",
          `a API de tema não conhece «${chave}» na região «${regiao}»`,
          chave,
          regiao,
        );
      }
      const cor = cores[chave];
      if (typeof cor !== "string" || !COR_DO_TEMA.test(cor)) {
        return recusa(
          "valor-invalido",
          `«${chave}» da região «${regiao}» precisa ser uma cor #rrggbb, e veio «${cor}»`,
          chave,
          regiao,
        );
      }
    }
  }
  return null;
}

/** WCAG 2.1: a luminância relativa de uma cor `#rrggbb`, de 0 a 1. */
function luminanciaRelativa(cor) {
  const canais = [1, 3, 5].map((i) => {
    const c = parseInt(cor.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * canais[0] + 0.7152 * canais[1] + 0.0722 * canais[2];
}

/**
 * **O modo que um fundo pede**: `claro` de 0,18 de luminância para cima,
 * `escuro` abaixo; sem fundo no tema, o do produto, que é escuro. Espelho de
 * `seele_proto::mods::modo_do_fundo`, e as duas cortam no mesmo lugar nos
 * casos vizinhos do limiar de `chaves-do-tema.json` (0,1778 e 0,1811).
 */
const LUMINANCIA_DO_FUNDO_CLARO = 0.18;
function modoDoFundo(fundo) {
  if (fundo === undefined) return "escuro";
  return luminanciaRelativa(fundo) >= LUMINANCIA_DO_FUNDO_CLARO ? "claro" : "escuro";
}

/**
 * O tema que um MOD pede, aplicado **ao contêiner da sessão** — ADR 0049.
 *
 * O ESTILO escrevia os tokens em `document.documentElement`, e por isso a cor
 * dele ia para a tela de entrada, para o launcher e para a bateria. Não havia
 * onde escrevê-la que não fosse global, porque a sessão não tinha contêiner
 * próprio. Agora tem, e o tema é uma camada sobre ele: desmontar tira a camada
 * e a cor do produto reaparece, sem que ninguém fixe uma por cima.
 *
 * **Propriedade a propriedade, e não uma folha de estilo.** A CSP desta janela
 * é `style-src 'self'`, que recusa um `<style>` montado aqui dentro; a CSSOM
 * não passa por ela. O caminho pela CSP também seria o caminho por onde um
 * valor de terceiro entraria num arquivo de CSS, que é injeção — aqui ele
 * entra como valor de uma propriedade e nunca como texto de regra.
 *
 * Três recusas, todas pelo nome:
 *
 * - um valor que não é `#rrggbb`;
 * - um token que **outro MOD já pediu** — o produto não tem como saber qual dos
 *   dois quem usa quis, e escolher em silêncio é escolher errado metade das
 *   vezes;
 * - um par texto/fundo abaixo de 4,5:1. `tokens.css` mede e afirma o contraste
 *   de cada cor do produto; um tema que o derruba transforma aquelas linhas em
 *   promessa vencida, e quem paga é quem está lendo a conversa.
 */
function aplicarOTemaDoMod(id, valores, opcoes) {
  // `previa`: a prévia da 17g, `{ superficie }`, ou nada. Sem valor padrão na
  // assinatura: os guardas de `frontend.rs` leem o corpo a partir da primeira
  // chave depois dela.
  const previa = opcoes?.previa ?? null;
  // **`servidor.aparencia`, e a escolha de quem usa** — R3 da revisão de
  // 20/09/2026.
  //
  // O tema sempre foi aplicado por `SeeleUI.tema`, e a disputa entre dois MODs
  // era resolvida por posse de token: o primeiro a pedir `acento` ficava com
  // ele, e o segundo recebia uma recusa. Isso funciona, mas não é o que o
  // ponto de contribuição prometia — e o ponto era aceito sem produzir efeito
  // nenhum.
  //
  // Agora os dois se encontram: um MOD que registra `servidor.aparencia`
  // declara que **ele** apresenta a aparência desta sessão, e a escolha de
  // quem usa vale aqui como vale no cartão. Quem foi preterido, ou quem pede
  // tema estando o nativo escolhido, recebe a recusa pelo nome em vez de
  // pintar a tela de alguém que escolheu outra coisa.
  const escolha = typeof contribuicoesDosMods === "object"
    ? contribuicoesDosMods.escolherSubstituicao(
      "servidor.aparencia",
      "",
      typeof modPreferidoPara === "function" ? modPreferidoPara("servidor.aparencia") : "",
    )
    : null;
  // Só quando alguém registrou o ponto: sem registro nenhum, o caminho é o de
  // sempre — a posse de token.
  // **A prévia não passa por aqui** (17g): ela é de quem edita, nesta
  // máquina, e não disputa a aparência com ninguém.
  if (!previa && (escolha?.escolhida || escolha?.nativa)) {
    if (escolha.nativa) {
      throw new Error(
        "a aparência deste servidor está no desenho do SEELE por escolha de quem "
        + "usa este aparelho; mude em CONFIGURAÇÕES › MODS › QUEM DESENHA O QUE",
      );
    }
    if (escolha.escolhida.mod !== id) {
      throw new Error(
        `a aparência desta sessão é apresentada por «${escolha.escolhida.mod}»; `
        + "quem administra escolhe o provedor na gestão de MODs",
      );
    }
  }

  const pedido = new Map();
  // **`Object.hasOwn`, e nunca `in`**: `in` enxerga o protótipo, e com ele
  // `fonte: "toString"` era aplicado e `constructor` caía nas medidas. A
  // tabela é a do servidor (`seele_proto::mods::CHAVES_DO_TEMA`), e as duas
  // respondem igual a cada caso de `chaves-do-tema.json` (tarefa 17j).
  const daTabela = (tabela, nome) => Object.hasOwn(tabela, nome);
  // **Em ordem alfabética, e a dos pontos de código** (`porPontoDeCodigo`).
  for (const [nome, valor] of Object.entries(valores ?? {}).sort(([a], [b]) => porPontoDeCodigo(a, b))) {
    // **As regiões** (17i, item 3), cada uma com o nome e a cor que falhou.
    if (nome === "regioes") {
      const recusa = recusaDasRegioes(valor);
      if (recusa) throw recusa;
      for (const [outro, seus] of previa ? [] : temaDosMods) {
        if (outro !== id && Object.hasOwn(seus, "regioes")) {
          throw new Error(`«regioes» já é do MOD «${outro}» nesta sessão`);
        }
      }
      pedido.set(nome, valor);
      continue;
    }
    // **As medidas primeiro**, porque elas não são cor e a conferência de cor
    // recusaria o nome delas antes de alguém olhar.
    if (daTabela(MEDIDAS_DA_API, nome)) {
      if (typeof valor !== "string" || !daTabela(MEDIDAS_DA_API[nome], valor)) {
        const conhecidas = Object.keys(MEDIDAS_DA_API[nome]).join(", ");
        throw recusaDoTema("valor-invalido", `«${nome}» só aceita ${conhecidas}, e veio «${valor}»`, nome);
      }
      // O modo concorda com o fundo, na vez dele: um fundo errado já foi
      // recusado, porque vem antes na ordem alfabética.
      if (nome === "modo") {
        const fundo = Object.hasOwn(valores, "fundo") ? valores.fundo : undefined;
        const pede = modoDoFundo(fundo);
        if (valor !== pede) {
          throw recusaDoTema(
            "valor-invalido",
            `«modo» tem de ser «${pede}» para ${fundo === undefined ? "o fundo do produto" : `o fundo ${fundo}`}, `
              + `e veio «${valor}»`,
            "modo",
          );
        }
      }
      pedido.set(nome, valor);
      continue;
    }
    // **Os números, com o intervalo conferido aqui.** Fora dele é recusa com o
    // intervalo escrito: quem pediu 40 precisa saber que o teto é 24, e não
    // que «não deu».
    if (daTabela(NUMEROS_DA_API, nome)) {
      const regra = NUMEROS_DA_API[nome];
      if (!Number.isInteger(valor) || valor < regra.minimo || valor > regra.maximo) {
        throw recusaDoTema(
          "valor-invalido",
          `«${nome}» é um inteiro de ${regra.minimo} a ${regra.maximo}, e veio «${valor}»`,
          nome,
        );
      }
      pedido.set(nome, valor);
      continue;
    }
    // **As bandeiras, que são sim ou não.** Um `"sim"` em texto não passa: o
    // valor é booleano, e aceitar as duas formas faria o produto adivinhar o
    // que `"false"` quer dizer.
    if (daTabela(BANDEIRAS_DA_API, nome)) {
      if (typeof valor !== "boolean") {
        throw recusaDoTema("valor-invalido", `«${nome}» é sim ou não, e veio «${valor}»`, nome);
      }
      pedido.set(nome, valor);
      continue;
    }
    if (!daTabela(TEMA_DA_API, nome)) {
      throw recusaDoTema("chave-desconhecida", `a API de tema não conhece «${nome}»`, nome);
    }
    if (typeof valor !== "string" || !COR_DO_TEMA.test(valor)) {
      throw recusaDoTema("valor-invalido", `«${nome}» precisa ser uma cor #rrggbb, e veio «${valor}»`, nome);
    }
    for (const [outro, seus] of previa ? [] : temaDosMods) {
      if (outro !== id && nome in seus) {
        throw new Error(`«${nome}» já é do MOD «${outro}» nesta sessão`);
      }
    }
    pedido.set(nome, valor);
  }

  // A disputa vale para número e bandeira também: dois MODs pedindo
  // arredondamentos diferentes é a mesma pergunta sem resposta que dois MODs
  // pedindo o acento, e escolher calado é escolher errado metade das vezes.
  for (const nome of pedido.keys()) {
    if (!(nome in NUMEROS_DA_API) && !(nome in BANDEIRAS_DA_API)) continue;
    for (const [outro, seus] of previa ? [] : temaDosMods) {
      if (outro !== id && nome in seus) {
        throw new Error(`«${nome}» já é do MOD «${outro}» nesta sessão`);
      }
    }
  }

  // **A prévia, por cima do publicado**, com a mesma conferência dos pares: a
  // recusa leva os pares, na forma da de `mundo.tema` (17e), e a de antes fica.
  if (previa) {
    const antesDaPrevia = previasDoTema.get(id);
    previasDoTema.set(id, { valores: Object.fromEntries(pedido), superficie: String(previa.superficie ?? "") });
    const abaixo = paresDoTemaAbaixoDoPiso();
    const regiaoAbaixo = abaixo.length ? null : aRegiaoAbaixoDoPiso(oTemaEmVigor());
    if (abaixo.length || regiaoAbaixo) {
      if (antesDaPrevia) previasDoTema.set(id, antesDaPrevia);
      else previasDoTema.delete(id);
      if (regiaoAbaixo) throw recusaDaRegiaoAbaixoDoPiso(regiaoAbaixo);
      const recusa = new Error(`a prévia não alcança os pisos: ${fraseDoPar(abaixo[0])}`);
      recusa.recusa = "contraste";
      recusa.camposDaRecusa = { pares: abaixo };
      throw recusa;
    }
    escreverOTemaDaSessao();
    return;
  }

  const antes = temaDosMods.get(id);
  temaDosMods.set(id, Object.fromEntries(pedido));
  const legivel = oTemaAlcancaOsPisos();
  // **E cada região**, com o tema dela (17i, item 3): uma região abaixo do
  // piso recusa o tema inteiro, como um par da sessão.
  const regiaoAbaixo = legivel === true ? aRegiaoAbaixoDoPiso(oTemaEmVigor()) : null;
  if (legivel !== true || regiaoAbaixo) {
    if (antes) temaDosMods.set(id, antes);
    else temaDosMods.delete(id);
    if (regiaoAbaixo) throw recusaDaRegiaoAbaixoDoPiso(regiaoAbaixo);
    throw new Error(legivel);
  }
  escreverOTemaDaSessao();
}

/**
 * O tema do servidor em vigor, como o retrato o trouxe (`tema_do_servidor`):
 * `{ mod_id, valores, chave }`, ou `null`. A `chave` é o que foi aplicado, para
 * cada retrato não reaplicar o mesmo tema.
 */
let temaDoServidorEmVigor = null;

/**
 * **O tema do servidor, aplicado antes de desenhar a sessão** (rascunho da API
 * 6, §9; tarefa 17d da F3). A metade de servidor de um MOD o declara
 * (`mundo.tema`), o servidor o manda a todos no `TemaMudou`, o núcleo o guarda
 * e o retrato o traz; aqui ele entra pelo mesmo caminho do tema de um MOD
 * (`aplicarOTemaDoMod`), com o id do MOD que o declarou — as mesmas tabelas
 * (17j), os mesmos pisos (17e) e a escolha de quem usa (17f).
 *
 * `null` o tira por inteiro. Um tema que a janela recusa não fica, nem o de
 * antes — o servidor disse que aquele não vale mais —, e o motivo vai ao
 * `seele.log`. Na API 6 a janela não aplica tema sem prévia (17g), então a
 * entrada do MOD em `temaDosMods` é só deste tema.
 */
function aplicarOTemaDoServidor(tema) {
  // **A escolha de quem vê** (tarefa 17f; rascunho §9): «o SEELE desenha» para
  // a aparência tira o tema deste servidor nesta máquina. Ela entra na chave:
  // trocá-la reavalia o tema no próximo desenho, mesmo com o tema igual.
  const nativo = typeof modPreferidoPara === "function" && modPreferidoPara("servidor.aparencia") === NATIVO;
  const chave = tema ? `${tema.mod_id}\u0000${tema.valores}\u0000${nativo ? "nativo" : ""}` : "";
  if (chave === (temaDoServidorEmVigor?.chave ?? "")) return;
  const antes = temaDoServidorEmVigor;
  temaDoServidorEmVigor = tema ? { mod_id: String(tema.mod_id), valores: String(tema.valores), chave } : null;
  const tirou = Boolean(antes) && temaDosMods.delete(antes.mod_id);
  if (!temaDoServidorEmVigor) {
    if (tirou) escreverOTemaDaSessao();
    return;
  }
  const { mod_id: modId } = temaDoServidorEmVigor;
  if (nativo) {
    if (tirou) escreverOTemaDaSessao();
    dizerODesfechoDoTema({ estado: "nativo" });
    return;
  }
  let valores = null;
  try {
    valores = JSON.parse(temaDoServidorEmVigor.valores);
    aplicarOTemaDoMod(modId, valores);
    dizerODesfechoDoTema({ estado: "aplicado" });
  } catch (falha) {
    if (tirou) escreverOTemaDaSessao();
    const motivo = typeof motivoDaFalha === "function" ? motivoDaFalha(falha) : String(falha?.message ?? falha);
    registrarNoAnfitriao(
      "tema-do-servidor",
      `${modId}: o tema do servidor não foi aplicado — ${motivo}`,
      "aviso",
      modId,
    );
    // **A região que recusou**, com os pares dela (17i, item 3).
    const daRegiao = falha?.camposDaRecusa?.regiao;
    if (daRegiao !== undefined) {
      dizerODesfechoDoTema({ estado: "recusado", regiao: daRegiao, pares: falha.camposDaRecusa.pares ?? [] });
      return;
    }
    // Os pares, na forma da recusa de `mundo.tema` (17e): o que a casca mediu
    // com este tema sozinho. Uma recusa que não é de par vai sem eles.
    const pares = valores && typeof valores === "object" && COR_DO_TEMA.test(corDaRaiz(TEMA_DA_API.fundo))
      ? tonsDoTema(valores, corDaRaiz).pares.map(({ frente, fundo, razao, piso }) => ({ frente, fundo, razao, piso }))
      : [];
    dizerODesfechoDoTema({ estado: "recusado", pares });
  }
}

/**
 * **O tema do servidor de novo, na hora** (tarefa 17f): a escolha de quem vê
 * para `servidor.aparencia` mudou em QUEM DESENHA O QUE, e ela está na chave
 * do tema em vigor. Sem isto, a troca só valia no retrato seguinte.
 */
function reaplicarOTemaDoServidor() {
  if (!temaDoServidorEmVigor) return;
  const { mod_id: modId, valores } = temaDoServidorEmVigor;
  aplicarOTemaDoServidor({ mod_id: modId, valores });
}

/**
 * O desfecho do tema do servidor em vigor, **guardado e dito**: o `TemaMudou`
 * chega logo depois do `Session`, e a janela do MOD pode ainda não estar de
 * pé — `montarOMod` entrega o guardado quando ela sobe
 * (`entregarODesfechoDoTema`).
 */
function dizerODesfechoDoTema(desfecho) {
  if (!temaDoServidorEmVigor) return;
  temaDoServidorEmVigor.desfecho = desfecho;
  dizerOTemaAoMod(temaDoServidorEmVigor.mod_id, desfecho);
}

/** A janela de `modId` subiu: se o tema em vigor é dele, ela sabe do desfecho. */
function entregarODesfechoDoTema(modId) {
  if (temaDoServidorEmVigor?.mod_id === modId && temaDoServidorEmVigor.desfecho) {
    dizerOTemaAoMod(modId, temaDoServidorEmVigor.desfecho);
  }
}

/**
 * **O evento `tema`, à janela do MOD que declarou o tema** (rascunho da API 6,
 * §9, B2; tarefa 17f): `aplicado`, `recusado` com os pares, ou `nativo` —
 * quem vê escolheu «o SEELE desenha». Só à instância daquele MOD, e só se a
 * API dela tem o tema; `previa` é falso aqui (a prévia é a 17g).
 */
function dizerOTemaAoMod(modId, dados) {
  const instancia = modsCarregados.get(modId);
  if (!instancia) return;
  const mod = { id: modId, api: instancia.api };
  if (!(CAPACIDADES_POR_API[Number(mod.api)] ?? []).includes("tema")) return;
  donoDaRegiao(mod, instancia).falar({ nome: "tema", previa: false, ...dados });
}

/**
 * **Os pares que o tema do MOD responde**, com o piso de cada um (rascunho da
 * API 6, §9). São as cores que o MOD escolhe; um par abaixo do piso recusa o
 * tema, dizendo o par.
 */
const PARES_DO_TEMA = Object.freeze([
  ["texto", "fundo", 4.5],
  ["texto", "painel", 4.5],
  ["apagado", "fundo", 3],
  ["apagado", "painel", 3],
  ["acento", "fundo", 4.5],
  ["acento", "painel", 4.5],
]);

/**
 * **As cores de estado do produto**, e o preenchimento de cada uma. O MOD não
 * as escolhe; sob um tema, o produto as deriva das superfícies dele (achado da
 * F8, 09/10: o fósforo de «juli fala» sumia sobre um painel claro).
 */
const CORES_DE_ESTADO = Object.freeze([
  { nome: "fosforo", token: "--seele-fosforo", fraco: "--seele-fosforo-fraco" },
  { nome: "azul", token: "--seele-padrao-azul", fraco: "--seele-azul-fraco" },
  { nome: "vermelho", token: "--seele-vermelho-alerta", fraco: "--seele-vermelho-fraco" },
]);

/** O quanto um preenchimento se afasta do fundo, e quanto do croma da cor ele leva. */
const PASSO_DO_PREENCHIMENTO = 0.122;
const CROMA_DO_PREENCHIMENTO = 0.23;

/** Uma cor `#rrggbb` em OKLab `[L, a, b]`. */
function oklabDe(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

/** OKLab para luz linear `[r, g, b]`, sem recortar. */
function luzDeOklab(L, a, b) {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

/**
 * A cor de luminosidade `L`, croma `C` e matiz `h` (OKLCH), como `#rrggbb`. O
 * croma **recua** até a cor caber no sRGB, e a luminosidade e o matiz ficam.
 */
function hexDeOklch(L, C, h) {
  const cabe = (c) => luzDeOklab(L, c * Math.cos(h), c * Math.sin(h)).every((v) => v >= -1e-6 && v <= 1 + 1e-6);
  let croma = C;
  if (!cabe(C)) {
    let baixo = 0;
    let alto = C;
    for (let i = 0; i < 30; i += 1) {
      const meio = (baixo + alto) / 2;
      if (cabe(meio)) baixo = meio;
      else alto = meio;
    }
    croma = baixo;
  }
  return "#" + luzDeOklab(L, croma * Math.cos(h), croma * Math.sin(h))
    .map((v) => {
      const x = Math.min(1, Math.max(0, v));
      const c = x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055;
      return Math.round(c * 255).toString(16).padStart(2, "0");
    })
    .join("");
}

/**
 * **O preenchimento de uma cor sobre um fundo**: o matiz da cor, uma parte do
 * croma dela, e a luminosidade do fundo um passo na direção da cor. O passo
 * **encolhe** até a cor alcançar `piso` sobre o preenchimento — num tema claro,
 * um preenchimento escuro demais faria o texto da cor sumir nele.
 */
function preenchimentoDe(cor, fundo, piso = 4.5) {
  const [L, a, b] = oklabDe(cor);
  const [L0] = oklabDe(fundo);
  const C = Math.hypot(a, b);
  const h = Math.atan2(b, a);
  const sentido = L >= L0 ? 1 : -1;
  for (let passo = PASSO_DO_PREENCHIMENTO; passo > 0; passo -= 0.004) {
    const candidato = hexDeOklch(L0 + sentido * passo, C * CROMA_DO_PREENCHIMENTO, h);
    if (contrasteEntre(cor, candidato) >= piso) return candidato;
  }
  return hexDeOklch(L0, C * CROMA_DO_PREENCHIMENTO, h);
}

/**
 * **Uma cor do produto sob as superfícies de um tema**, ou `null` quando
 * nenhuma luminosidade serve. Mantida, se já alcança `piso` sobre o fundo e o
 * painel; senão, o matiz fica e a luminosidade se move para longe das
 * superfícies, até o ponto mais próximo da cor do produto que alcança. A cor
 * sobre o próprio preenchimento não é conferida aqui: é o preenchimento que se
 * aproxima do fundo até ela alcançar (`preenchimentoDe`).
 */
function corDeEstadoPara(cor, fundo, painel, piso = 4.5) {
  const alcanca = (c) => contrasteEntre(c, fundo) >= piso && contrasteEntre(c, painel) >= piso;
  if (alcanca(cor)) return cor;
  const [L, a, b] = oklabDe(cor);
  const C = Math.hypot(a, b);
  const h = Math.atan2(b, a);
  const claras = (oklabDe(fundo)[0] + oklabDe(painel)[0]) / 2 > 0.6;
  let perto = L;
  let longe = claras ? 0 : 1;
  let achada = null;
  for (let i = 0; i < 40; i += 1) {
    const meio = (perto + longe) / 2;
    const candidata = hexDeOklch(meio, C, h);
    if (alcanca(candidata)) {
      achada = candidata;
      longe = meio;
    } else {
      perto = meio;
    }
  }
  return achada;
}

/**
 * **Os tons que o produto deriva do tema em vigor, e os pares que reprovam**
 * (rascunho da API 6, §9; tarefa 17e). `emVigor` é o tema dos MODs; o que ele
 * não define vem de `daRaiz`, a cor do produto. Sem nenhuma cor no tema, nada é
 * derivado: o produto fica como é.
 *
 * Devolve `{ tons: { token: cor }, pares: [{ frente, fundo, razao, piso }] }`,
 * com os pares que não alcançam o piso — os do MOD e, quando nenhuma
 * luminosidade serve, os das cores de estado.
 */
function tonsDoTema(emVigor, daRaiz) {
  const cores = ["fundo", "painel", "texto", "apagado", "acento"];
  if (!cores.some((nome) => typeof emVigor[nome] === "string")) return { tons: {}, pares: [] };
  const c = {};
  for (const nome of cores) c[nome] = String(emVigor[nome] ?? daRaiz(TEMA_DA_API[nome])).toLowerCase();
  const pares = [];
  for (const [frente, fundo, piso] of PARES_DO_TEMA) {
    const razao = contrasteEntre(c[frente], c[fundo]);
    if (razao < piso) pares.push({ frente, fundo, razao: Number(razao.toFixed(2)), piso });
  }
  // Uma cor que não carregou não vira recusa, nem tom: sem cor medida não há
  // medida, e derivar dela seria escrever na sessão um valor que não é cor.
  const medida = (...cs) => cs.every((cor) => COR_DO_TEMA.test(cor));
  const raiz = (token) => String(daRaiz(token)).toLowerCase();
  // **As superfícies exatas do produto recebem os tons do produto.** Os
  // `-fraco` foram escolhidos à mão sobre elas, e nenhuma fórmula os reproduz
  // (ΔE2000 de 3,2 a 4,2, medido na 17e): com o fundo e o painel do produto, o
  // preenchimento de uma cor do produto é o token dela, ΔE 0. Só o que depende
  // de uma cor que o MOD mudou é derivado.
  const doProduto = c.fundo === raiz(TEMA_DA_API.fundo) && c.painel === raiz(TEMA_DA_API.painel);
  const preenchimento = (cor, corDoProduto, tokenDoProduto) =>
    doProduto && cor === corDoProduto && medida(raiz(tokenDoProduto))
      ? raiz(tokenDoProduto)
      : preenchimentoDe(cor, c.fundo);
  const tons = {};
  if (medida(c.acento, c.fundo)) {
    tons["--seele-laranja-fraco"] = preenchimento(c.acento, raiz(TEMA_DA_API.acento), "--seele-laranja-fraco");
  }
  const superficies = medida(c.fundo, c.painel);
  for (const estado of CORES_DE_ESTADO) {
    const cor = raiz(estado.token);
    if (!superficies || !medida(cor)) continue;
    const derivada = corDeEstadoPara(cor, c.fundo, c.painel);
    if (!derivada) {
      pares.push({ frente: estado.nome, fundo: "painel", razao: Number(contrasteEntre(cor, c.painel).toFixed(2)), piso: 4.5 });
      continue;
    }
    tons[estado.token] = derivada;
    tons[estado.fraco] = preenchimento(derivada, cor, estado.fraco);
  }
  // **O segundo apagado do produto** (`--seele-osso-apagado`), que nenhum tema
  // escreve: no piso dos apagados, 3:1 sobre o fundo e o painel.
  // Recusado, o par leva o nome que o `v6.json` dá ao derivado
  // (`apagadoSecundario`, em `tema.derivados-pelo-produto.nomes`).
  const apagado = raiz("--seele-osso-apagado");
  if (superficies && medida(apagado)) {
    const segundo = corDeEstadoPara(apagado, c.fundo, c.painel, 3);
    if (segundo) tons["--seele-osso-apagado"] = segundo;
    else pares.push({ frente: "apagadoSecundario", fundo: "painel", razao: Number(contrasteEntre(apagado, c.painel).toFixed(2)), piso: 3 });
  }
  return { tons, pares };
}

/**
 * **O tema de uma região** (tarefa 17i, item 3): o da sessão, com as cores da
 * região por cima. O `fundo` da região vale também como `painel` — uma região
 * é um painel, e é dele que os contêineres tiram o fundo.
 */
function oTemaDaRegiao(emVigor, cores) {
  const daRegiao = { ...emVigor };
  delete daRegiao.regioes;
  for (const nome of CORES_DA_REGIAO) {
    if (typeof cores?.[nome] === "string") daRegiao[nome] = cores[nome];
  }
  if (typeof cores?.fundo === "string") daRegiao.painel = cores.fundo;
  return daRegiao;
}

/**
 * **A primeira região abaixo do piso**, na ordem dos pontos de código, ou
 * `null`: os pares conferidos com o tema da região (`oTemaDaRegiao`), pela
 * mesma tabela da sessão.
 */
function aRegiaoAbaixoDoPiso(emVigor) {
  if (!COR_DO_TEMA.test(corDaRaiz(TEMA_DA_API.fundo))) return null;
  const regioes = emVigor.regioes ?? {};
  for (const regiao of Object.keys(regioes).sort(porPontoDeCodigo)) {
    const { pares } = tonsDoTema(oTemaDaRegiao(emVigor, regioes[regiao]), corDaRaiz);
    if (pares.length) {
      return { regiao, pares: pares.map(({ frente, fundo, razao, piso }) => ({ frente, fundo, razao, piso })) };
    }
  }
  return null;
}

/** A recusa de uma região abaixo do piso, com o nome e os campos para o MOD. */
function recusaDaRegiaoAbaixoDoPiso({ regiao, pares }) {
  const recusa = new Error(`a região «${regiao}» não alcança os pisos: ${fraseDoPar(pares[0])}`);
  recusa.recusa = "contraste";
  recusa.camposDaRecusa = { regiao, pares };
  return recusa;
}

/** O que cada contêiner de região recebeu, para a troca seguinte tirar. */
const tokensDasRegioes = new Map();

/**
 * **As cores de cada região, no contêiner dela** (tarefa 17i, item 3): as
 * cores da região e os tons que o produto deriva delas (`tonsDoTema` sobre o
 * tema da região), escritos em cada nó de `REGIOES_DO_TEMA`. O que a troca
 * anterior escreveu sai antes: uma região que deixou o tema volta a herdar o
 * da sessão. No celular, a casca pode dar outros contêineres
 * (`CELULAR.conteineresDasRegioes`), e uma região que ela não tem não é pintada.
 *
 * **Os contêineres padrão são procurados dentro da sessão; os que a casca
 * declara, no documento todo** (pedido da F8, 10/10): no celular, o
 * `operador.barra` mora em AJUSTES (`#tela-server`), irmão da sessão, e a
 * casca o declara com o seletor completo. A saída é a mesma: a troca seguinte,
 * e a do fim da sessão, tiram o que foi escrito.
 */
function escreverAsRegioesDoTema(emVigor) {
  for (const [no, tokens] of tokensDasRegioes) {
    for (const token of tokens) no.style.removeProperty(token);
  }
  tokensDasRegioes.clear();
  const sessao = $("tela-sessao");
  if (typeof sessao?.querySelectorAll !== "function") return;
  const regioes = emVigor.regioes ?? {};
  for (const regiao of Object.keys(regioes)) {
    if (!Object.hasOwn(REGIOES_DO_TEMA, regiao) || !aCascaTemARegiao(regiao)) continue;
    const daRegiao = oTemaDaRegiao(emVigor, regioes[regiao]);
    const escrever = {};
    for (const nome of CORES_DA_REGIAO) {
      if (typeof regioes[regiao][nome] === "string") escrever[TEMA_DA_API[nome]] = daRegiao[nome];
    }
    if (typeof regioes[regiao].fundo === "string") escrever[TEMA_DA_API.painel] = daRegiao.painel;
    Object.assign(escrever, tonsDoTema(daRegiao, corDaRaiz).tons);
    // **A cor do texto, resolvida no contêiner** (achado da F8, 10/10): quem
    // está dentro e não declara cor herda a de `#tela-sessao`, já resolvida com
    // o token da sessão — numa região clara, um texto de contribuição saía a
    // 1,09:1. Declarada aqui, ela lê o texto da região; e sai junto com os
    // tokens, na troca seguinte. No contêiner que a casca declara também.
    escrever.color = `var(${TEMA_DA_API.texto})`;
    // **E o fundo, só quando a região o declara** (a orquestradora, 10/10).
    // Quatro contêineres são transparentes (`.linha-barra`, `#compositor-mods`,
    // `#form-mensagem`, `#lista-mensagens`), e o `fundo` de uma região neles
    // nunca apareceu: o tema era dado como aplicado e a tela não mudava. Uma
    // região que só muda o `texto` não escreve fundo nenhum, e cada contêiner
    // fica com o de hoje.
    if (typeof regioes[regiao].fundo === "string") {
      escrever["background-color"] = `var(${TEMA_DA_API.fundo})`;
    }
    const daCasca = typeof CELULAR === "object" ? CELULAR?.conteineresDasRegioes?.[regiao] : undefined;
    const seletores = Array.isArray(daCasca) ? daCasca : REGIOES_DO_TEMA[regiao];
    const onde = Array.isArray(daCasca) ? document : sessao;
    for (const seletor of seletores) {
      for (const no of onde.querySelectorAll(seletor)) {
        const tokens = tokensDasRegioes.get(no) ?? new Set();
        for (const [token, valor] of Object.entries(escrever)) {
          no.style.setProperty(token, valor);
          tokens.add(token);
        }
        tokensDasRegioes.set(no, tokens);
      }
    }
  }
}

/**
 * Escreve no contêiner da sessão o que os MODs de pé pediram, e só isso — e
 * avisa a aba DIAGNÓSTICO, que diz quem pediu o tema.
 *
 * O aviso é daqui porque o tema não passa pelo registro de contribuições nem
 * pela mídia, os dois avisos que redesenham «quem pinta cada lugar»: com a
 * aba aberta, o ESTILO pintava a sessão e a aba seguia dizendo «nenhum MOD usa
 * este lugar agora» (I-7 da revisão ampla do Plano 1D).
 */
function escreverOTemaDaSessao() {
  const sessao = $("tela-sessao");
  if (!sessao) return;
  const emVigor = new Map(Object.entries(oTemaEmVigor()));
  pintarOSeloDaPrevia();
  for (const [nome, token] of Object.entries(TEMA_DA_API)) {
    const valor = emVigor.get(nome);
    // Removida, e não reposta com a cor do produto: o recuo já está escrito em
    // `tela-sessao.css`, e repor aqui fixaria um valor por cima de quem, um dia,
    // escolher outro.
    if (valor) sessao.style.setProperty(token, valor);
    else sessao.style.removeProperty(token);
  }
  // **Os tons que o produto deriva do tema** (rascunho da API 6, §9): o
  // preenchimento do acento e as cores de estado, com o preenchimento de cada
  // uma, alcançando os pisos sobre as superfícies do tema. Sem tema, nada é
  // derivado, e os tokens do produto ficam.
  const { tons } = tonsDoTema(Object.fromEntries(emVigor), corDaRaiz);
  const derivaveis = [
    "--seele-laranja-fraco",
    "--seele-osso-apagado",
    ...CORES_DE_ESTADO.flatMap((estado) => [estado.token, estado.fraco]),
  ];
  for (const token of derivaveis) {
    if (tons[token]) sessao.style.setProperty(token, tons[token]);
    else sessao.style.removeProperty(token);
  }
  // **Os claros da pele da 0.19** (a letra das pastilhas MUDO e SURDO, sobre o
  // preenchimento do estado) seguem o tom derivado: o laranja-claro e o
  // azul-claro do produto são tons para o fundo negro, e sob um tema claro o
  // MUDO saía a 1,15:1 (`bancada/tema-claro-legivel.cjs`). Sob tema, o acento e
  // o azul derivado, que já alcançam os pisos; sem tema, os do produto.
  const claros = {
    "--seele-laranja-claro": tons["--seele-laranja-fraco"] ? emVigor.get("acento") : null,
    "--seele-azul-claro": tons["--seele-padrao-azul"] ?? null,
    // **A tinta sobre o acento cheio** (o primário, o ENVIAR, a tela escolhida
    // na CHAMADA). A da pele da 0.19 é um negro fixo, feito para o laranja do
    // produto: sob um tema claro, com o acento escuro, saía a 3,01:1 (bancada
    // do celular, `chamada` e `aba-conversa` no claro). Sob tema, a tinta é o
    // fundo do tema, que o contrato já põe a 4,5:1 do acento (`PARES_DO_TEMA`).
    "--seele-tinta-no-acento": tons["--seele-laranja-fraco"]
      ? (emVigor.get("fundo") ?? corDaRaiz(TEMA_DA_API.fundo)) : null,
  };
  for (const [token, valor] of Object.entries(claros)) {
    if (valor) sessao.style.setProperty(token, valor);
    else sessao.style.removeProperty(token);
  }
  escreverAsRegioesDoTema(Object.fromEntries(emVigor));
  // Os números viram medida com unidade **aqui**, e não no MOD: o que
  // atravessa a API é 8, e o que vai para a folha é `8px`. Um MOD que
  // mandasse a unidade mandaria uma string, e uma string é onde cabe o resto.
  for (const [nome, regra] of Object.entries(NUMEROS_DA_API)) {
    const valor = emVigor.get(nome);
    if (valor === undefined) sessao.style.removeProperty(regra.token);
    else sessao.style.setProperty(regra.token, `${valor}${regra.unidade}`);
  }
  for (const [nome, regra] of Object.entries(BANDEIRAS_DA_API)) {
    const valor = emVigor.get(nome);
    if (valor === undefined) sessao.style.removeProperty(regra.token);
    else sessao.style.setProperty(regra.token, valor ? regra.ligado : regra.desligado);
  }
  // As medidas saem pela mesma porta, e saem **juntas**: uma densidade é um
  // conjunto de números que só faz sentido inteiro.
  for (const [nome, escolhas] of Object.entries(MEDIDAS_DA_API)) {
    const escolhida = emVigor.get(nome);
    for (const [token, valor] of Object.entries(escolhas[escolhida] ?? {})) {
      sessao.style.setProperty(token, valor);
    }
    if (!escolhida) {
      for (const token of Object.keys(Object.values(escolhas)[0] ?? {})) {
        sessao.style.removeProperty(token);
      }
    }
  }
  if (typeof quemPintaEstaAVista === "function" && quemPintaEstaAVista()) desenharQuemPinta();
}

/**
 * **A cor do produto num token, lida da raiz** do documento, e não da sessão: a
 * raiz é o único lugar onde a cor do produto continua sendo a do produto com um
 * tema de pé. Lê e não escreve — o tema de um MOD não alcança a raiz (ADR 0049).
 */
function corDaRaiz(token) {
  return getComputedStyle(document.documentElement).getPropertyValue(token).trim();
}

/**
 * **O tema que ficaria em vigor alcança os pisos?** Devolve `true`, ou a frase
 * da recusa, com o par (rascunho da API 6, §9).
 *
 * Os pares são os de `PARES_DO_TEMA` — o texto, o apagado e o acento sobre o
 * fundo e o painel —, e as cores de estado que o produto deriva, quando nenhuma
 * luminosidade serve. O que o MOD não pediu é lido da raiz (`corDaRaiz`): ler
 * dali evita uma segunda cópia da palheta aqui dentro, que envelheceria sozinha.
 */
function oTemaAlcancaOsPisos(abaixo = []) {
  // Uma folha que não carregou não vira recusa: sem cor medida não há medida, e
  // inventar uma seria recusar um tema por um motivo que não aconteceu.
  if (!COR_DO_TEMA.test(corDaRaiz(TEMA_DA_API.fundo))) return true;
  const { pares } = tonsDoTema(oTemaEmVigor(), corDaRaiz);
  // Os pares abaixo do piso, para quem os quer inteiros (a prévia, 17g).
  abaixo.push(...pares.map(({ frente, fundo, razao, piso }) => ({ frente, fundo, razao, piso })));
  return pares.length === 0 ? true : fraseDoPar(pares[0]);
}

/**
 * **O selo da prévia** (rascunho da API 6, §9, B4): «prévia não publicada»,
 * enquanto alguma prévia vale nesta máquina. Do produto, nas cores do núcleo
 * (`--nucleo-*`, que o tema não alcança), e fora da sessão: quem olha a tela
 * sabe que o que vê não é o tema do servidor.
 */
function pintarOSeloDaPrevia() {
  const existente = document.getElementById?.("selo-da-previa") ?? null;
  if (!previasDoTema.size && !existente) return;
  const selo = existente ?? elemento("div", "selo-da-previa", "PRÉVIA NÃO PUBLICADA");
  if (!existente) {
    selo.id = "selo-da-previa";
    selo.setAttribute("role", "status");
    document.body.append(selo);
  }
  selo.hidden = previasDoTema.size === 0;
  // **De que superfície é cada prévia**, escrito no selo que as resume, e só
  // quando muda. Uma prévia que passa de uma superfície a outra do mesmo MOD
  // com os mesmos valores não muda mais nada no documento, e a casca do
  // celular, que põe o VER NA SESSÃO no diálogo da prévia, ficava no de antes
  // (D-estilo-1; decidido pela orquestradora em 21/10). No desktop, ninguém lê.
  const superficies = JSON.stringify([...previasDoTema].map(([mod, { superficie }]) => [mod, superficie]).sort());
  if (selo.dataset.superficies !== superficies) selo.dataset.superficies = superficies;
}

/** Tira a prévia de `modId`, se houver: o tema publicado volta, e o selo sai. */
function tirarAPreviaDoTema(modId) {
  if (previasDoTema.delete(modId)) escreverOTemaDaSessao();
}

/** O tema em vigor nesta sessão: o publicado, e as prévias por cima (17g). */
function oTemaEmVigor() {
  const emVigor = {};
  for (const seus of temaDosMods.values()) Object.assign(emVigor, seus);
  for (const { valores } of previasDoTema.values()) Object.assign(emVigor, valores);
  return emVigor;
}

/** Os pares do tema em vigor abaixo do piso, `[{ frente, fundo, razao, piso }]`. */
function paresDoTemaAbaixoDoPiso() {
  const abaixo = [];
  oTemaAlcancaOsPisos(abaixo);
  return abaixo;
}

function fraseDoPar({ frente, fundo, razao, piso }) {
  return `«${frente}» sobre «${fundo}» dá ${String(razao).replace(".", ",")}:1, `
    + `e o piso é ${String(piso).replace(".", ",")}:1`;
}

/** WCAG 2.1: a razão de contraste entre duas cores `#rrggbb`. */
function contrasteEntre(a, b) {
  const [claro, escuro] = [luminanciaRelativa(a), luminanciaRelativa(b)].sort((x, y) => y - x);
  return (claro + 0.05) / (escuro + 0.05);
}

/**
 * O que cada versão da API pode pedir ao anfitrião.
 *
 * Espelho de `seele_proto::mods::capacidades_da_api`, e conferido contra ele
 * por `a_casca_confere_as_mesmas_capacidades_que_o_nucleo` em
 * `tests/frontend.rs`.
 *
 * # Por que ela existe aqui, e não só no prelúdio
 *
 * O prelúdio monta `SeeleUI` sem os métodos que a versão do pacote não tem, e
 * isso é bom para quem escreve MOD: o erro acontece na linha que chama, com
 * pilha. **Não é uma fronteira.**
 *
 * A revisão de 20/09/2026 reproduziu o contorno: `seele.postar` continua lá, e
 * um pacote de API 3 que emita a mensagem `contribuir` diretamente era aceito.
 * O prelúdio é código que roda **dentro** do contexto do MOD — o comentário
 * dele já diz isso: «um MOD pode redefinir o que quiser depois dele».
 *
 * A conferência que vale é esta, no anfitrião, contra a versão que o manifesto
 * declarou e que o hash provou. Nunca contra um campo que o MOD envie: um MOD
 * não nomeia a própria versão.
 */
const CAPACIDADES_POR_API = Object.freeze({
  // A API 6, sem `regiao` e sem `cartoes` (decisão do dono de 08/10), na mesma
  // ordem de `capacidades_da_api(6)`: o teste espelho confere as duas.
  6: Object.freeze([
    "superficies", "contribuicoes", "estilos", "classes", "volume",
    "arquivo", "tema", "retrato", "eventos-da-tela", "aviso-do-servidor",
  ]),
  // A API 7 (0.17; `api/v7.json`, `capacidades_da_api(7)`): a 6 inteira, e as
  // `acoes` no fim — as ações que um MOD pede ao servidor com as permissões
  // dos cargos. O teste espelho confere a ordem.
  7: Object.freeze([
    "superficies", "contribuicoes", "estilos", "classes", "volume",
    "arquivo", "tema", "retrato", "eventos-da-tela", "aviso-do-servidor", "acoes",
  ]),
  // A API 8 (`api/v8.json`, `capacidades_da_api(8)`): a mesma lista da 7. O que
  // a 8 acrescenta é do manifesto (`plataformas`), e não algo que o MOD chame.
  8: Object.freeze([
    "superficies", "contribuicoes", "estilos", "classes", "volume",
    "arquivo", "tema", "retrato", "eventos-da-tela", "aviso-do-servidor", "acoes",
  ]),
  // A API 9 (`api/v9.json`, `capacidades_da_api(9)`): a lista da 8. O
  // `importar` é do poder do manifesto, e não da versão (`podePedir`).
  9: Object.freeze([
    "superficies", "contribuicoes", "estilos", "classes", "volume",
    "arquivo", "tema", "retrato", "eventos-da-tela", "aviso-do-servidor", "acoes",
  ]),
  // As 3, 4 e 5 saíram no corte (tarefa 13 do plano da F3), como os braços
  // delas em `capacidades_da_api`: este app não as executa, e quem as roda é a
  // linha do Servidor 0.15. Um pacote delas é recusado ao carregar.
});

/** Que capacidade cada mensagem exige. Ausente quer dizer «toda versão». */
const CAPACIDADE_DA_MENSAGEM = Object.freeze({
  tema: "tema",
  pedaco: "arquivo",
  "enviar-imagem": "volume",
  "soltar-arquivo": "arquivo",
  "superficie-criar": "superficies",
  "superficie-montar": "superficies",
  "superficie-atualizar": "superficies",
  "formulario-erros": "superficies",
  "superficie-classes": "superficies",
  "superficie-mostrar": "superficies",
  "superficie-ocultar": "superficies",
  "superficie-suja": "superficies",
  "superficie-titulo": "superficies",
  "superficie-fechar": "superficies",
  "superficie-descartar": "superficies",
  contribuir: "contribuicoes",
  "revogar-contribuicao": "contribuicoes",
  "atualizar-contribuicao": "contribuicoes",
  retrato: "retrato",
  acao: "acoes",
  // O túnel de jogo (API 8): a capacidade é do poder `porta` do manifesto, e
  // não da versão. `podePedir` a soma quando o MOD declara o poder.
  "tunel-entrar": "tunel",
  // `SeeleUI.salvar` (API 8 parte 6): do mesmo poder `porta`.
  salvar: "salvar",
  // O importador (API 9): a capacidade é do poder `importar`, como o `tunel`
  // é da `porta`. `podePedir` a soma quando o MOD declara o poder.
  "importar-dono": "importar",
  "importar-aceite": "importar",
  "importar-chave-pedir": "importar",
  "importar-chave-tem": "importar",
  "importar-chave-esquecer": "importar",
  "importar-buscar": "importar",
  "importar-cargo": "importar",
  "importar-canal": "importar",
  "importar-pessoa": "importar",
  "importar-historico": "importar",
  "importar-anexo": "importar",
  "importar-estado-ler": "importar",
  "importar-estado-gravar": "importar",
});

/**
 * Este pacote pode pedir isto?
 *
 * `api` vem de `mods_instalados`, que o lê do manifesto do pacote cujo hash
 * esta janela conferiu. **Um número que não está na tabela não pede nada** —
 * nem o que não exige capacidade. É o caso de um manifesto que não pôde ser
 * lido, e, desde o corte da API 6 (tarefa 13 do plano da F3), o das APIs 3, 4
 * e 5: medido, um pacote da 5 que emitisse `snapshot` direto lia o `Snapshot`
 * inteiro, porque o `snapshot` não exige capacidade e a tabela vazia não o
 * barrava. O manifesto dele já é recusado ao carregar; esta é a segunda porta.
 */
function podePedir(mod, tipo) {
  const daApi = CAPACIDADES_POR_API[Number(mod?.api)];
  if (!daApi) return false;
  const exigida = CAPACIDADE_DA_MENSAGEM[tipo];
  if (!exigida) return true;
  // **O `tunel` é do poder, e não da versão** (API 8): dois MODs da 8 têm
  // listas diferentes, e a lista por API continua a mesma. `poderes` vem de
  // `mods_instalados`, lido do manifesto do pacote cujo hash esta janela
  // conferiu — e nunca de um campo da mensagem.
  const tem = temOPoderPorta(mod) ? [...daApi, "tunel", "salvar"] : [...daApi];
  // **O `importar` também é do poder** (API 9), e pela mesma razão.
  if (temOPoderImportar(mod)) tem.push("importar");
  return tem.includes(exigida);
}

/**
 * **O bilhete de gesto** (API 8, `SeeleUI.tunel.entrar`): a prova de que uma
 * pessoa clicou, emitida pela casca no evento `botao` e conferida por ela antes
 * de qualquer `invoke`. O prelúdio apenas o carrega; o MOD que o guarde e use
 * depois, ou duas vezes, é recusado aqui — a fronteira é a casca, e não o
 * prelúdio, que o MOD alcança.
 *
 * Um só por instância: o clique mais novo vale, e o anterior deixa de valer.
 * Aleatório e de vida curta (2 s) porque o que ele autoriza é abrir uma porta
 * na máquina de quem clicou.
 *
 * @returns {string} O bilhete, para ir no evento.
 */
function emitirGesto(instancia) {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  const valor = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  instancia.gesto = { valor, ate: performance.now() + 2000 };
  return valor;
}

/**
 * Gasta o bilhete: **uso único** e dentro do prazo. Um bilhete que não é o
 * emitido não gasta o que está de pé (um MOD que erra o valor não derruba o
 * clique de quem usa); o certo, vencido ou não, é gasto.
 */
function gastarGesto(instancia, gesto) {
  const bilhete = instancia?.gesto;
  if (!bilhete || typeof gesto !== "string" || gesto !== bilhete.valor) return false;
  instancia.gesto = null;
  return performance.now() <= bilhete.ate;
}

/**
 * Este MOD declara o poder `porta`? Só ele recebe bilhetes e fecha túneis. Os
 * poderes nascem na API 8: um manifesto de API anterior com `poderes` é recusado
 * ao instalar, e aqui o número também é conferido — a segunda porta.
 */
function temOPoderPorta(mod) {
  return Number(mod?.api) >= 8 && Array.isArray(mod?.poderes) && mod.poderes.includes("porta");
}

/**
 * Este MOD declara o poder `importar`? O poder nasce na API 9: um manifesto de
 * API anterior com ele é recusado ao instalar, e aqui o número também é
 * conferido — a segunda porta, como em `temOPoderPorta`.
 */
function temOPoderImportar(mod) {
  return Number(mod?.api) >= 9 && Array.isArray(mod?.poderes) && mod.poderes.includes("importar");
}

/**
 * **O teto de uma resposta do importador ao MOD.** A fila de entrada do
 * executor tem 256 KiB (`BYTES_NA_FILA`, em `seele-motor`): uma resposta maior
 * não entra, e o MOD esperaria para sempre. Com folga para o que já estiver na
 * fila, a resposta vai até 192 KiB; acima, `grande-demais`, e o MOD pede menos
 * de uma vez (a página do Discord com 50, depois 25; emenda do plano).
 */
const TETO_DA_RESPOSTA_DO_IMPORTADOR = 192 * 1024;

/** Os nomes de chave do robô: `[a-z0-9-]`, de 1 a 32, sem `-` nas pontas. */
function nomeDeChaveDoImportadorValido(nome) {
  return typeof nome === "string" && /^[a-z0-9](?:[a-z0-9-]{0,30}[a-z0-9])?$/.test(nome);
}

/** As chaves do estado: `[a-z0-9-]`, de 1 a 64 (emenda do plano). */
function chaveDoEstadoValida(chave) {
  return typeof chave === "string" && /^[a-z0-9-]{1,64}$/.test(chave);
}

/** Um objeto comum (não lista, não nulo), ou a recusa `valor-invalido`. */
function objetoDoImportador(mod, tipo, valor) {
  if (!valor || typeof valor !== "object" || Array.isArray(valor)) {
    throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} sem um objeto`);
  }
  return valor;
}

/** Texto, ou a recusa `valor-invalido` com o campo. */
function textoDoImportador(mod, tipo, valor, campo, { opcional = false } = {}) {
  if (opcional && (valor === undefined || valor === null)) return null;
  if (typeof valor !== "string") {
    throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com «${campo}» que não é texto`, { campo });
  }
  return valor;
}

/** Número inteiro não negativo, ou a recusa `valor-invalido` com o campo. */
function inteiroDoImportador(mod, tipo, valor, campo, { opcional = false } = {}) {
  if (opcional && (valor === undefined || valor === null)) return null;
  if (!Number.isSafeInteger(valor) || valor < 0) {
    throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com «${campo}» que não é um inteiro`, { campo });
  }
  return valor;
}

/** Lista de textos, ou a recusa `valor-invalido` com o campo. */
function textosDoImportador(mod, tipo, valor, campo) {
  const lista = valor ?? [];
  if (!Array.isArray(lista) || lista.length > 64 || !lista.every((item) => typeof item === "string")) {
    throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com «${campo}» que não é uma lista de nomes`, { campo });
  }
  return lista;
}

/** Uma mensagem do passado, nos nomes do plano, conferida na forma. */
function mensagemDoImportador(mod, tipo, valor) {
  const m = objetoDoImportador(mod, tipo, valor);
  return {
    origem: textoDoImportador(mod, tipo, m.origem, "origem"),
    autor: inteiroDoImportador(mod, tipo, m.autor, "autor"),
    emSegundos: inteiroDoImportador(mod, tipo, m.emSegundos, "emSegundos"),
    corpo: textoDoImportador(mod, tipo, m.corpo, "corpo"),
    cita: textoDoImportador(mod, tipo, m.cita, "cita", { opcional: true }),
  };
}

/**
 * **O importador** (API 9, poder `importar`; plano do importador, §4):
 * atende os pedidos de `SeeleUI.importar` e devolve o valor da resposta.
 *
 * A casca confere a forma e o tamanho; o Rust confere o resto — o poder, o
 * aceite guardado para este pacote e este servidor, e o proprietário —, e a
 * recusa dele chega ao MOD pelo nome (`{ Recusado: { motivo } }`). As duas
 * janelas (o aceite e a chave) são do produto, em `camada-importar.js`.
 *
 * Os argumentos de cada `invoke` são escritos por extenso: é o que o guarda de
 * `tests/frontend.rs` lê para conferir com os parâmetros do comando.
 */
async function atenderOImportador(mod, instancia, m) {
  const tipo = m.tipo;
  const geracao = instancia.geracao;
  const carimbo = carimboDaInstancia(instancia) ? { carimbo: carimboDaInstancia(instancia) } : {};
  const alvo = {
    modId: mod.id,
    geracao,
    carimbo: carimbo.carimbo ?? null,
    // As origens do manifesto conferido, e nunca da mensagem.
    origens: Array.isArray(mod.origens) ? mod.origens : [],
  };
  // Uma janela recusada só reabre com um clique: sem isso, um MOD num laço
  // poria o aceite (ou o campo da chave) na frente de quem usa sem parar.
  instancia.importarPedeClique ??= { aceite: false, chave: false };
  const exigirOCliqueDepoisDeRecusar = (janela) => {
    if (!instancia.importarPedeClique[janela]) return;
    if (!gastarGesto(instancia, m.gesto)) {
      throw recusaAoMod(
        "fora-de-um-clique",
        `${mod.id}: ${tipo} depois de uma recusa, sem o bilhete de um clique`,
      );
    }
  };
  const abrirAJanela = async (janela, abrir) => {
    if (importadorOcupado()) throw recusaAoMod("ocupado", `${mod.id}: ${tipo} com outra janela do importador aberta`);
    exigirOCliqueDepoisDeRecusar(janela);
    // A janela sai com o MOD: se ele sair com ela aberta, ela fecha como
    // recusa. Fechada por resposta, a entrada sai da lista de descarte.
    const soltar = instancia.registrar?.(`${mod.id}: a janela do importador`, () => fecharOImportadorDoMod(mod.id));
    let sim = false;
    try {
      sim = await abrir();
    } finally {
      soltar?.esquecer?.();
    }
    instancia.importarPedeClique[janela] = !sim;
    return sim;
  };
  const jaAceito = async () => {
    const lido = await invoke("importar_aceite", { geracao, id: mod.id, ...carimbo });
    return lido?.aceito === true;
  };

  let valor;
  switch (tipo) {
    case "importar-dono": {
      const lido = await invoke("importar_dono", { geracao, id: mod.id, ...carimbo });
      valor = { dono: lido?.dono === true, cego: lido?.cego === true };
      break;
    }
    case "importar-aceite": {
      if (!(await jaAceito()) && !(await abrirAJanela("aceite", () => abrirOAceiteDoImportador(alvo)))) {
        throw recusaAoMod("recusado", `${mod.id}: o aceite do importador foi recusado`);
      }
      valor = { aceito: true };
      break;
    }
    case "importar-chave-pedir": {
      if (!nomeDeChaveDoImportadorValido(m.nome)) {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com um nome que não é [a-z0-9-] de 1 a 32`, { campo: "nome" });
      }
      // Sem aceite não há para que pedir: o Rust recusaria o guardar, e a
      // pessoa teria colado o código à toa.
      if (!(await jaAceito())) throw recusaAoMod("sem-aceite", `${mod.id}: ${tipo} sem o aceite guardado`);
      const guardada = await abrirAJanela("chave", () => abrirAJanelaDaChave(alvo, {
        nome: m.nome,
        titulo: typeof m.titulo === "string" ? m.titulo : "",
        explicacao: typeof m.explicacao === "string" ? m.explicacao : "",
      }));
      valor = guardada ? { guardada: true } : null;
      break;
    }
    case "importar-chave-tem":
    case "importar-chave-esquecer": {
      if (!nomeDeChaveDoImportadorValido(m.nome)) {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com um nome que não é [a-z0-9-] de 1 a 32`, { campo: "nome" });
      }
      if (tipo === "importar-chave-tem") {
        valor = (await invoke("importar_chave_tem", { geracao, id: mod.id, ...carimbo, nome: m.nome })) === true;
      } else {
        await invoke("importar_chave_esquecer", { geracao, id: mod.id, ...carimbo, nome: m.nome });
        valor = null;
      }
      break;
    }
    case "importar-buscar": {
      const url = textoDoImportador(mod, tipo, m.url, "url");
      // Só `https`: o Rust confere o host contra as origens do manifesto, e
      // um esquema sem cifra nem chega a ele.
      if (!url.startsWith("https://") || url.length > 2048) {
        throw recusaAoMod("fora-das-origens", `${mod.id}: ${tipo} com um endereço que não é https`);
      }
      const chave = textoDoImportador(mod, tipo, m.chave, "chave", { opcional: true });
      if (chave !== null && !nomeDeChaveDoImportadorValido(chave)) {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com um nome de chave que não é [a-z0-9-] de 1 a 32`, { campo: "chave" });
      }
      const esquema = textoDoImportador(mod, tipo, m.esquema, "esquema", { opcional: true });
      if (esquema !== null && !/^[A-Za-z]{1,16}$/.test(esquema)) {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com um esquema que não é uma palavra`, { campo: "esquema" });
      }
      valor = await invoke("importar_buscar", {
        geracao,
        id: mod.id,
        ...carimbo,
        url,
        ...(chave === null ? {} : { chave }),
        ...(esquema === null ? {} : { esquema }),
      });
      break;
    }
    case "importar-cargo": {
      const o = objetoDoImportador(mod, tipo, m.valor);
      const origem = textoDoImportador(mod, tipo, o.origem, "origem");
      const nome = textoDoImportador(mod, tipo, o.nome, "nome");
      const concede = textosDoImportador(mod, tipo, o.concede, "concede");
      const restringe = textosDoImportador(mod, tipo, o.restringe, "restringe");
      const posicao = inteiroDoImportador(mod, tipo, o.posicao ?? 0, "posicao");
      valor = await invoke("importar_cargo", { geracao, id: mod.id, ...carimbo, origem, nome, concede, restringe, posicao });
      break;
    }
    case "importar-canal": {
      const o = objetoDoImportador(mod, tipo, m.valor);
      if (o.tipo !== "texto" && o.tipo !== "voz") {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com «tipo» que não é texto nem voz`, { campo: "tipo" });
      }
      const origem = textoDoImportador(mod, tipo, o.origem, "origem");
      const nome = textoDoImportador(mod, tipo, o.nome, "nome");
      const limite = inteiroDoImportador(mod, tipo, o.limite ?? 0, "limite");
      const leituraExige = inteiroDoImportador(mod, tipo, o.leituraExige, "leituraExige", { opcional: true });
      const escritaExige = inteiroDoImportador(mod, tipo, o.escritaExige, "escritaExige", { opcional: true });
      valor = await invoke("importar_canal", {
        geracao, id: mod.id, ...carimbo, origem, nome, tipo: o.tipo, limite, leituraExige, escritaExige,
      });
      break;
    }
    case "importar-pessoa": {
      const o = objetoDoImportador(mod, tipo, m.valor);
      const origem = textoDoImportador(mod, tipo, o.origem, "origem");
      const nome = textoDoImportador(mod, tipo, o.nome, "nome");
      const figura = textoDoImportador(mod, tipo, o.figura, "figura", { opcional: true });
      valor = await invoke("importar_pessoa", {
        geracao, id: mod.id, ...carimbo, origem, nome, ...(figura === null ? {} : { figura }),
      });
      break;
    }
    case "importar-historico": {
      const o = objetoDoImportador(mod, tipo, m.valor);
      if (!Array.isArray(o.mensagens) || o.mensagens.length === 0) {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} sem mensagens`, { campo: "mensagens" });
      }
      const canal = inteiroDoImportador(mod, tipo, o.canal, "canal");
      const mensagens = o.mensagens.map((mensagem) => mensagemDoImportador(mod, tipo, mensagem));
      valor = await invoke("importar_historico", { geracao, id: mod.id, ...carimbo, canal, mensagens });
      break;
    }
    case "importar-anexo": {
      const o = objetoDoImportador(mod, tipo, m.valor);
      const url = textoDoImportador(mod, tipo, o.url, "url");
      if (!url.startsWith("https://") || url.length > 2048) {
        throw recusaAoMod("fora-das-origens", `${mod.id}: ${tipo} com um endereço que não é https`);
      }
      const canal = inteiroDoImportador(mod, tipo, o.canal, "canal");
      const mensagem = mensagemDoImportador(mod, tipo, o.mensagem);
      const nome = textoDoImportador(mod, tipo, o.nome, "nome");
      const tipoDoArquivo = textoDoImportador(mod, tipo, o.tipo, "tipo");
      const tamanho = inteiroDoImportador(mod, tipo, o.tamanho, "tamanho");
      valor = await invoke("importar_anexo", {
        geracao, id: mod.id, ...carimbo, canal, mensagem, url, nome, tipo: tipoDoArquivo, tamanho,
      });
      break;
    }
    case "importar-estado-ler":
    case "importar-estado-gravar": {
      if (!chaveDoEstadoValida(m.chave)) {
        throw recusaAoMod("valor-invalido", `${mod.id}: ${tipo} com uma chave que não é [a-z0-9-] de 1 a 64`, { campo: "chave" });
      }
      if (tipo === "importar-estado-ler") {
        const lido = await invoke("importar_estado_ler", { geracao, id: mod.id, ...carimbo, chave: m.chave });
        valor = typeof lido === "string" ? lido : null;
      } else {
        const texto = textoDoImportador(mod, tipo, m.texto, "texto");
        if (new TextEncoder().encode(texto).length > 8 * 1024) {
          throw recusaAoMod("grande-demais", `${mod.id}: ${tipo} com mais de 8 KiB`, { teto: 8 * 1024 });
        }
        await invoke("importar_estado_gravar", { geracao, id: mod.id, ...carimbo, chave: m.chave, texto });
        valor = null;
      }
      break;
    }
    default:
      throw recusaAoMod("tipo-desconhecido", `${mod.id}: o importador não conhece «${tipo}»`);
  }
  // **O que não cabe na fila do executor não sai**: recusado pelo nome, em vez
  // de uma resposta que nunca chega.
  const tamanho = new TextEncoder().encode(JSON.stringify(valor ?? null)).length;
  if (tamanho > TETO_DA_RESPOSTA_DO_IMPORTADOR) {
    throw recusaAoMod("grande-demais", `${mod.id}: a resposta de ${tipo} tem ${tamanho} bytes`, {
      tamanho,
      teto: TETO_DA_RESPOSTA_DO_IMPORTADOR,
    });
  }
  return valor;
}

/**
 * **A regra de `seele_proto::tunel::nome_valido`**: `[a-z0-9-]`, de 1 a 32, sem
 * `-` nas pontas. O nome vem do MOD e vai à faixa do produto e ao registro;
 * conferido aqui, antes de qualquer um dos dois, o que ele escreve é limitado.
 */
function nomeDeTunelValido(nome) {
  return typeof nome === "string" && /^[a-z0-9](?:[a-z0-9-]{0,30}[a-z0-9])?$/.test(nome);
}

/**
 * O carimbo da sessão a que a instância pertence, tirado **quando ela subiu**:
 * é por ele que os comandos de túnel se endereçam, e não pela vista de quando
 * rodam (na troca de vista a de agora é outra sessão). `null` sem vista.
 */
function carimboDaInstancia(instancia) {
  return instancia?.carimbo ?? null;
}

/**
 * O motivo de uma falha de `tunel_entrar` em kebab-case, para a faixa e o
 * registro: a recusa nomeada do Rust (`{ Recusado: { motivo } }`), o nome de
 * uma recusa da casca (`recusa`), ou `falhou`.
 */
function motivoDoTunel(falha) {
  if (typeof falha?.Recusado?.motivo === "string") return falha.Recusado.motivo;
  if (typeof falha?.recusa === "string") return falha.recusa;
  return "falhou";
}

/**
 * Diz à faixa do produto que uma entrada num túnel foi recusada, e por quê.
 * **A recusa chega a quem joga**, e não só ao MOD: a pessoa clicou em JOGAR e
 * está diante de um jogo sem porta; quem sabe o motivo é a casca, e calar seria
 * o defeito que este repositório mais paga.
 */
function dizerARecusaDoTunel(mod, nome, motivo) {
  globalThis.dispatchEvent(new CustomEvent("seele-tunel-recusado", {
    detail: { modId: mod.id, nome, motivo },
  }));
}

/**
 * Fecha os túneis de um MOD que saiu (desligado, sessão nova, saída). A
 * recusa `sessao-encerrada` é a esperada de uma sessão que já acabou — o
 * enlace derrubou os túneis ao sair —, e as outras vão ao `seele.log` e à
 * faixa, que **continua mostrando** o que não conseguiu fechar.
 */
function fecharOsTuneisDoMod(modId, carimbo) {
  const aviso = (detail) => globalThis.dispatchEvent(new CustomEvent("seele-tunel-mod-saiu", { detail }));
  // **Pelo carimbo da sessão do MOD**, explícito: `invoke` só põe o da vista
  // quando não há um, e na troca de vista o da vista é de outra sessão.
  invoke("tunel_sair_do_mod", { id: modId, ...(carimbo ? { carimbo } : {}) }).then(
    () => aviso({ modId, fechou: true }),
    (falha) => {
      const motivo = motivoDoTunel(falha);
      registrarNoAnfitriao(
        "tunel",
        `${modId}: não consegui fechar os túneis do MOD — ${motivo}`,
        // `sessao-encerrada` é a sessão do MOD que de fato acabou (o enlace
        // derrubou os túneis ao sair); qualquer outra recusa é um defeito.
        motivo === "sessao-encerrada" ? "info" : "aviso",
        modId,
      );
      aviso({ modId, fechou: false, motivo });
    },
  );
}

/**
 * Registra, na instância, o fecho dos túneis dela: sair da instância (pelo ciclo
 * único de `encerrar`) chama `tunel_sair_do_mod`. Só para o MOD com o poder
 * `porta`: os outros não têm túnel, e o comando seria ruído.
 */
function ligarOFechoDosTuneis(mod, instancia) {
  if (!temOPoderPorta(mod)) return;
  if (typeof vistaDaJanela?.sessao === "number") {
    instancia.carimbo = { sessao: vistaDaJanela.sessao, geracao: vistaDaJanela.geracao };
  }
  instancia.registrar(`${mod.id}: os túneis de jogo`, () => {
    fecharOsTuneisDoMod(mod.id, carimboDaInstancia(instancia));
  });
}

/**
 * O retrato que um MOD da API 6 lê (`SeeleUI.retrato()`), projetado do
 * `Snapshot` por lista branca (rascunho da API 6, §6; tarefa 4 do plano da F3).
 *
 * **Campo a campo, sem `...spread`, em todos os níveis.** A lista branca é a
 * lista do que se copia, e nunca a do que se apaga: um campo novo do `Snapshot`
 * nasce fora do retrato até alguém o escrever aqui. É o que deixa de fora o
 * veredito de conexão segura (`link_state`), a topologia da rede (`caminho`), os
 * aparelhos da máquina, as permissões (`may_*`) e a telemetria inteira — com o
 * `microfone_entrega_silencio_digital` do I-b, o estado de uma permissão de
 * privacidade do sistema. Toque, chamada, código e agenda da sala pessoal nunca
 * entram (o guarda 12).
 *
 * `casca` diz o que não está no `Snapshot`: `onde` (`computador` ou `celular`) e
 * as `regioes` que existem nesta casca agora.
 */
/** Nome público de um retrato específico; a tag e o alias ficam internos. */
function apelidoNoRetrato(id, legado, mapa) {
  const detalhe = mapa?.[String(id)];
  return Array.isArray(detalhe) && /^[0-9A-Z]{4}$/.test(detalhe[1])
    ? detalhe[0] : legado;
}

function projetarORetrato(snapshot, casca) {
  const s = snapshot ?? {};
  const lista = (valor) => (Array.isArray(valor) ? valor : []);
  return {
    eu: typeof s.me === "number" ? s.me : null,
    servidor: { nome: String(s.server ?? "") },
    pessoas: lista(s.presentes).map((p) => ({
      id: p.id,
      apelido: String(apelidoNoRetrato(p.id, p.nickname ?? "", s.identidades_apresentadas ?? {})),
      falando: p.speaking === true,
      mudo: p.muted === true,
    })),
    salas: lista(s.voice_rooms).map((sala) => ({
      id: sala.id,
      nome: String(sala.name ?? ""),
      limite: Number(sala.limit) || 0,
      pessoas: lista(sala.people).map((p) => p.id),
      minha: sala.occupied_by_us === true,
    })),
    canais: lista(s.channels).map((canal) => ({
      id: canal.id,
      nome: String(canal.name ?? ""),
      aberto: canal.open === true,
    })),
    onde: casca?.onde === "celular" ? "celular" : "computador",
    regioes: lista(casca?.regioes).map(String),
  };
}

/**
 * As regiões e camadas da API 6, na ordem do contrato (rascunho §3 e §5).
 *
 * `regioes`, no retrato, é a parte desta lista que **existe nesta casca agora**:
 * uma região entra quando o produto a monta (o ponto dela existe), e uma camada
 * quando o tipo de superfície existe. Dizer uma região que a casca ainda não
 * monta seria o retrato prometendo um lugar que recusa a contribuição.
 */
const REGIOES_E_CAMADAS_DA_API = Object.freeze([
  "redes", "servidor.navegacao", "operador.barra", "canal.cabecalho",
  "conversa.mensagem", "compositor", "pessoas.lista", "status.barra",
  "chamada.palco", "pagina", "dialogo", "folha", "aviso",
]);

/**
 * O que o retrato diz da casca: onde ela está e que regiões ela tem agora.
 *
 * **`onde` pergunta à casca do celular se ela está de pé**: o `CELULAR` só
 * existe quando o `celular-casca.js` achou a marca dele na raiz. Este arquivo é
 * do desktop e não lê a marca (o guarda `nenhum_arquivo_do_desktop_cita_a_marca`,
 * em `tests/celular.rs`). No computador não há `CELULAR` — o web app no PC usa a
 * casca de desktop (D-web-3) —, e o retrato diz `computador`.
 */
function cascaDoRetrato() {
  const pontos = typeof PONTOS_DE_CONTRIBUICAO === "object" ? PONTOS_DE_CONTRIBUICAO : {};
  const tipos = typeof TIPOS_DE_SUPERFICIE === "object" ? TIPOS_DE_SUPERFICIE : {};
  return {
    onde: typeof CELULAR === "object" && CELULAR !== null ? "celular" : "computador",
    regioes: REGIOES_E_CAMADAS_DA_API.filter((nome) =>
      (Object.hasOwn(pontos, nome) && aCascaTemARegiao(nome)) || Object.hasOwn(tipos, nome)),
  };
}

/**
 * **As regiões que esta casca tem** (rascunho da API 6, §11; tarefa 5, Step 8).
 * No computador, todas. No celular, as que a casca dele declarar em
 * `CELULAR.regioes`, e todas quando ela não declara. Na 0.16 a casca do
 * celular declara sete: o `status.barra` não existe nela, porque ela tira o
 * rodapé da telemetria (medido e decidido com a F8, 09/10). Uma casca futura
 * declara do mesmo jeito: uma região da API 7 numa casca 1.0, ou um executor
 * que não desenhe alguma.
 */
function aCascaTemARegiao(nome) {
  const declaradas = typeof CELULAR === "object" && CELULAR !== null && CELULAR.regioes instanceof Set
    ? CELULAR.regioes
    : null;
  return !declaradas || declaradas.has(nome);
}

/**
 * Quantas contribuições já foram avisadas de que a região delas não existe
 * nesta casca, por ponto — para a aba DIAGNÓSTICO. Desta sessão: o aviso
 * mora na contribuição, que sai com ela, e `encerrarOAmbienteDosMods` o zera.
 */
const regioesAusentesAvisadas = new Map();

/**
 * **Os identificadores de uma lista substituída que nenhuma linha usa**, por
 * ponto — quem não está, ou repetido (rascunho §3; tarefa 5, Step 5). Escrito
 * a cada desenho da lista (`quantosIgnorados`, em `tela-sessao.js`) e lido
 * pela aba DIAGNÓSTICO. **A medida do agora, e não uma soma**: a lista se
 * redesenha a cada retrato, e o mesmo identificador ignorado contaria de novo
 * a cada um.
 */
const identificadoresIgnorados = new Map();

/**
 * **Uma região que a casca não tem não some calada** (rascunho §11 e §7.1;
 * tarefa 5, Step 8). Devolve `true` quando a casca não tem a região — e quem
 * desenha não desenha —, avisando cada contribuição dela uma vez: o MOD recebe
 * o evento `contribuicao` com `motivo: 'regiao-ausente'`, e o `seele.log` a
 * linha. A contribuição continua registrada, e desenha se a região existir.
 */
function regiaoAusente(ponto) {
  if (aCascaTemARegiao(ponto)) return false;
  for (const contribuicao of contribuicoesDosMods.porHandle.values()) {
    if (contribuicao.ponto !== ponto || contribuicao.avisadaAusente) continue;
    contribuicao.avisadaAusente = true;
    regioesAusentesAvisadas.set(ponto, (regioesAusentesAvisadas.get(ponto) ?? 0) + 1);
    const instancia = contribuicao.instancia;
    if (instancia?.admite?.(geracaoDaSessao)) {
      donoDaRegiao({ id: contribuicao.mod, hash: instancia.hash }, instancia).falar({
        nome: "contribuicao", ponto, destino: contribuicao.alvo, motivo: "regiao-ausente",
      });
    }
    registrarNoAnfitriao(
      "recusa-de-mod",
      `${contribuicao.mod}: «${ponto}» não existe nesta casca, e a contribuição não aparece`,
      "aviso",
      contribuicao.mod,
    );
  }
  return true;
}

/**
 * **O que mudou na tela entre dois retratos** (rascunho da API 6, §7.2; tarefa 8
 * do plano da F3). Só o que mudou vem: `canal` e `sala` aparecem quando mudam,
 * `falando` quando o conjunto de quem fala muda, e `lugar` quando a casca muda
 * de forma (`onde` ou as `regioes`). O tamanho de cada região é da tarefa 5.
 */
function mudancasDaTela(antes, agora) {
  const aberto = (r) => r.canais.find((canal) => canal.aberto)?.id ?? null;
  const minha = (r) => r.salas.find((sala) => sala.minha)?.id ?? null;
  const falando = (r) => r.pessoas.filter((p) => p.falando).map((p) => p.id).sort((a, b) => a - b);
  const ids = (r) => new Set(r.pessoas.map((p) => p.id));
  const mudancas = { entraram: [], sairam: [], lugar: false };
  if (aberto(antes) !== aberto(agora)) mudancas.canal = aberto(agora);
  if (minha(antes) !== minha(agora)) mudancas.sala = minha(agora);
  const de = ids(antes);
  const para = ids(agora);
  mudancas.entraram = [...para].filter((id) => !de.has(id));
  mudancas.sairam = [...de].filter((id) => !para.has(id));
  if (JSON.stringify(falando(antes)) !== JSON.stringify(falando(agora))) mudancas.falando = falando(agora);
  mudancas.lugar = antes.onde !== agora.onde
    || JSON.stringify(antes.regioes) !== JSON.stringify(agora.regioes);
  return mudancas;
}

/**
 * **O ritmo da fala: no máximo 4 por segundo, e o conjunto mais novo sempre
 * chega** (rascunho da API 6, §7.2). Uma mudança que chega antes de 250 ms da
 * última saída espera, e a que chegar depois dela, na mesma espera, toma o
 * lugar — a sala com cinco pessoas trocando de vez não vira uma rajada, e
 * ninguém fica com o estado velho.
 *
 * O relógio, o agendador e a saída vêm de fora, para a bancada medir sem
 * esperar.
 */
function criarRitmoDaFala({ agora, agendar, soltar }) {
  const INTERVALO = 250;
  let ultima = -Infinity;
  let pendente = null;
  let esperando = false;
  const sair = () => {
    esperando = false;
    if (pendente === null) return;
    const falando = pendente;
    pendente = null;
    ultima = agora();
    soltar(falando);
  };
  return {
    mudou(falando) {
      pendente = falando;
      const falta = ultima + INTERVALO - agora();
      if (falta <= 0 && !esperando) {
        sair();
        return;
      }
      if (!esperando) {
        esperando = true;
        agendar(sair, Math.max(0, falta));
      }
    },
  };
}

/**
 * O aviso da metade de servidor de um MOD (`Event::ModAviso`), entregue às
 * janelas dele como o evento `servidor`, com a carga já lida (rascunho da API
 * 6, §7.3). Só à instância daquele MOD, e só se a API dela tem o aviso; uma
 * carga que não é JSON é dita no registro, e não entregue.
 */
function entregarOAvisoDoMod(aviso) {
  const instancia = modsCarregados.get(aviso?.mod_id);
  if (!instancia) return;
  const mod = { id: aviso.mod_id, api: instancia.api };
  if (!(CAPACIDADES_POR_API[Number(mod.api)] ?? []).includes("aviso-do-servidor")) return;
  let carga;
  try {
    carga = JSON.parse(aviso.carga);
  } catch {
    registrarNoAnfitriao("aviso-do-mod", `${mod.id}: um aviso com carga que não é JSON`, "aviso", mod.id);
    return;
  }
  donoDaRegiao(mod, instancia).falar({ nome: "servidor", canal: aviso.canal ?? null, carga });
}

/** O retrato da última vez que os MODs souberam da tela, e de que sessão. */
let retratoDosEventos = null;
let geracaoDosEventos = 0;

/**
 * **Alguém na sessão**, pelo retrato que os MODs leem (D-api-9): a citação
 * `daPessoa` com `pessoa` só cita quem o MOD vê presente. O retrato é o desta
 * sessão (`avisarOsModsDaTela` o guarda a cada desenho); de outra, ninguém.
 */
function pessoaEstaNaSessao(pessoaId) {
  if (geracaoDosEventos !== geracaoDaSessao || !retratoDosEventos) return false;
  return retratoDosEventos.pessoas.some((p) => String(p.id) === String(pessoaId));
}
let ritmoDaFala = null;

/** Cada MOD de pé cuja API tem os eventos da tela, com o dono dele. */
function modsQueOuvemATela() {
  const ouvem = [];
  for (const [id, instancia] of modsCarregados) {
    // Um MOD que ainda sobe (ou acabou de cair) pode estar no mapa sem instância:
    // ele não ouve a tela, e o desenho do retrato não estoura por causa dele.
    if (!instancia) continue;
    const mod = { id, api: instancia.api };
    if ((CAPACIDADES_POR_API[Number(mod.api)] ?? []).includes("eventos-da-tela")) {
      ouvem.push(donoDaRegiao(mod, instancia));
    }
  }
  return ouvem;
}

/**
 * **Os eventos da tela, a cada retrato novo** (rascunho da API 6, §7.2). Chamada
 * de onde a janela desenha um `Snapshot`; compara com o retrato de antes e fala
 * só o que mudou. O primeiro retrato de uma sessão não é mudança: o MOD lê o
 * retrato quando sobe.
 */
function avisarOsModsDaTela(snapshot) {
  // O tamanho das regiões, num quadro, depois do desenho: um MOD que acabou de
  // contribuir numa região sabe quanto cabe nela (`dizerOTamanhoDasRegioes`).
  agendarOTamanhoDasRegioes();
  const agora = projetarORetrato(snapshot, cascaDoRetrato());
  const antes = geracaoDosEventos === geracaoDaSessao ? retratoDosEventos : null;
  retratoDosEventos = agora;
  if (geracaoDosEventos !== geracaoDaSessao) {
    geracaoDosEventos = geracaoDaSessao;
    ritmoDaFala = criarRitmoDaFala({
      agora: () => Date.now(),
      agendar: (fn, ms) => setTimeout(fn, ms),
      soltar: (falando) => {
        for (const dono of modsQueOuvemATela()) dono.falar({ nome: "fala", falando });
      },
    });
  }
  if (!antes) return;
  const m = mudancasDaTela(antes, agora);
  const donos = modsQueOuvemATela();
  for (const dono of donos) {
    if (m.canal !== undefined) dono.falar({ nome: "canal", canal: m.canal });
    if (m.sala !== undefined) dono.falar({ nome: "sala", sala: m.sala });
    for (const id of m.entraram) dono.falar({ nome: "pessoas", entrou: id });
    for (const id of m.sairam) dono.falar({ nome: "pessoas", saiu: id });
    if (m.lugar) {
      const sessao = typeof $ === "function" ? $("tela-sessao") : null;
      dono.falar({
        nome: "lugar",
        onde: agora.onde,
        regioes: agora.regioes,
        largura: sessao?.clientWidth ?? 0,
        altura: sessao?.clientHeight ?? 0,
      });
    }
  }
  if (m.falando !== undefined && donos.length) ritmoDaFala?.mudou(m.falando);
}

/**
 * **O tamanho de cada região, dito a quem contribui nela**
 * (`eventos-da-tela.lugar`: «a região ou camada do MOD mudou de tamanho»; a
 * auditoria do `v6.json`, B9). Só o `chamada.palco` mandava `lugar` com
 * `regiao` (`dizerOTamanhoDoPalco`, em `tela-chamada.js`), e um MOD na barra
 * de baixo não sabia quanto cabia nela.
 *
 * As regiões de um lugar só: o contêiner onde a casca monta o ponto da região
 * (`CONTEINERES_DOS_PONTOS`, em `camada-mods.js`, aponta para os mesmos). A
 * `conversa.mensagem` fica de fora: ela se repete por mensagem, e não tem um
 * tamanho.
 *
 * Ao chegar e a cada mudança, como o palco: o que já foi dito, por MOD e
 * região, não se repete.
 */
const CONTEINERES_DAS_REGIOES = Object.freeze({
  "servidor.navegacao": "lista-mods-navegacao",
  "canal.cabecalho": "canal-cabecalho-mods",
  "compositor": "compositor-mods",
  "pessoas.lista": "roster-mods",
  "status.barra": "telemetria-mods",
  "operador.barra": "operador-mods",
  "redes": "trilha-mods",
});
const tamanhoDaRegiaoDito = new Map();

function dizerOTamanhoDasRegioes() {
  if (typeof contribuicoesDosMods !== "object") return;
  const casca = cascaDoRetrato();
  const vistos = new Set();
  for (const contribuicao of contribuicoesDosMods.porHandle.values()) {
    const regiao = contribuicao.ponto;
    const id = CONTEINERES_DAS_REGIOES[regiao];
    const instancia = contribuicao.instancia;
    if (!id || !instancia?.admite?.(geracaoDaSessao)) continue;
    if (!(CAPACIDADES_POR_API[Number(instancia.api)] ?? []).includes("eventos-da-tela")) continue;
    const chave = `${contribuicao.mod}|${regiao}`;
    if (vistos.has(chave)) continue;
    vistos.add(chave);
    const caixa = $(id);
    const largura = Math.round(caixa?.clientWidth ?? 0);
    const altura = Math.round(caixa?.clientHeight ?? 0);
    const medida = `${largura}×${altura}`;
    if (tamanhoDaRegiaoDito.get(chave) === medida) continue;
    tamanhoDaRegiaoDito.set(chave, medida);
    donoDaRegiao({ id: contribuicao.mod, hash: instancia.hash }, instancia).falar({
      nome: "lugar", onde: casca.onde, regioes: casca.regioes, largura, altura, regiao,
    });
  }
  // Quem saiu da região esquece o que foi dito: voltando, sabe de novo.
  for (const chave of [...tamanhoDaRegiaoDito.keys()]) {
    if (!vistos.has(chave)) tamanhoDaRegiaoDito.delete(chave);
  }
}

let tamanhoDasRegioesAgendado = false;
function agendarOTamanhoDasRegioes() {
  if (tamanhoDasRegioesAgendado || typeof requestAnimationFrame !== "function") return;
  tamanhoDasRegioesAgendado = true;
  requestAnimationFrame(() => {
    tamanhoDasRegioesAgendado = false;
    dizerOTamanhoDasRegioes();
  });
}

// O tamanho muda sem retrato novo: a janela, a coluna, o conteúdo da região.
if (typeof ResizeObserver === "function" && typeof document === "object") {
  const observador = new ResizeObserver(() => dizerOTamanhoDasRegioes());
  for (const id of Object.values(CONTEINERES_DAS_REGIOES)) {
    const caixa = document.getElementById(id);
    if (caixa) observador.observe(caixa);
  }
}

/**
 * **A recusa como o MOD a recebe**, ou `null` até a API 5.
 *
 * Na API 6, um nome de lista fechada, com os campos da recusa (rascunho da API
 * 6, §7.1; o K1-m3 da F5): a frase de tela é da tela, e um MOD não tem como ler
 * uma frase para decidir o que dizer. Até a 5 continua a frase, que é o que os
 * MODs publicados recebem — e por isso `null`, para quem chama manter o de
 * antes.
 *
 * - a recusa nomeada do Rust (`{ Recusado: { motivo } }`) chega como veio; um
 *   sufixo depois de `:` vira campo — `tipo-recusado:heic` é `erro:
 *   'tipo-recusado'` e `detectado: 'heic'`, `papel-nao-serve:imagem` é `papel:
 *   'imagem'`;
 * - um `Error` da casca que traga o nome em `recusa` chega com ele, e com os
 *   campos de `camposDaRecusa`, quando os tem (o `tipo-desconhecido` das
 *   superfícies leva `tipoPedido` e `tipos`);
 * - o resto é `falhou`, e o motivo vai ao registro, que quem chama já escreve.
 */
/**
 * **A lista fechada das recusas que um MOD da 6 recebe da janela** (o
 * `recusas` do `api/v6.json`, K1-m3; a auditoria do `v6.json`, B2).
 *
 * Conferida na fronteira, o `responder` de `atenderOMod`, por onde passa toda
 * resposta ao MOD. Um nome fora dela chega como `falhou`, sem os campos que
 * vieram junto, e o que veio vai ao `seele.log`. Antes, chegava como veio: o
 * prazo do enlace e o tipo que a API não conhece eram frases inteiras em
 * `e.erro`, e o MOD não tinha como reagir a uma frase. Um nome novo que alguém
 * esqueça de pôr aqui degrada para `falhou`, e é dito, em vez de virar uma
 * promessa que o `v6.json` não faz.
 */
const RECUSAS_AO_MOD = Object.freeze([
  // O genérico, e o que é da ponte: o prelúdio recusa os três primeiros cedo,
  // e a janela de novo.
  "falhou",
  "too-many-requests",
  "fila-cheia",
  "mensagem-grande",
  "tipo-desconhecido",
  "sessao-encerrada",
  // O volume e os arquivos (`recusas.volume`).
  "sem-espera",
  "tipo-recusado",
  "formato-desconhecido",
  "arquivo-grande-demais",
  "nao-gravei",
  "incompleto",
  "banco-indisponivel",
  "arquivo-nao-esta-de-pe",
  "arquivo-de-outro-mod",
  "arquivo-ilegivel",
  "caminho-invalido",
  "papel-nao-serve",
  "arquivos-demais-de-pe",
  // As superfícies e a prévia do tema (`recusas.superficies`,
  // `recusas.tema-pela-janela`).
  "chave-desconhecida",
  "valor-invalido",
  "regiao-desconhecida",
  "forma-desconhecida",
  "nos-recusados",
  "orcamento",
  "superficie-desconhecida",
  "sem-previa",
  "contraste",
  "teto-de-folhas",
  "teto-de-superficies",
  // As contribuições (`recusas.contribuicoes`, `RECUSAS_DAS_CONTRIBUICOES`).
  "ponto-desconhecido",
  "modo-recusado",
  "sem-alvo",
  "conteudo-invalido",
  "teto-de-contribuicoes",
  "teto-de-alvos",
  "contribuicao-ja-existe",
  "contribuicao-de-outro-mod",
  // O túnel de jogo (`recusas.tunel`, API 8): as da casca (`fora-de-um-clique`,
  // `so-no-app`) e as de `RecusaDeTunel` em kebab-case. `tipo-desconhecido` é o
  // do MOD que não declara o poder `porta`, e já está na lista da ponte.
  "fora-de-um-clique",
  "so-no-app",
  "sem-permissao",
  "acao-nao-declarada",
  "nao-existe",
  "servidor-antigo",
  "mod-sem-porta",
  "nome-tomado",
  "maquina-saiu",
  "tuneis-demais",
  "canais-esgotados",
  "porta-local-ocupada",
  "sem-resposta",
  "fora-do-aceite",
  // O importador (API 9, poder `importar`): as da casca (`recusado`,
  // `ocupado`, `grande-demais`), as dos comandos `importar_*` do Rust e as de
  // `RecusaDeImportacao` do servidor, em kebab-case. `so-o-dono` é das duas.
  "recusado",
  "ocupado",
  "mod-sem-importar",
  "so-o-dono",
  "sem-aceite",
  "fora-das-origens",
  "sem-chave",
  "grande-demais",
  "rede",
  "anexo-grande",
  "falta-a-chave",
  "origem-invalida",
  "nome-invalido",
  "canal-nao-existe",
  "cargo-nao-existe",
  "autor-nao-importado",
  "data-invalida",
  "figura-invalida",
  "servidor-cego",
]);

/**
 * Um `Error` da janela que chega ao MOD da 6 pelo nome: o `recusaParaOMod` lê o
 * `recusa` e os `camposDaRecusa`. A frase fica para o registro. Um nome fora da
 * lista fechada é defeito de quem escreveu, e lança na hora.
 */
/**
 * **A recusa de uma montagem que não coube inteira** (`nos-recusados`;
 * D-api-8): quantos, e a amostra do que foi — o motivo, e a `chave`, a forma,
 * a propriedade, o tipo ou a classe —, com a frase que vai ao `seele.log`.
 */
function recusaDosNos(superficie, recusados, frase) {
  const amostra = Array.isArray(superficie?.renderer?.amostraDeRecusados)
    ? superficie.renderer.amostraDeRecusados.map((recusa) => ({ ...recusa }))
    : [];
  return recusaAoMod("nos-recusados", `${recusados} ${frase}`, { recusados, amostra });
}

function recusaAoMod(nome, frase = nome, campos = undefined) {
  if (!RECUSAS_AO_MOD.includes(nome)) {
    throw new TypeError(`«${nome}» não está na lista fechada das recusas ao MOD`);
  }
  const erro = new Error(frase);
  erro.recusa = nome;
  if (campos) erro.camposDaRecusa = campos;
  return erro;
}

/**
 * A recusa que vai ao MOD da 6, conferida contra a lista fechada: fora dela, é
 * `falhou`, e o que veio vai ao registro.
 */
function recusaDaListaFechada(mod, tipo, carga) {
  const nome = String(carga?.erro ?? "");
  if (RECUSAS_AO_MOD.includes(nome)) return carga;
  registrarNoAnfitriao(
    "atender-mod",
    `${mod.id}: a recusa de «${tipo}» não está na lista fechada, e o MOD a recebe como falhou — ${nome}`,
    "aviso",
    mod.id,
  );
  return { erro: "falhou" };
}

function recusaParaOMod(mod, falha) {
  if (Number(mod?.api) < 6) return null;
  const SUFIXOS = { "tipo-recusado": "detectado", "papel-nao-serve": "papel" };
  const nome = typeof falha?.Recusado?.motivo === "string"
    ? falha.Recusado.motivo
    : typeof falha?.recusa === "string" ? falha.recusa : null;
  if (!nome) return { erro: "falhou" };
  const campos = falha?.camposDaRecusa;
  if (campos && typeof campos === "object") return { ...campos, erro: nome };
  const corte = nome.indexOf(":");
  const base = corte < 0 ? nome : nome.slice(0, corte);
  // **O tamanho e o teto** (API 8 parte 6): `arquivo-grande-demais:<t>:<teto>`
  // chega como `{ erro, tamanho, teto }`, e a tela do MOD diz os dois.
  if (base === "arquivo-grande-demais" && corte >= 0) {
    const [tamanho, teto] = nome.slice(corte + 1).split(":").map(Number);
    return { erro: base, tamanho, teto };
  }
  const campo = SUFIXOS[base];
  if (corte < 0 || !campo) return { erro: nome };
  return { erro: base, [campo]: nome.slice(corte + 1) };
}

/**
 * **A prévia do tema, pela janela de um MOD da 6** (rascunho §9, B4; tarefa
 * 17g). Sem `previa`, a recusa é `sem-previa`; com `valores: null`, a prévia
 * sai sem fechar a superfície; com valores, ela pertence à superfície
 * `superficie` (que tem de existir) e passa pelas mesmas tabelas e pisos. O
 * evento `tema` volta com `previa: true`, aplicado ou recusado com os pares.
 */
function aplicarAPreviaDoTema(mod, instancia, m) {
  if (m.previa !== true) {
    throw recusaDaSuperficie("sem-previa",
      "na API 6, o tema publicado é o que a metade de servidor declara (mundo.tema); "
      + "na janela, só a prévia: SeeleUI.tema(valores, { previa: true, superficie })", {});
  }
  if (m.valores === null || m.valores === undefined) {
    tirarAPreviaDoTema(mod.id);
    return;
  }
  const superficie = superficieDoMod(mod, instancia, m.superficie);
  // Uma vez por instância: a prévia sai com o MOD, como o tema dele.
  if (!previasComDono.has(instancia)) {
    previasComDono.add(instancia);
    instancia.registrar(`${mod.id}: a prévia do tema`, () => tirarAPreviaDoTema(mod.id));
  }
  try {
    aplicarOTemaDoMod(mod.id, m.valores, { previa: { superficie: superficie.chave } });
  } catch (falha) {
    if (falha?.recusa === "contraste") {
      // A região que recusou, quando foi uma (17i, item 3).
      const regiao = falha.camposDaRecusa?.regiao;
      dizerOTemaAoMod(mod.id, {
        estado: "recusado",
        ...(regiao === undefined ? {} : { regiao }),
        pares: falha.camposDaRecusa?.pares ?? [],
        previa: true,
      });
    }
    throw falha;
  }
  dizerOTemaAoMod(mod.id, { estado: "aplicado", previa: true });
}

/** As instâncias cuja saída já tira a prévia delas. */
const previasComDono = new WeakSet();

/**
 * Uma superfície fechou ou foi descartada: a prévia que era dela sai
 * (tarefa 17g). Chamada por `SuperficieDeMod`, pelo dono.
 */
function aoFecharASuperficieDaPrevia(modId, chave) {
  if (previasDoTema.get(modId)?.superficie === String(chave)) tirarAPreviaDoTema(modId);
}

/** Responde a uma mensagem de um MOD, e só ao que a API dele oferece. */
async function atenderOMod(mod, instancia, m) {
  if (!m || typeof m.n !== "number") return;

  // **A conferência vem antes do efeito, e não só antes da resposta** — etapa
  // E2, e o roteiro aponta a linha: «checar a instância antes de `pedido`,
  // `snapshot`, `regiao` ou `tema`; hoje a checagem de worker atual está em
  // `responder`».
  //
  // A diferença é a que separa recusar de desfazer. Conferindo só na resposta,
  // uma mensagem que chegasse durante a saída **desenhava a região**, **pedia
  // ao servidor** ou **escrevia o tema** — e só então descobria que não tinha
  // com quem falar. O efeito já tinha acontecido; o que se economizava era o
  // `postMessage`.
  //
  // Duas perguntas, e as duas precisam ser feitas: este worker ainda é o deste
  // MOD (ele pode ter sido trocado por um recarregamento), e a sessão dele
  // ainda é a de pé (ela pode ter acabado).
  //
  // `admite` responde as duas de uma vez: a instância está em `ativa` — e não
  // em `encerrando`, que é onde ela fica entre o pedido de parada e a
  // confirmação — e a geração dela é a de pé.
  const minhaInstancia = () => modsCarregados.get(mod.id) === instancia;
  const meu = () => minhaInstancia() && instancia.admite(geracaoDaSessao);

  const responder = (ok, carga) => {
    // **Só um nome da lista fechada chega ao MOD da 6** (a auditoria do
    // `v6.json`, B2): ver `RECUSAS_AO_MOD`.
    if (!ok && Number(mod?.api) >= 6) carga = recusaDaListaFechada(mod, m.tipo, carga);
    // Perguntada **de novo** aqui, e não herdada de cima: entre a conferência
    // de entrada e esta linha há `await`s, e a sessão pode ter acabado no meio
    // deles. Mandar o **valor** para uma instância encerrada é falar com quem
    // já saiu.
    if (meu()) {
      // O envelope **por último**: `tipo`, `n` e `ok` são da ponte, e uma
      // carga que trouxesse um deles trocaria a resposta por uma mensagem que
      // o executor não reconhece — o pedido do MOD esperaria para sempre. Foi
      // o que o `tipo` do tipo de superfície pedido fazia (tarefa 7, Step 1).
      instancia.executor.entregar({ ...carga, tipo: "resposta", n: m.n, ok });
      return;
    }
    // **Mas calar não é a alternativa.** Um pedido sem resposta deixa o MOD
    // esperando para sempre: `SeeleMods.request` é uma promessa, e ela não
    // rejeita sozinha. Medi isto no aplicativo nativo — o MOD parava na
    // segunda linha, vivo, mudo, sem nada no registro, e em três de seis
    // execuções. Recusar **não é admitir efeito**: é o contrário dele, e é a
    // única coisa que devolve o controle a quem escreveu o MOD.
    //
    // Só para a instância que ainda é a deste MOD: se outra já tomou o lugar,
    // esta não tem a quem responder.
    if (minhaInstancia()) {
      instancia.executor.entregar({
        tipo: "resposta",
        n: m.n,
        ok: false,
        erro: "sessao-encerrada",
      });
    }
  };
  if (!minhaInstancia()) {
    // **O último caminho calado, e ele é dito.** Aqui não há a quem responder:
    // outra instância já tomou o lugar desta, e falar com esta seria falar com
    // quem saiu. Mas o MOD que perguntou fica esperando para sempre, e quem
    // hospeda tem direito de saber que isso aconteceu — era o único vão do
    // caminho de um pedido que ainda não deixava rastro.
    registrarNoAnfitriao(
      "atender-mod",
      `${mod.id}: «${m.tipo}» chegou de uma instância que já não é a carregada`,
      "aviso",
      mod.id,
    );
    return;
  }
  if (!meu()) {
    responder(false, { erro: "sessao-encerrada" });
    return;
  }
  // **A capacidade é conferida aqui, antes do efeito.**
  //
  // O prelúdio omite o método, e isso é bom para quem escreve MOD — o erro
  // acontece na linha que chama. Não é uma fronteira: `seele.postar` continua
  // lá, e a revisão de 20/09/2026 reproduziu um pacote de API 3 emitindo
  // `contribuir` direto e sendo atendido.
  //
  // Contra `mod.api`, que é o que o manifesto do pacote conferido declarou, e
  // nunca contra um campo da mensagem.
  if (!podePedir(mod, m.tipo)) {
    // Dita também a quem hospeda: a resposta vai só ao MOD, e um pedido
    // recusado sem rastro no `seele.log` é o vão calado que
    // `registrarNoAnfitriao` existe para fechar.
    registrarNoAnfitriao(
      "atender-mod",
      `${mod.id}: «${m.tipo}» não existe na API ${mod?.api ?? "?"}`,
      "aviso",
      mod.id,
    );
    // Na 6, pelo nome, como o tipo de superfície que não é da API do pacote.
    responder(false, Number(mod?.api) >= 6 ? { erro: "tipo-desconhecido", tipoPedido: m.tipo } : {
      erro: `«${m.tipo}» não existe na API ${mod?.api ?? "?"}, que é a que este `
        + "pacote declara",
    });
    return;
  }
  try {
    switch (m.tipo) {
      case "pedido":
        responder(true, { valor: await pedirAoServidor(mod.id, m.canal, m.valor) });
        break;
      case "acao":
        // **A ação declarada** (API 7): o mesmo caminho do `pedido`, com o nome
        // da ação. A janela não confere se ela foi declarada nem quem a tem —
        // isso é do servidor, e a recusa dele chega ao MOD como a resposta.
        responder(true, { valor: await pedirAoServidor(mod.id, m.canal, m.valor, String(m.acao ?? "")) });
        break;
      case "retrato": {
        // Depois do `await`: a sessão pode ter acabado enquanto o estado vinha,
        // e entregá-lo daria ao MOD o de uma sessão que já não é a dele. Quem
        // responde é `responder`, que recusa nesse caso — **e recusar é
        // obrigatório**: um `return` calado aqui prendia o MOD para sempre (era
        // o caso do `snapshot`, que saiu com as APIs 3 a 5).
        const valor = projetarORetrato(await invoke("snapshot"), cascaDoRetrato());
        responder(true, { valor });
        break;
      }
      case "tema":
        // **A janela só faz prévia** (rascunho §9, B4; tarefa 17g): o tema
        // publicado é o que a metade de servidor declara (`mundo.tema`). O tema
        // que a janela aplicava para um MOD das APIs 3 a 5 saiu com o corte:
        // só um pacote da 6 chega aqui (`podePedir`).
        aplicarAPreviaDoTema(mod, instancia, m);
        responder(true, { valor: null });
        break;
      case "enviar-imagem":
        await invoke("enviar_imagem_mod", { geracao: geracaoDaSessao, id: mod.id, arquivo: m.arquivo, token: m.token });
        responder(true, { valor: null });
        break;
      case "pedaco": {
        const pedaco = await donoDaRegiao(mod, instancia).pedacoDoArquivo(m.arquivo, m.inicio);
        if (!meu()) {
          responder(false, { erro: "sessao-encerrada" });
          break;
        }
        responder(true, { valor: pedaco });
        break;
      }
      case "soltar-arquivo":
        await donoDaRegiao(mod, instancia).soltarArquivo(m.arquivo);
        responder(true, { valor: null });
        break;

      // ---- as superfícies (API 4) ----
      //
      // Todas síncronas: montar uma superfície é layout, e layout acontece
      // agora. O que é assíncrono aqui é o que vai à rede ou ao disco, e
      // nenhuma destas vai.
      case "superficie-criar":
        responder(true, {
          valor: superficiesDoMod(mod, instancia).criar(m.descricao),
        });
        break;
      case "superficie-montar": {
        const superficie = superficieDoMod(mod, instancia, m.superficie);
        const recusados = superficie.montar(m.arvore);
        // **Recusar em silêncio é o defeito que este repositório mais paga.**
        // A mesma regra da região, e pelo mesmo motivo: um MOD cuja árvore não
        // coube precisa saber disso onde ele a escreveu. **E saber o quê**
        // (`nos-recusados`; D-api-8): a conta e a amostra, e não um `falhou`
        // com o porquê só no `seele.log`. O que coube fica montado.
        if (recusados > 0) throw recusaDosNos(superficie, recusados, "nó(s) não couberam nos limites da superfície");
        responder(true, { valor: null });
        break;
      }
      case "superficie-atualizar": {
        // **Uma parte da superfície** (rascunho da API 6, §12; tarefa 7, Step
        // 5c). A chave que não existe e a parte que passa do orçamento são
        // recusadas pelo nome, antes de mexer na tela; o que não coube por
        // forma é dito como no `montar`.
        const superficie = superficieDoMod(mod, instancia, m.superficie);
        const recusados = superficie.atualizar(m.chave, m.arvore);
        if (recusados > 0) throw recusaDosNos(superficie, recusados, "nó(s) não couberam nos limites da superfície");
        responder(true, { valor: null });
        break;
      }
      case "formulario-erros":
        // A recusa do servidor de volta aos campos (rascunho da API 6, §5;
        // tarefa 7, Step 6b): uma chave que não existe recusa o pedido
        // inteiro, antes de marcar qualquer campo.
        superficieDoMod(mod, instancia, m.superficie).marcarErros(m.erros);
        responder(true, { valor: null });
        break;
      case "superficie-classes": {
        const superficie = superficieDoMod(mod, instancia, m.superficie);
        const recusados = superficie.declararClasses(m.classes);
        if (recusados > 0) throw recusaDosNos(superficie, recusados, "propriedade(s) de estilo não foram reconhecidas");
        responder(true, { valor: null });
        break;
      }
      case "superficie-mostrar":
        superficieDoMod(mod, instancia, m.superficie).mostrar();
        superficiesDoMod(mod, instancia).arrumarPalcos();
        responder(true, { valor: null });
        break;
      case "superficie-ocultar":
        superficieDoMod(mod, instancia, m.superficie).ocultar();
        superficiesDoMod(mod, instancia).arrumarPalcos();
        responder(true, { valor: null });
        break;
      case "superficie-suja":
        superficieDoMod(mod, instancia, m.superficie).marcarSuja(m.suja);
        responder(true, { valor: null });
        break;
      case "superficie-titulo": {
        const superficie = superficieDoMod(mod, instancia, m.superficie);
        superficie.titulo = String(m.titulo ?? "").slice(0, 120);
        if (superficie.tituloNo) superficie.tituloNo.textContent = superficie.titulo;
        // O nome acessível segue o título: o leitor de tela anuncia o que se vê.
        superficie.raiz?.setAttribute("aria-label", superficie.titulo || `Conteúdo de ${superficie.id}`);
        responder(true, { valor: null });
        break;
      }
      case "superficie-fechar":
        superficiesDoMod(mod, instancia).fechar(m.superficie, m.motivo);
        responder(true, { valor: null });
        break;
      case "superficie-descartar":
        superficiesDoMod(mod, instancia).descartar(m.superficie);
        responder(true, { valor: null });
        break;

      // ---- as contribuições (API 4) ----
      case "contribuir":
        responder(true, {
          valor: contribuicoesDosMods.registrar(mod, instancia, m.pedido),
        });
        break;
      case "revogar-contribuicao":
        // **Com o dono**, que vem daqui e não do corpo da mensagem: os handles
        // são sequenciais, e sem esta conferência um MOD revogava a
        // contribuição de outro. A revisão de 20/09/2026 reproduziu.
        responder(true, {
          valor: contribuicoesDosMods.revogar(m.handle, { id: mod.id, instancia }),
        });
        break;
      case "atualizar-contribuicao":
        // O dono vem daqui, como no `revogar`: um MOD não troca o conteúdo da
        // contribuição de outro (R7 do PERFIS; tarefa 5, Step 6).
        responder(true, {
          valor: contribuicoesDosMods.atualizar(m.handle, { id: mod.id, instancia }, m.conteudo),
        });
        break;
      // ---- o túnel de jogo (API 8, poder `porta`) ----
      case "tunel-entrar": {
        // **O nome é conferido antes de tudo**, pela regra do fio: o que o MOD
        // escolhe não vai à faixa nem ao registro sem caber nela. É o que o
        // servidor diria (`nao-existe`), dito aqui sem sair da casca.
        if (!nomeDeTunelValido(m.nome)) {
          throw recusaAoMod("nao-existe", `${mod.id}: tunel-entrar com um nome que não é [a-z0-9-] de 1 a 32`);
        }
        const nome = m.nome;
        // **O bilhete é conferido aqui, antes do `invoke`**: sem clique (ou com
        // o clique vencido, ou já gasto), nada vai ao Rust. O prelúdio só o
        // carrega. A recusa vai ao MOD e ao registro (o `catch` de baixo), e
        // **não à faixa**: sem clique, quem joga não pediu nada, e a faixa não é
        // um lugar onde um MOD escreve à vontade.
        if (!gastarGesto(instancia, m.gesto)) {
          throw recusaAoMod(
            "fora-de-um-clique",
            `${mod.id}: tunel-entrar sem o bilhete de um clique (sem ele, vencido ou já gasto)`,
          );
        }
        let aberta;
        try {
          aberta = await invoke("tunel_entrar", {
            geracao: instancia.geracao,
            id: mod.id,
            nome,
            ...(carimboDaInstancia(instancia) ? { carimbo: carimboDaInstancia(instancia) } : {}),
          });
        } catch (falha) {
          dizerARecusaDoTunel(mod, nome, motivoDoTunel(falha));
          throw falha;
        }
        if (!meu()) {
          // Entrou enquanto o MOD saía: o fecho dele já passou, e a porta que
          // acabou de abrir não tem mais dono.
          fecharOsTuneisDoMod(mod.id, carimboDaInstancia(instancia));
        } else {
          globalThis.dispatchEvent(new CustomEvent("seele-tunel-aberto", {
            detail: { modId: mod.id, nome, ...aberta },
          }));
        }
        responder(true, { valor: aberta.porta });
        break;
      }
      case "salvar": {
        // **`SeeleUI.salvar`** (API 8 parte 6; spec §6): como o túnel, só
        // dentro de um clique — o diálogo de salvar do sistema não abre sem a
        // pessoa ter pedido. O caminho fica com ela; o MOD recebe `{ bytes }`
        // ou `null` (cancelou).
        if (!gastarGesto(instancia, m.gesto)) {
          throw recusaAoMod(
            "fora-de-um-clique",
            `${mod.id}: salvar sem o bilhete de um clique (sem ele, vencido ou já gasto)`,
          );
        }
        const salvo = await invoke("salvar_do_mod", {
          geracao: instancia.geracao,
          id: mod.id,
          channel: Number(m.canal) || 0,
          payload: JSON.stringify(m.pedido ?? null),
          nome: String(m.nome ?? ""),
        });
        responder(true, { valor: salvo ?? null });
        break;
      }
      // ---- o importador (API 9, poder `importar`) ----
      //
      // Todos pelo mesmo atendente: a conferência da forma aqui, o aceite e o
      // proprietário no Rust. A chave do robô vai da janela do produto direto
      // ao Rust, e por isso nenhum destes leva valor de chave.
      case "importar-dono":
      case "importar-aceite":
      case "importar-chave-pedir":
      case "importar-chave-tem":
      case "importar-chave-esquecer":
      case "importar-buscar":
      case "importar-cargo":
      case "importar-canal":
      case "importar-pessoa":
      case "importar-historico":
      case "importar-anexo":
      case "importar-estado-ler":
      case "importar-estado-gravar":
        responder(true, { valor: await atenderOImportador(mod, instancia, m) });
        break;
      default:
        // **Recusado e nomeado.** Uma mensagem que a API não conhece não pode
        // ser ignorada: quem escreveu o MOD ficaria esperando para sempre uma
        // resposta que nunca vem, sem saber por quê. E a linha no registro diz
        // a quem hospeda que ela chegou e foi recusada.
        registrarNoAnfitriao(
          "atender-mod",
          `${mod.id}: a API de MODs não conhece «${m.tipo}»`,
          "aviso",
          mod.id,
        );
        responder(false, Number(mod?.api) >= 6
          ? { erro: "tipo-desconhecido", tipoPedido: m.tipo }
          : { erro: `a API de MODs não conhece «${m.tipo}»` });
    }
  } catch (falha) {
    // **O registro leva o motivo; a frase de tela fica com o MOD.**
    // `fraseDeErro` é a fronteira do produto com quem usa, e para um `Error`
    // da janela ela começa por «ALGO FALHOU E ESTE APP NÃO SABE EXPLICAR O
    // QUÊ»: no `seele.log`, isso punha um pedido de desculpas na frente do
    // motivo, e para uma variante da FFI que ela conhece, como `Refused`, uma
    // frase de tela no lugar do que o Rust disse. `motivoDaFalha` mora
    // em `mods-regiao.js`, que a página carrega antes deste arquivo; o que
    // ela ainda escreveria «[object Object]» — uma variante de struct que ela
    // não sabe ler — vai inteiro, em JSON.
    let motivo = motivoDaFalha(falha);
    if (motivo === "[object Object]") {
      try {
        motivo = JSON.stringify(falha) ?? motivo;
      } catch {
        /* um objeto com ciclo: fica o que havia, e o caminho segue */
      }
    }
    registrarNoAnfitriao("atender-mod", `${mod.id}: «${m.tipo}» falhou — ${motivo}`, "aviso", mod.id);
    responder(false, recusaParaOMod(mod, falha) ?? {
      erro: typeof fraseDeErro === "function" ? fraseDeErro(falha) : String(falha?.message ?? falha),
    });
  }
}

const modsCarregados = new Map();
let conferindoMods = false;
let ultimoErroDeMods = "";

// **O que aconteceu com cada MOD, por fase** — A06 da auditoria de 17/09.
//
// Tudo aqui dentro comunicava por `console.warn` e `console.error`: pacote
// ausente, hash divergente, catálogo recusado e script que não carregou. A
// gestão mostrava instalado e ligado, e nunca «carregado», «falhou» ou
// «incompatível». Quem usa ficava sem próximo passo, e num aplicativo
// empacotado o console não é lugar nenhum.
//
// A distinção que a auditoria pede está nos nomes: `carregado` quer dizer que
// os **bytes executaram**, e não que o MOD terminou de se inicializar — isso o
// MOD sabe e nós não, e prometer o segundo seria inventar.
const estadoDosMods = new Map();

/**
 * O que **este** servidor exige agora, por `id`.
 *
 * Separado de `estadoDosMods` porque responde outra pergunta. A fase diz o que
 * aconteceu com um MOD — carregou, faltou o pacote, veio outra versão. Esta
 * lista diz se ele é **obrigatório aqui**, que é o que a gestão precisa saber
 * para não oferecer a quem entrou um interruptor de desligar o que o servidor
 * exige: desligá-lo seria sair do conjunto acordado sem sair do servidor.
 *
 * Vazia fora de sessão, e por isso não guarda o que o último servidor exigia:
 * a exigência é de um destino, e não desta máquina.
 *
 * **Guarda o hash, e não só o identificador.** A gestão desenha uma linha para
 * o que o servidor exige e não está aqui — e sem o hash aquela linha diria «o
 * servidor exige este MOD» sem dizer *qual conteúdo*, que é a única coisa que
 * quem for instalá-lo precisa conferir.
 */
const modsExigidos = new Map();

/**
 * A identidade do conjunto que esta janela já tentou completar.
 *
 * **Uma tentativa por conjunto, e não uma por tique.** `carregarMods` roda a
 * cada quatro segundos; sem isto, um catálogo fora do ar viraria uma busca a
 * cada quatro segundos, para sempre, contra um servidor de outra pessoa.
 *
 * Zerada ao encerrar a sessão: entrar de novo é uma decisão nova de quem usa, e
 * é o gesto que pede «tente outra vez».
 */
let conjuntoJaBuscado = "";

/**
 * Põe de volta no disco o que **este mesmo conjunto** já autorizou.
 *
 * # Por que a conferência de identidade é a regra inteira
 *
 * O aceite autoriza um conjunto exato — o que estava escrito na tela quando a
 * pessoa disse sim. Buscar qualquer coisa que o servidor anuncie depois seria
 * ampliar aquele consentimento para uma lista que ninguém leu.
 *
 * Então só há busca quando a identidade anunciada agora é **igual** à que está
 * gravada para este destino. Diferente, não se busca nada: uma lista nova faz a
 * entrada falhar com a pergunta de sempre, que é onde ela pertence.
 */
async function buscarOQueFaltaSeJaFoiAceito(catalogo, ausentes, pedido) {
  // `alvoDaSessao` mora em `tela-sessao.js`, que carrega depois deste arquivo.
  // Na primeira chamada — a que roda no fim de `base.js` — ela ainda não
  // existe, e não existir aqui quer dizer «não há sessão», que é a resposta
  // certa de qualquer forma.
  const alvo = typeof alvoDaSessao === "function" ? alvoDaSessao() : null;
  if (!alvo || !catalogo.conjunto || conjuntoJaBuscado === catalogo.conjunto) return;

  let aceito = null;
  try {
    aceito = await invoke("aceite_de_mods", { alvo });
  } catch (falha) {
    console.warn("aceite deste destino:", falha);
    return;
  }
  if (aceito !== catalogo.conjunto || pedido?.obsoleto()) return;

  conjuntoJaBuscado = catalogo.conjunto;
  for (const m of ausentes) {
    if (pedido?.obsoleto()) return;
    anotarEstadoDoMod(m.id, "obtendo");
    try {
      // Obter, e não atualizar (lote X da F5, ADR 0045): o que este servidor
      // exige não muda o que exige o servidor que esta janela hospeda.
      await invoke("instalar_mod_do_catalogo", { id: m.id, versao: m.version, uso: "obter" });
    } catch (falha) {
      if (pedido?.obsoleto()) return;
      // **Visível, e não só no console.** A falha é de um MOD que o servidor
      // exige: sem frase, a sessão continuaria sem ele e a pessoa descobriria
      // pela cor que não mudou.
      anotarEstadoDoMod(m.id, "nao-obtive", typeof fraseDeErro === "function" ? fraseDeErro(falha) : String(falha?.message ?? falha));
    }
  }
}

/** Anota a fase de um MOD e avisa quem desenha. */
function anotarEstadoDoMod(id, fase, detalhe = "") {
  const antes = estadoDosMods.get(id);
  if (antes?.fase === fase && antes?.detalhe === detalhe) return;
  estadoDosMods.set(id, { fase, detalhe });
  globalThis.dispatchEvent(new CustomEvent("seele-mods-estado"));
}
/**
 * Em que lugar esta casca roda, no vocabulário do manifesto (`plataformas`, API 8).
 * O `invoke("plataforma")` responde `"web"` no navegador (`ponte-web.js`) e
 * `"macos"`, `"windows"` ou `"outro"` no app: tudo o que não é web é o app.
 */
function plataformaDaCasca(respostaDoInvoke) {
  return respostaDoInvoke === "web" ? "navegador" : "app";
}
/**
 * Este MOD do catálogo roda neste lugar? Sem `plataformas` — um servidor 0.18,
 * que não conhece a chave — é «roda nos dois», como sempre foi. Sem saber onde
 * estamos (`aqui` vazio) também não se recusa nada: recusar por não saber seria
 * tirar do jogo um MOD que talvez rode.
 */
function rodaAqui(modDoCatalogo, aqui) {
  const plataformas = modDoCatalogo?.plataformas;
  // `[]` lê-se como a chave ausente (as duas): o servidor não a grava, mas a
  // lista vazia dita «não roda em lugar nenhum» tiraria o MOD do jogo.
  if (!Array.isArray(plataformas) || plataformas.length === 0 || !aqui) return true;
  return plataformas.includes(aqui);
}
// A entrada não precisa esperar o relógio de quatro segundos. Se a consulta
// anterior ainda está em voo, termina com as guardas de geração de sempre e
// uma única nova conferência atende a vista atual.
let conferirModsAoTerminar = false;
function pedirCargaDosMods() {
  if (conferindoMods) { conferirModsAoTerminar = true; return; }
  carregarMods();
}
function terminarConferenciaDosMods() {
  conferindoMods = false;
  if (!conferirModsAoTerminar) return;
  conferirModsAoTerminar = false;
  if (geracaoDaSessao) queueMicrotask(pedirCargaDosMods);
}

async function carregarMods() {
  if (conferindoMods) return;
  conferindoMods = true;
  // **O carimbo do pedido: a geração e o destino de quando ele saiu.** Um
  // pedido em voo na troca A -> B volta com `disconnected` (a geração que ele
  // levava deixou de ser a de pé), e esse erro é da sessão que saiu: lido como
  // falha da sessão nova, aparecia «Não foi possível conferir os MODs» uma vez
  // a cada entrada num segundo servidor. Só o que comprovadamente já não é a
  // sessão vigente é descartado; erro da geração atual segue visível.
  const geracaoDoPedido = geracaoDaSessao;
  const alvoDoPedido = typeof alvoDaSessao === "function" ? alvoDaSessao() : null;
  const pedidoObsoleto = () => geracaoDoPedido !== geracaoDaSessao
    || alvoDoPedido !== (typeof alvoDaSessao === "function" ? alvoDaSessao() : null);
  // Depois de CADA `await`: o que volta de uma sessão que saiu não se aplica
  // na nova, nem o erro nem o sucesso. A saída em si já limpa o que é dela
  // (`encerrarOAmbienteDosMods`).
  const desistir = () => {
    if (!pedidoObsoleto()) return false;
    terminarConferenciaDosMods();
    return true;
  };
  let instalados;
  try {
    await invoke("snapshot");
    if (desistir()) return;
    instalados = await invoke("mods_instalados");
    if (desistir()) return;
    // Onde esta casca roda, perguntado uma vez por conferência. Quem não
    // responde fica sem lugar (`null`), e `rodaAqui` não recusa nada por isso.
    let aqui = null;
    try { aqui = plataformaDaCasca(await invoke("plataforma")); } catch (falha) {
      // Sem lugar nada é recusado, mas o motivo não morre calado.
      console.warn("plataforma:", falha);
    }
    if (desistir()) return;
    // Pelo caminho de dentro, e não pela API dos MODs: o `id` vazio é o
    // catálogo do próprio servidor, e não um MOD pedindo alguma coisa. Enquanto
    // isto passava por `globalThis.SeeleMods`, o produto dependia do objeto que
    // ele expunha aos MODs — e o ADR 0049 o tirou da janela.
    const catalogo = await pedirAoServidor("", 0, {});
    if (desistir()) return;
    if (!catalogo.ok) throw new Error("catalogue-refused");
    // O catálogo respondeu: a notícia de que ele não respondia deixou de valer.
    if (estadoDosMods.has("")) {
      estadoDosMods.delete("");
      globalThis.dispatchEvent(new CustomEvent("seele-mods-estado"));
    }
    // **Dois grupos, antes de qualquer conta de «o que falta».** O MOD que não
    // roda neste lugar continua exigido pelo servidor (entra em `modsExigidos`
    // e no aceite do conjunto), mas não está ausente: não há o que baixar nem
    // carregar, e dizer «sem pacote» mandaria instalar o que não serve aqui.
    const daqui = catalogo.mods.filter(m => rodaAqui(m, aqui));
    const deFora = catalogo.mods.filter(m => !rodaAqui(m, aqui));
    for (const [id, instancia] of modsCarregados) {
      if (!daqui.some(m => m.id === id)) {
        // Pelo ciclo único: `encerrar` põe a instância em `encerrando` antes de
        // qualquer espera, pede ao executor que pare, espera ele confirmar, e
        // só então descarta os recursos dela — a região entre eles.
        instancia?.encerrar().catch(() => {});
        modsCarregados.delete(id);
        // O que o host trocou para fora deste lugar sai pelo mesmo caminho,
        // mas a frase é a da plataforma, e não a de «deixou de exigir».
        if (!deFora.some(m => m.id === id)) anotarEstadoDoMod(id, "descarregado");
      }
    }
    // E o que voltou a bater deixa de ser notícia ruim: sem isto, um MOD que
    // aparecia como «outra versão» continuaria assim depois de instalado.
    for (const m of daqui) {
      const fase = estadoDosMods.get(m.id)?.fase;
      // «Só noutra plataforma» também passa: se o host mudou a marca, ou esta
      // casca é outra, a frase velha não pode ficar na tela.
      if (fase === "so-noutra-plataforma"
          || (["sem-pacote", "outra-versao"].includes(fase)
              && instalados.some(i => i.id === m.id && i.hash === m.hash))) {
        estadoDosMods.delete(m.id);
        globalThis.dispatchEvent(new CustomEvent("seele-mods-estado"));
      }
    }
    for (const m of deFora) {
      const onde = m.plataformas.includes("app") ? "app" : "navegador";
      anotarEstadoDoMod(m.id, "so-noutra-plataforma", `só funciona no ${onde}`);
    }
    // O conjunto exigido por este destino, como ele acabou de ser anunciado.
    // Reescrito por inteiro a cada volta: um MOD que saiu da exigência tem de
    // sair daqui junto, senão a gestão continua chamando de obrigatório o que
    // o servidor já soltou.
    modsExigidos.clear();
    for (const m of catalogo.mods) modsExigidos.set(m.id, m.hash);

    const ausentes = daqui.filter(active => !instalados.some(m => m.id === active.id && m.hash === active.hash));
    for (const m of ausentes) {
      // **Duas causas, duas frases.** Ter o id e não ter o hash é versão
      // diferente da exigida — e mandar «instale» quem já instalou é mandar
      // fazer de novo o que não resolve.
      const temOId = instalados.some(i => i.id === m.id);
      // O conteúdo exigido vai nas **duas** frases. Sem ele, «não está
      // instalado aqui» manda instalar sem dizer o quê: o catálogo pode ter
      // mais de uma versão, e instalar a errada dá a mesma tela de novo.
      anotarEstadoDoMod(
        m.id,
        temOId ? "outra-versao" : "sem-pacote",
        `o servidor exige o conteúdo ${m.hash.slice(0, 16)}…`,
      );
    }
    // **O que já foi aceito e sumiu do disco é buscado de volta.**
    //
    // Matriz de aceite do plano de 18/09: «aceite salvo e cache removido → o
    // fluxo obtém o hash exato antes de ficar pronto; falhas são visíveis».
    //
    // Até aqui isto valia só no caminho que passa pela tela de aceite. Quem já
    // tinha dito sim entrava direto, e se o pacote não estivesse mais no disco
    // — apagado pela manutenção local, ou numa máquina que trocou — a sessão
    // começava sem ele e ninguém dizia nada.
    await buscarOQueFaltaSeJaFoiAceito(catalogo, ausentes, { obsoleto: pedidoObsoleto });
    if (desistir()) return;

    const diagnostico = ausentes.map(m => m.id).join(", ");
    ultimoErroDeMods = diagnostico;
    instalados = instalados.filter(m => daqui.some(active => active.id === m.id && active.hash === m.hash));
  } catch (erro) {
    // **Antes de qualquer efeito**, até do `modsExigidos.clear()` logo abaixo:
    // erro tardio da sessão anterior não toca no estado da nova. A volta de
    // quatro segundos confere a sessão vigente.
    if (desistir()) return;
    const mensagem = String(erro);
    // Sem sessão não há exigência nenhuma de pé. Deixar a lista cheia faria a
    // gestão dizer «exigido por este servidor» depois de sair dele.
    if (modsExigidos.size > 0) {
      modsExigidos.clear();
      globalThis.dispatchEvent(new CustomEvent("seele-mods-estado"));
    }
    if (!mensagem.includes("NotConnected") && mensagem !== ultimoErroDeMods) {
      console.warn("Não foi possível conferir os MODs:", erro);
      ultimoErroDeMods = mensagem;
      // Sem sessão não há o que dizer: a lista de exigidos é do servidor, e
      // ninguém prometeu nada a conferir. Com sessão, a falha é notícia.
      anotarEstadoDoMod("", "catalogo-recusado", mensagem);
    }
    terminarConferenciaDosMods();
    return;
  }

  for (const mod of instalados) {
    if (!mod.client || modsCarregados.has(mod.id)) continue;
    if (estadoDosMods.get(mod.id)?.fase === "so-noutra-plataforma") continue;
    // Marcado **antes** do `await`: o laço roda a cada quatro segundos, e sem
    // isto dois tiques sobrepostos criariam dois workers do mesmo MOD.
    modsCarregados.set(mod.id, null);
    anotarEstadoDoMod(mod.id, "carregando");
    montarOMod(mod).catch((falha) => {
      console.error(`MOD ${mod.id}: não carregou`, falha);
      anotarEstadoDoMod(mod.id, "nao-carregou");
      modsCarregados.delete(mod.id);
    });
  }
  terminarConferenciaDosMods();
}

ligarControlesDaJanela();
carregarMods();
setInterval(carregarMods, 4000);
/**
 * Encerra o ambiente dos MODs desta sessão. **Um caminho só, e idempotente.**
 *
 * Antes isto morava dentro do ouvinte de `Ended`, e `Ended` só chega do outro
 * lado: a sala terminou, o enlace caiu, alguém foi moderado. **Sair por
 * vontade própria não emite `Ended`** — `Connection::disconnect` manda
 * `Shutdown`, e o laço responde `return false` sem avisar ninguém.
 *
 * O efeito era o que se via: o ESTILO escreve os tokens de tema em
 * `document.documentElement`, e `restore` só roda no descarte cooperativo. Quem
 * saía do servidor levava a cor dele para a entrada e para o launcher, e a
 * única forma de tirá-la era fechar o app.
 *
 * Chamado de todo caminho que sai: saída local, término remoto, queda,
 * expulsão. Chamar duas vezes é seguro e é o ponto — quem sai não precisa saber
 * se o outro lado também vai avisar.
 */
function encerrarOAmbienteDosMods(motivo = "sessao") {
  // **Revogar primeiro** — §5 do contrato, passo 1. A janela deixa de admitir
  // efeito em nome desta sessão **antes** de começar a desmontar: entre a
  // primeira linha e a última há mensagens de worker em voo, `await`s voltando
  // e um laço de quatro segundos que pode acordar no meio. Zerar aqui fecha
  // todos de uma vez, porque `daGeracaoDePe` passa a responder falso para tudo
  // o que a sessão anterior deixou pelo caminho.
  //
  // Idempotente: chamar de novo com zero não faz nada, e é o desfecho certo —
  // quem sai não precisa saber se o outro lado também vai avisar.
  geracaoDaSessao = 0;

  // **O tema sai com a sessão, agora.** Ele é desta sessão e de mais nenhuma:
  // sai antes de qualquer espera, e não quando o executor de cada MOD confirmar
  // que parou — até lá, a cor do servidor que acabou pintava o que viesse
  // depois. (Relato de 05/10/2026: um Mac entrou no servidor de um iPhone com
  // a personalização de outro servidor.)
  temaDosMods.clear();
  // E o do servidor, que o próximo retrato de outra sessão traz de novo, e as
  // prévias, que são desta sessão.
  temaDoServidorEmVigor = null;
  previasDoTema.clear();
  escreverOTemaDaSessao();
  // As contagens da aba DIAGNÓSTICO são desta sessão, como o que elas contam.
  regioesAusentesAvisadas.clear();
  identificadoresIgnorados.clear();

  // **O som para agora, e a saída de som do sistema fecha.** Cada instância
  // solta os tocadores dela só quando o executor confirma que parou — e a
  // confirmação tem prazo. Até lá, o som da sessão que acabou seguia tocando, e
  // o áudio da janela seguia segurando a saída do sistema aberta, que no macOS
  // impede o repouso (I-2 da revisão ampla do Plano 1D). O áudio é da janela,
  // e não de uma instância: ver `encerrarOSomDosMods`, em `mods-regiao.js`.
  encerrarOSomDosMods();

  for (const [, instancia] of modsCarregados) {
    // **Parar é do produto, e não um pedido ao MOD** — ADR 0049.
    //
    // Antes isto disparava `seele-mod-unload` e o MOD desmontava a si mesmo. Um
    // MOD que não implementasse o evento deixava temporizador, ouvinte, regra
    // de CSS e áudio de pé — e isso não era defeito dele: era o que «rodar na
    // página» significava.
    //
    // O ciclo é um só e é o da instância: `encerrando` antes de qualquer
    // espera, o executor parando, a confirmação, e então os recursos. **A
    // promessa não é esperada aqui**, e é deliberado: sair da sessão não pode
    // ficar preso num executor que demora a confirmar. Quem precisa saber se
    // acabou de verdade olha o estado da instância, que é o que a bancada faz.
    instancia?.encerrar().catch(() => {});
  }
  modsCarregados.clear();
  // Os MODs desta vista saem (fim da sessão ou troca de vista): a faixa limpa o
  // que mostrava, e relê o que está de pé na vista seguinte quando ela entra
  // (`entrarNaGeracao`). Não diz que a sessão acabou — na troca ela segue viva, e
  // os túneis dela fecham pelo descarregar dos MODs, pelo carimbo dela.
  // `motivo` diz à faixa por que as portas fecham: na troca de vista a sessão
  // segue viva e a faixa explica, em vez de a linha sumir calada.
  globalThis.dispatchEvent(new CustomEvent("seele-tuneis-limpar", { detail: { motivo } }));
  // A exigência é de um destino, e o destino acabou. Esperar o tique seguinte
  // deixaria a gestão dizendo «exigido por este servidor» por até quatro
  // segundos depois de a sessão ter terminado.
  modsExigidos.clear();
  // Entrar de novo é uma decisão nova, e é o gesto que pede «tente outra vez»:
  // uma busca que falhou não fica falhada para sempre.
  conjuntoJaBuscado = "";
  globalThis.dispatchEvent(new CustomEvent("seele-mods-estado"));
  // Passo 2 do §5: cancelar o que estava em curso e recusar o que chegar tarde.
  // O `clear` é o que garante o segundo — uma resposta que chegue depois não
  // acha mais o pedido, e a conferência de geração no ouvinte a recusaria de
  // qualquer forma.
  for (const p of pedidosDeMod.values()) { clearTimeout(p.timer); p.reject(new Error("disconnected")); }
  pedidosDeMod.clear();
}

listen("seele://event", ({ payload }) => {
  if (!payload?.Ended) return;
  encerrarOAmbienteDosMods();
});
