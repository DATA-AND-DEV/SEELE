// SEELE — a moderação (`#moderar`), camada sobre a operação.
//
// Os quatro verbos que a `specs/04-servidor-seele.md` dá ao Comandante e ao
// Operador: expulsar, banir, remover mensagem e mover pessoa. O Rust os tinha
// prontos e nada os chamava — o `EJETAR PLUG DO OPERADOR` do comp v2 está
// desenhado e desabilitado desde então, com um `title` dizendo que não havia o
// que chamar.
//
// ---- por que uma camada, e não uma tela ----
//
// Pela mesma razão que o alerta e a bateria são camadas: `specs/07` não deixa
// esta janela trocar a conversa por outra coisa, e moderar é uma decisão que se
// toma **olhando** para a sala. Uma tela cheia apagaria quem está falando no
// instante em que se decide o que fazer com alguém.
//
// ---- por que uma caixa, e não um botão na linha ----
//
// Expulsar e banir são irreversíveis **para quem sofre**: a sessão da pessoa
// acaba no meio do que ela fazia. Isso decide a forma: é preciso uma
// superfície larga o bastante para escrever a **consequência** antes de o ato
// sair, com o nome de quem vai sofrê-la dentro da frase.
//
// **Banir deixou de ser o ato que nenhuma tela desfaz** (protocolo 13, a mesa
// de texto da 1.0): `UnbanPerson` e `ListBans` são verbos, e esta camada tem a
// lista de banidos com o DESBANIR de cada um (`abrirBanidos`). Até a 0.19 um
// banimento só se desfazia por quem tinha acesso ao arquivo do servidor, à
// mão, no computador que o hospeda — e é o que continua valendo diante de um
// servidor de antes da 1.0, que não conhece os dois verbos: a frase do
// banimento diz qual dos dois casos é (`consequenciaDeBanir`).
//
// «Tem certeza?» não é confirmação: é uma pergunta que não acrescenta
// informação nenhuma a quem já apertou uma vez. Dizer o que vai acontecer é.
// Daí `armarAto`, por onde passam os verbos desta camada e mais nada — o
// DESBANIR inclusive: ele tem volta, e mesmo assim põe de novo dentro do
// servidor alguém que outra pessoa pôs para fora.
//
// ---- o que este arquivo não decide ----
//
// Se a pessoa pode. Os quatro booleanos do `Snapshot` (`may_kick`, `may_ban`,
// `may_remove_message`, `may_move_person`) dizem o que **oferecer**, e são
// quatro porque a `specs/04` enumera quatro permissões e um papel pode ter
// qualquer subconjunto delas. Esconder aqui é conveniência; quem nega é o
// servidor, e a `specs/08-seguranca.md` põe a segurança nessa recusa e não no
// botão escondido. Apertar sem a permissão volta como `NoticeRaised` com
// `PermissionDenied`, pelo mesmo caminho de qualquer outro aviso.

"use strict";

/** O ato armado, esperando confirmação. `null` quando não há nenhum. */
let atoArmado = null;
/**
 * O que avisar quando a caixa fechar, **seja qual for o desfecho**.
 *
 * Uma superfície de MOD acorda esta camada enquanto pergunta — ela é irmã do
 * ramo que o modal adormeceu — e precisa readormecê-la nos dois desfechos.
 * `executar` só cobre um deles: quem cancela não roda o ato.
 *
 * Nulo é o caso comum: quem não precisa não passa nada.
 */
let aoFecharACaixa = null;

/**
 * Para onde o foco volta quando a caixa fecha.
 *
 * Guardado como elemento e não como `id`, pela mesma razão que `focoDeVolta` em
 * `base.js`: metade dos controles que abrem esta caixa é desenhada pelo
 * JavaScript e não tem `id` nenhum — o botão de moderar de uma pessoa é
 * reconstruído a cada snapshot.
 */
let focoAntesDeModerar = null;

/**
 * Quem a porta nomeou, quando ela nomeou alguém. `null` quando se entrou pelo
 * alerta, que não sabe de quem está falando.
 */
let alvoPreferido = null;

/**
 * Se a caixa aberta tem uma escolha atrás da confirmação.
 *
 * Decide o que CANCELAR faz, e são coisas diferentes: cancelar um ato sobre uma
 * pessoa devolve à escolha de quem, e cancelar a remoção de uma mensagem fecha
 * — ali não há nada atrás, e voltar para um formulário de pessoas que ninguém
 * pediu seria a caixa inventando um passo.
 */
let caixaComEscolha = false;

/**
 * Se a caixa aberta é a da lista de banidos.
 *
 * Decide para onde o CANCELAR e o desfecho de um DESBANIR voltam: à lista, e
 * não à escolha de uma pessoa (que não foi por onde se entrou) nem para fora
 * da caixa — a confirmação de que o banimento saiu é a pessoa sair da lista.
 */
let caixaDosBanidos = false;

/**
 * A lista de banidos como o servidor a mandou, ou `null` enquanto a resposta
 * ao pedido desta abertura não chegou. Nunca a de uma abertura anterior: a
 * lista não se atualiza sozinha, e uma lista velha mostrada como a de agora
 * ofereceria desbanir quem já voltou.
 */
let banidosLidos = null;

/** O prazo da resposta do pedido de agora (`setTimeout`), ou zero. */
let prazoDosBanidos = 0;

/** Quanto se espera a lista antes de dizer que ela não chegou. */
const ESPERA_PELOS_BANIDOS_MS = 8000;

/** Quanto se espera a lista que responde a um DESBANIR antes de pedi-la. */
const ESPERA_PELO_DESBANIR_MS = 3000;

/** Onde cada pessoa está, por id, para as frases de consequência. */
const ondeEstaOPersono = new Map();

/**
 * As salas do servidor, como estavam quando a caixa abriu.
 *
 * Guardadas porque o destino de uma mudança depende de **quem** está escolhido:
 * a jaula em que a pessoa já está não é destino nenhum, e quem está escolhido
 * muda sem a caixa fechar. Uma cópia do instante da abertura e não uma leitura
 * a cada quadro — a lista por baixo é redesenhada duas vezes por segundo, e
 * refazer as opções nesse ritmo apagaria a escolha de quem está escolhendo.
 */
let salasDoServer = [];

/** Quantos dias vale cada opção de banimento. Vazio é para sempre. */
const SEGUNDOS_POR_DIA = 86400;

/**
 * Há algum verbo de moderação sobre gente nesta sessão?
 *
 * Os três que agem sobre uma pessoa. `may_remove_message` fica de fora de
 * propósito: quem só pode apagar mensagem não tem o que fazer nesta caixa, e
 * abri-la seria oferecer três controles apagados.
 */
function podeModerarPersonos(snapshot) {
  return Boolean(
    snapshot && (snapshot.may_kick || snapshot.may_ban || snapshot.may_move_person),
  );
}

/**
 * O botão que abre a moderação de uma pessoa, ou `null` quando não há o que
 * oferecer.
 *
 * Mora na linha de quem está dentro de uma sala de voz, que é o único lugar desta
 * janela que lista **todo mundo em toda sala**: o roster e a grade da chamada
 * mostram só a sala de voz ocupado, e moderar é justamente o que se faz com quem está
 * noutra sala.
 *
 * Nunca sobre si mesmo: expulsar-se é o `DESCONECTAR` do cabeçalho, banir-se
 * não é coisa que exista, e mover-se é o `ENTRAR NA SALA` da própria lista.
 */
function quemPodeSerModerado(pessoa, snapshot) {
  if (pessoa.is_self || !podeModerarPersonos(snapshot)) return null;
  return String(pessoa.id);
}

/**
 * O botão que tira uma mensagem da Linha, ou `null` quando não há o que
 * oferecer.
 *
 * Duas portas para o mesmo verbo, e a distinção é do servidor: apagar a
 * **própria** mensagem não pede permissão nenhuma, e a permissão da `specs/04`
 * diz «de outra pessoa». Por isso `mensagem.own` entra antes do booleano.
 */
function botaoDeRemoverMensagem(mensagem, pode) {
  if (!mensagem.own && !pode) return null;
  const botao = elemento("button", "moderar-remover", "Remover");
  botao.type = "button";
  botao.dataset.moderarMensagem = String(mensagem.id);
  botao.setAttribute(
    "aria-label",
    `Remover a mensagem de ${apelidoApresentado(mensagem.author, mensagem.author_nickname)} das ${relogio(mensagem.at_seconds)}`,
  );
  return botao;
}

/**
 * O botão que destrói uma sala de voz, ou `null` quando não há o que oferecer.
 *
 * `may_delete_rooms` e não `may_manage_voice_rooms`, e a diferença é a decisão inteira:
 * fazer uma sala é um erro que o servidor sobrevive, destruir uma acaba com o que
 * outra pessoa escreveu. A `specs/04-servidor-seele.md` enumera
 * `gerenciar_voice_rooms` e `administrar_server` separados justamente para que exista
 * um papel que ergue salas sem poder derrubá-las.
 *
 * ---- o último VoiceRoom vem desabilitado, e não escondido ----
 *
 * Um servidor sem VoiceRoom nenhum não tem onde falar, e o servidor recusa o pedido. Some
 * quem tem o objeto ausente — mover sem destino, moderar sem ninguém —, e aqui o
 * objeto existe: a sala está ali, e a razão de ela não poder ir embora é uma
 * coisa que se aprende lendo, não notando uma ausência.
 */
function botaoDeApagarVoiceRoom(voice_room, snapshot, ultimo) {
  if (snapshot.may_delete_rooms !== true) return null;
  // Um desenho de lixeira, e não um × de texto: o botão desabilitado da única
  // sala parecia um círculo vazio. O nome vai no `aria-label` e no `title`.
  const botao = elemento("button", "voice_room-apagar");
  botao.append(glifo("lixeira"));
  botao.type = "button";
  botao.dataset.apagarVoiceRoom = String(voice_room.id);
  botao.setAttribute("aria-label", `Apagar a sala de voz ${voice_room.name}`);
  botao.disabled = ultimo;
  botao.title = ultimo
    ? `${voice_room.name} é a única sala de voz do servidor. Crie outra antes de apagar esta.`
    : `Apagar ${voice_room.name} e tirar todo mundo de dentro`;
  return botao;
}

/**
 * O botão que destrói uma Linha, ou `null` quando não há o que oferecer.
 *
 * Sem o par desabilitado da sala de voz: a última Linha pode ir. Um servidor sem Linha
 * nenhuma continua sendo o que este produto é — a `specs/04-servidor-seele.md`
 * faz a Linha presa a uma sala de voz **opcional**, então uma sala de voz sem texto é
 * uma configuração que o produto já prevê. Sem VoiceRoom não há onde falar; sem
 * Linha há.
 */
function botaoDeApagarLinha(linha, snapshot) {
  if (snapshot.may_delete_rooms !== true) return null;
  const botao = elemento("button", "linha-apagar", "\u00d7");
  botao.type = "button";
  botao.dataset.apagarLinha = String(linha.id);
  botao.setAttribute("aria-label", `Apagar o canal ${linha.name}`);
  botao.title = `Apagar #${linha.name} e todas as mensagens`;
  return botao;
}

/**
 * O botão que renomeia uma Linha, ou `null` quando não há o que oferecer.
 *
 * **Ele nasceu de um relato, e o relato foi uma pergunta:** «onde eu renomeio a
 * sala? não devia ter um botão de um lápis embaixo do x?». Renomear um canal
 * existia desde a 0.10.1 e ficava no **título da barra de cima** — clicar no
 * nome do canal aberto —, que é longe do `×` e não se parece com nada. Quem é
 * dono do produto foi procurar e não achou.
 *
 * `may_manage_voice_rooms` e não `may_delete_rooms`, que é o par do `×` ao lado:
 * trocar o nome de um canal é um erro que se desfaz digitando de novo, destruí-lo
 * acaba com o que outra pessoa escreveu. A `specs/04-servidor-seele.md` separa
 * as duas permissões justamente para que exista quem arrume sem poder derrubar —
 * e por isso os dois botões aparecem e somem **independentes**.
 */
function botaoDeRenomearLinha(linha, snapshot) {
  if (snapshot.may_manage_voice_rooms !== true) return null;
  const botao = elemento("button", "linha-renomear");
  botao.type = "button";
  botao.dataset.renomearLinha = String(linha.id);
  // O botão é um desenho: um caminho SVG não é nome, e sem isto um leitor de
  // tela anuncia «botão» e nada mais.
  botao.setAttribute("aria-label", `renomear o canal ${linha.name}`);
  botao.title = `trocar o nome de #${linha.name}`;
  botao.append(glifo("lapis", "Renomear"));
  return botao;
}

/**
 * O segundo botão da caixa de alerta, que o comp desenha e o v2 deixou morto.
 *
 * A ambiguidade do rótulo do comp (Q6 do inventário — «ejetar o plug **do**
 * operador» tanto pode ser o ato sobre outra pessoa quanto a saída ordenada por
 * quem está aqui) se resolveu para o primeiro lado: quem quer sair tem
 * DESCONECTAR no cabeçalho, escrito, e é o que faz o que diz.
 *
 * O que ele **não** pode fazer é agir sobre um sujeito que o alerta não tem: um
 * `Notice` diz a severidade e o motivo, e nunca de quem ele é — é a mesma
 * lacuna que deixa as três células desta caixa vazias. Então ele é a porta, e
 * não o ato: abre a caixa onde se escolhe quem, e o rótulo passou a dizer isso.
 *
 * Desabilitado na marcação e ligado daqui, e a ordem importa: antes do primeiro
 * snapshot esta janela não sabe que permissões tem, e um botão que nasce
 * apertável promete o que talvez não possa cumprir.
 */
function atualizarPortaDoAlerta(snapshot) {
  const porta = $("alerta-ejetar");
  const pode = podeModerarPersonos(snapshot);
  porta.disabled = !pode;
  porOTitulo(porta, pode
    ? "Escolher quem, e o que fazer: expulsar, banir ou mover"
    : "Você não tem permissão para moderar neste servidor");
  // A outra porta desta camada anda com o mesmo retrato.
  atualizarPortaDosBanidos(snapshot);
}

/**
 * Se esta sessão pode ler a lista de banidos e desbanir.
 *
 * `may_ban`, e não outra permissão: quem pode pôr para fora é quem pode trazer
 * de volta, e é o que o servidor confere (`UnbanPerson` e `ListBans` pedem a
 * permissão de banir). E só num servidor que conhece os dois verbos
 * (`servidorTemAMesaDeTexto`, em `base.js`): num da 0.19 a porta não aparece,
 * em vez de abrir uma lista que nunca chega.
 */
function podeVerBanidos(snapshot) {
  return Boolean(snapshot && snapshot.may_ban) && servidorTemAMesaDeTexto(snapshot);
}

/** Mostra ou esconde a porta da lista de banidos, pelo retrato de agora. */
function atualizarPortaDosBanidos(snapshot) {
  const porta = $("abrir-banidos");
  porOEscondido(porta, !podeVerBanidos(snapshot));
  // Escrito uma vez: isto roda a cada retrato, e reescrever o mesmo texto
  // troca o nó de texto debaixo de quem o está lendo (pendência 63).
  if (porta.textContent !== FRASES_DOS_BANIDOS.abrir) {
    porta.textContent = FRASES_DOS_BANIDOS.abrir;
    porta.title = FRASES_DOS_BANIDOS.abrirDica;
  }
}

// ------------------------------------------------------------------- desenho

/**
 * Preenche a caixa a partir do snapshot: quem dá para moderar, para onde dá
 * para mover, e quais dos três verbos esta sessão pode usar.
 *
 * Escrito uma vez, ao abrir, e não a cada quadro. A tela por baixo redesenha
 * duas vezes por segundo; refazer as opções de um `<select>` nesse ritmo
 * apagaria a escolha de quem estava escolhendo.
 */
function desenharModeracao(snapshot) {
  ondeEstaOPersono.clear();
  salasDoServer = snapshot.voice_rooms;

  const quem = $("moderar-quem");
  const opcoes = [];
  for (const voice_room of snapshot.voice_rooms) {
    for (const pessoa of voice_room.people) {
      if (pessoa.is_self) continue;
      ondeEstaOPersono.set(String(pessoa.id), {
        nome: apelidoApresentado(pessoa.id, pessoa.nickname),
        voice_room: voice_room.name,
        voice_roomId: voice_room.id,
      });
      const opcao = elemento("option", null, `${apelidoApresentado(pessoa.id, pessoa.nickname)} — ${voice_room.name}`);
      opcao.value = String(pessoa.id);
      opcoes.push(opcao);
    }
  }
  repovoar(quem, opcoes);

  // Ninguém a moderar não é falha nem permissão que falta: é um servidor em que
  // todas as jaulas estão vazias, ou em que só você está dentro de uma. A frase
  // diz isso, e os três verbos somem — não ficam apagados, porque não há o que
  // explicar sobre um controle cujo objeto não existe.
  const ha = opcoes.length > 0;
  $("moderar-vazio").hidden = ha;
  $("moderar-sobre").hidden = !ha;
  if (ha) {
    // A porta que nomeou alguém pré-escolhe; a porta do alerta não nomeia
    // ninguém e cai na primeira pessoa da lista, que é o que um `<select>` faz.
    if (alvoPreferido && ondeEstaOPersono.has(alvoPreferido)) quem.value = alvoPreferido;
  }

  // Um verbo por permissão, e não os três por uma. `specs/04` enumera quatro
  // permissões e um papel pode ter qualquer subconjunto: quem só expulsa não vê
  // banir, e quem só move não vê nenhum dos dois.
  $("moderar-acao-expulsar").hidden = !snapshot.may_kick;
  $("moderar-acao-banir").hidden = !snapshot.may_ban;
  // Mover some também quando não há para onde: um servidor de uma jaula só não
  // tem destino, e um controle cujo objeto não existe é ruído, não lacuna.
  $("moderar-acao-mover").hidden = !snapshot.may_move_person || desenharDestinos() === 0;

  // **Os cargos da pessoa escolhida** (E6 da 0.17): a porta para a camada de
  // cargos, já na pessoa. Nasce uma vez, pelo script, porque a marcação desta
  // caixa é de outro dono; quem decide se ela pode mudar algo lá é o servidor,
  // e a camada diz o motivo de cada caixa desligada.
  if (typeof abrirCargos === "function" && !portaDosCargos) {
    portaDosCargos = elemento("div", "moderar-acao");
    portaDosCargos.append(elemento("span", "moderar-acao-titulo", "Cargos"));
    const botao = elemento("button", "moderar-verbo", FRASES_DOS_CARGOS.cargosDestaPessoa);
    botao.type = "button";
    botao.addEventListener("click", () => {
      const quem = quemEstaEscolhido();
      if (!quem) return;
      const opcoes = { pessoa: quem.id, aba: "pessoas" };
      if (typeof CASCA === "object" && CASCA.modaisDoServidor) {
        const campos = ["moderar-motivo", "moderar-para", "moderar-ate"]
          .map((id) => $(id)).filter(Boolean).map((campo) => [campo, campo.value]);
        const sessao = vistaDaJanela.sessao;
        fecharModeracao();
        return CASCA.modaisDoServidor.ajustes.abrirCargos(opcoes, async () => {
          if (sessao !== vistaDaJanela.sessao || $("tela-sessao").hidden) return;
          await abrirModeracao(quem.id);
          if (quemEstaEscolhido()?.id !== quem.id) return;
          for (const [campo, valor] of campos) {
            if (!campo.options || [...campo.options].some((o) => o.value === valor)) campo.value = valor;
          }
          if (focavel(botao)) botao.focus();
        });
      }
      fecharModeracao();
      abrirCargos(opcoes);
    });
    portaDosCargos.append(botao);
    $("moderar-sobre").append(portaDosCargos);
  }
}

/** A porta para os cargos da pessoa escolhida, criada na primeira abertura. */
let portaDosCargos = null;

/**
 * As jaulas para onde dá para mover quem está escolhido, e quantas são.
 *
 * A jaula em que a pessoa já está fica de fora: mover alguém para onde ela já
 * está não faz nada, e uma opção que não faz nada é uma opção que alguém vai
 * escolher — e depois vai perguntar por que não aconteceu nada.
 */
function desenharDestinos() {
  const escolhido = ondeEstaOPersono.get($("moderar-quem").value);
  const destinos = salasDoServer.filter((voice_room) => voice_room.id !== escolhido?.voice_roomId);
  repovoar(
    $("moderar-para"),
    destinos.map((voice_room) => {
      const opcao = elemento("option", null, `${voice_room.name} — ${voice_room.people.length}/${voice_room.limit}`);
      opcao.value = String(voice_room.id);
      return opcao;
    }),
  );
  return destinos.length;
}

/** Quem está escolhido agora, com o nome e a sala em que está. */
function quemEstaEscolhido() {
  const id = $("moderar-quem").value;
  const onde = ondeEstaOPersono.get(id);
  if (!onde) return null;
  return { id: Number(id), nome: onde.nome, voice_room: onde.voice_room };
}

// ------------------------------------------------------- armar e confirmar

/**
 * Põe um ato à espera de confirmação, com a consequência escrita.
 *
 * A frase é o argumento, e é obrigatória: um ato que chega aqui sem ela seria a
 * caixa perguntando «tem certeza?», que é a forma de confirmação que não
 * informa nada. Cada chamador escreve a sua, com o nome de quem sofre dentro.
 *
 * O foco pousa no CANCELAR de propósito. Para um ato que não se desfaz, a tecla
 * que já está debaixo do dedo tem que ser a que não faz nada.
 */
function armarAto(rotulo, consequencia, executar, titulo = null) {
  if (titulo) $("moderar-titulo").textContent = titulo;
  atoArmado = { rotulo, consequencia, executar };
  $("moderar-escolha").hidden = true;
  $("moderar-banidos").hidden = true;
  $("moderar-confirmacao").hidden = false;
  $("moderar-consequencia").textContent = consequencia;
  $("moderar-confirmar").textContent = rotulo;
  // Revelado aqui, e não só escondido em `abrirRecusa`: aquela é a única caixa
  // deste arquivo sem ato, e o botão que ela esconde tem que voltar para a
  // próxima que tiver um. Aqui porque é por onde os atos passam — todos.
  $("moderar-confirmar").hidden = false;
  $("moderar-fechar").hidden = true;
  $("moderar-cancelar").focus();
}

/** Desarma sem ter mandado nada. */
function desarmarAto() {
  atoArmado = null;
  // Da confirmação de um DESBANIR volta-se à lista, que é por onde se entrou.
  if (caixaDosBanidos) {
    mostrarOPainelDosBanidos();
    return;
  }
  if (!caixaComEscolha) {
    fecharModeracao();
    return;
  }
  $("moderar-confirmacao").hidden = true;
  $("moderar-fechar").hidden = false;
  $("moderar-erro").hidden = true;
  $("moderar-escolha").hidden = false;
  // O título da confirmação («Banir Lia?») volta a ser o da escolha.
  $("moderar-titulo").textContent = "Moderar uma pessoa";
  if ($("moderar-vazio").hidden) $("moderar-quem").focus();
  else $("moderar-fechar").focus();
}

// ---------------------------------------------------------------- navegação

/**
 * O estado do servidor agora, ou `null` quando não há sessão.
 *
 * Toda porta desta camada começa por aqui, e nenhuma delas desenha a partir do
 * que a lista de trás mostrava: a lista é redesenhada duas vezes por segundo, e
 * a sala de voz que estava na linha clicada pode ter deixado de existir entre o clique
 * e este quadro. Uma caixa escrita a partir da tela seria uma caixa sobre uma
 * sala que já não está lá.
 *
 * `NotConnected` sai calado. A sessão acabar enquanto alguém escolhia o que
 * fazer não é falha desta camada, e a tela de fim já está subindo por cima.
 */
async function lerSnapshot() {
  try {
    return await invoke("snapshot");
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("moderar:", falha);
    return null;
  }
}

/**
 * Abre a caixa. `alvo` é o id de quem a porta nomeou, ou `null`.
 *
 * O foco entra e o anúncio sai, como em toda troca de tela desta janela — uma
 * caixa modal que aparece sem levar o teclado junto deixa quem navega por
 * teclado no elemento de trás, apertando coisas que não estão mais na frente.
 */
async function abrirModeracao(alvo) {
  const snapshot = await lerSnapshot();
  if (!snapshot) return;

  focoAntesDeModerar = document.activeElement;
  alvoPreferido = alvo ?? null;
  $("moderar-fechar").hidden = false;
  caixaComEscolha = true;
  largarOsBanidos();
  atoArmado = null;
  $("moderar-titulo").textContent = "Moderar uma pessoa";
  $("moderar-confirmacao").hidden = true;
  $("moderar-fechar").hidden = false;
  $("moderar-escolha").hidden = false;
  $("moderar-erro").hidden = true;
  $("moderar-motivo").value = "";
  $("moderar-motivo-erro").hidden = true;
  desenharModeracao(snapshot);

  $("moderar").hidden = false;
  if ($("moderar-vazio").hidden) $("moderar-quem").focus();
  else $("moderar-fechar").focus();
  anunciar("Moderação. Escolha a pessoa e o que fazer com ela.");
}

/**
 * A caixa aberta já confirmando, para um ato que não precisa escolher ninguém.
 *
 * É o caminho da mensagem: quem foi clicado já é o objeto, e uma lista de
 * pessoas no meio do caminho seria uma pergunta já respondida.
 */
function abrirConfirmacao(titulo, consequencia, rotulo, executar, aoFechar = null) {
  focoAntesDeModerar = document.activeElement;
  alvoPreferido = null;
  caixaComEscolha = false;
  largarOsBanidos();
  // **Quem abriu pode precisar saber que a caixa fechou**, e não só que o ato
  // rodou. Uma superfície de MOD acorda esta camada enquanto pergunta — ela é
  // irmã do ramo que o modal adormeceu — e precisa readormecê-la nos **dois**
  // desfechos: confirmou e cancelou. Sem isto, cancelar deixava a camada de
  // moderação alcançável por trás de um modal que continuava aberto.
  //
  // Opcional, e nulo é o caso comum: quem não precisa não passa nada.
  aoFecharACaixa = typeof aoFechar === "function" ? aoFechar : null;
  $("moderar-titulo").textContent = titulo;
  $("moderar-erro").hidden = true;
  $("moderar").hidden = false;
  armarAto(rotulo, consequencia, executar);
  anunciar(consequencia);
}


/**
 * A caixa aberta dizendo por que **não** vai perguntar nada.
 *
 * Existe por causa de um caso só, e é o caso que decide a honestidade desta
 * tela: a contagem de uma Linha não chegou. Sem os três números não há versão
 * honesta da confirmação — o que sobraria é «apagar a Linha?», que é a pergunta
 * que não informa nada e treina a apertar duas vezes.
 *
 * Então nada é armado. A caixa aparece com a frase e um botão de fechar, e o
 * ato não existe: não há `atoArmado`, logo o CONFIRMAR não tem o que rodar, e
 * ele sai da frente para não haver o que apertar por engano.
 */
function abrirRecusa(titulo, frase) {
  focoAntesDeModerar = document.activeElement;
  alvoPreferido = null;
  caixaComEscolha = false;
  largarOsBanidos();
  atoArmado = null;
  $("moderar-titulo").textContent = titulo;
  $("moderar-escolha").hidden = true;
  $("moderar-confirmacao").hidden = false;
  $("moderar-consequencia").textContent = frase;
  $("moderar-confirmar").hidden = true;
  $("moderar-fechar").hidden = false;
  $("moderar-erro").hidden = true;
  $("moderar").hidden = false;
  $("moderar-cancelar").focus();
  anunciar(frase);
}

/** Fecha e devolve o teclado a quem abriu. */
function fecharModeracao() {
  $("moderar").hidden = true;
  // **Antes de devolver o foco**: quem avisar pode precisar readormecer esta
  // camada, e devolver o foco a um nó inerte não devolve nada.
  const avisar = aoFecharACaixa;
  aoFecharACaixa = null;
  if (avisar) {
    try {
      avisar();
    } catch (falha) {
      console.warn("aviso de fechamento da confirmação:", falha);
    }
  }
  atoArmado = null;
  alvoPreferido = null;
  caixaComEscolha = false;
  largarOsBanidos();
  $("moderar-confirmacao").hidden = true;
  $("moderar-fechar").hidden = false;
  $("moderar-escolha").hidden = false;
  $("moderar-erro").hidden = true;
  // A mesma conferência de `voltarParaTela`: o botão que abriu esta caixa pode
  // ter sido arrancado pelo redesenho da lista enquanto ela estava aberta, e
  // `focus()` num nó fora da árvore não faz nada e não avisa.
  if (focavel(focoAntesDeModerar)) focoAntesDeModerar.focus();
  else $("tela-sessao").focus();
  focoAntesDeModerar = null;
}

/**
 * Some sem devolver ninguém, e sem tocar no foco.
 *
 * Para quem já está trocando de tela por cima: a sessão pode acabar com a caixa
 * aberta — é justamente quem está moderando que um operador de cima derruba — e
 * `mostrarFim` escolhe a tela seguinte por conta própria. Devolver o foco ao
 * botão de trás ali seria pô-lo numa tela que acabou de ser escondida, e deixar
 * a caixa aberta a faria reaparecer sobre a **próxima** sessão, armada com um
 * ato sobre alguém de um servidor que já ficou para trás.
 *
 * Mesma razão e mesma forma que `abandonarServer` e `abandonarChamada`.
 */
function abandonarModeracao() {
  $("moderar").hidden = true;
  atoArmado = null;
  // O aviso de fechamento é esquecido, e não chamado: quem o registrou está
  // sendo descartado junto — a sessão acabou. Chamá-lo faria uma superfície
  // que já saiu tentar readormecer uma camada que já sumiu.
  aoFecharACaixa = null;
  alvoPreferido = null;
  caixaComEscolha = false;
  largarOsBanidos();
  focoAntesDeModerar = null;
  $("moderar-confirmacao").hidden = true;
  $("moderar-fechar").hidden = false;
  $("moderar-escolha").hidden = false;
  $("moderar-erro").hidden = true;
}

// ------------------------------------------------------- a lista de banidos

/** Esquece a lista e o prazo, e esconde o painel: a caixa deixou de ser a dos banidos. */
function largarOsBanidos() {
  caixaDosBanidos = false;
  banidosLidos = null;
  clearTimeout(prazoDosBanidos);
  prazoDosBanidos = 0;
  $("moderar-banidos").hidden = true;
}

/**
 * Abre a caixa na lista de banidos, e pede a lista ao servidor.
 *
 * **Pede cada vez que abre.** O servidor só manda a lista a quem pede, e ela
 * não anda sozinha quando outra pessoa bane ou desbane: mostrar a de uma
 * abertura anterior seria oferecer o DESBANIR de quem já voltou.
 */
async function abrirBanidos() {
  const snapshot = await lerSnapshot();
  if (!snapshot || !podeVerBanidos(snapshot)) return;

  focoAntesDeModerar = document.activeElement;
  alvoPreferido = null;
  caixaComEscolha = false;
  atoArmado = null;
  caixaDosBanidos = true;
  $("moderar").hidden = false;
  mostrarOPainelDosBanidos();
  pedirOsBanidos({ pedir: true });
  $("moderar-fechar").focus();
  anunciar(FRASES_DOS_BANIDOS.anuncio);
}

/** Põe o painel da lista na frente, no lugar da escolha e da confirmação. */
function mostrarOPainelDosBanidos() {
  $("moderar-titulo").textContent = FRASES_DOS_BANIDOS.titulo;
  $("moderar-escolha").hidden = true;
  $("moderar-confirmacao").hidden = true;
  $("moderar-erro").hidden = true;
  $("moderar-banidos").hidden = false;
  $("moderar-fechar").hidden = false;
  $("moderar-banidos-nota").textContent = FRASES_DOS_BANIDOS.nota;
  desenharBanidos();
  $("moderar-fechar").focus();
}

/**
 * Espera a lista — e a pede, quando `pedir`. Depois de um DESBANIR não se
 * pede: a resposta do servidor a ele já é a lista inteira.
 *
 * A lista de antes sai da tela na hora: até a resposta chegar, o que a caixa
 * diz é «lendo». E a espera tem prazo, porque o servidor responde a quem não
 * pode banir com um aviso de permissão, e não com uma lista vazia — sem o
 * prazo, a caixa ficaria «lendo» para sempre.
 *
 * **Um DESBANIR que o servidor recusa não manda lista nenhuma** (a recusa sobe
 * como aviso, pelo retrato). Passado o prazo curto dele, a lista é pedida de
 * verdade: a pessoa continua nela, e é isso que a caixa mostra — em vez de
 * «a lista não chegou» para um pedido que foi respondido com um não.
 */
function pedirOsBanidos({ pedir }) {
  banidosLidos = null;
  clearTimeout(prazoDosBanidos);
  desenharBanidos();
  prazoDosBanidos = setTimeout(() => {
    prazoDosBanidos = 0;
    if (!caixaDosBanidos || banidosLidos !== null) return;
    if (!pedir) {
      pedirOsBanidos({ pedir: true });
      return;
    }
    desenharBanidos(FRASES_DOS_BANIDOS.naoChegou);
  }, pedir ? ESPERA_PELOS_BANIDOS_MS : ESPERA_PELO_DESBANIR_MS);
  if (!pedir) return;
  invoke("listar_banidos").catch((falha) => {
    if (!caixaDosBanidos) return;
    clearTimeout(prazoDosBanidos);
    prazoDosBanidos = 0;
    // A recusa que o core dá na hora (o servidor antigo, a sessão que acabou)
    // tem frase, e é ela que a caixa diz no lugar da lista.
    desenharBanidos(fraseDeErro(falha));
  });
}

/**
 * Lê a lista que acabou de chegar (`BanidosChanged`) e a desenha.
 *
 * O retrato vem junto: o servidor manda a identidade apresentada de cada
 * banido atrás da lista, e é dela que sai o nome que a tela mostra.
 */
async function lerOsBanidos() {
  if (!caixaDosBanidos) return;
  try {
    const lidos = await invoke("banidos");
    await atualizar();
    if (!caixaDosBanidos) return;
    banidosLidos = Array.isArray(lidos) ? lidos : [];
    clearTimeout(prazoDosBanidos);
    prazoDosBanidos = 0;
    // Com a confirmação de um DESBANIR na frente, a lista espera atrás dela.
    if (atoArmado === null) desenharBanidos();
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("banidos:", falha);
  }
}

/** Até quando vale um banimento, como uma pessoa lê. */
function prazoDoBanimento(banido) {
  if (banido.expires_at === null || banido.expires_at === undefined) return FRASES_DOS_BANIDOS.permanente;
  return FRASES_DOS_BANIDOS.ate(new Date(banido.expires_at * 1000).toLocaleString());
}

/**
 * Escreve o painel: a frase de estado e as fileiras.
 *
 * Três estados sem fileira, e cada um com a frase dele: a lista que ainda não
 * chegou, a que não vai chegar (`falha`), e a que chegou vazia. Uma lista em
 * branco não diz qual dos três é.
 */
function desenharBanidos(falha = null) {
  const estado = $("moderar-banidos-estado");
  const lista = $("moderar-banidos-lista");
  if (falha !== null || banidosLidos === null || banidosLidos.length === 0) {
    estado.hidden = false;
    estado.textContent = falha ?? (banidosLidos === null ? FRASES_DOS_BANIDOS.lendo : FRASES_DOS_BANIDOS.vazio);
    repovoar(lista, []);
    lista.hidden = true;
    return;
  }
  estado.hidden = true;
  estado.textContent = "";
  lista.hidden = false;
  repovoar(lista, banidosLidos.map((banido) => {
    const nome = apelidoApresentado(banido.person, banido.nickname);
    const item = elemento("li", "moderar-banido");
    const sobre = elemento("span", "moderar-banido-sobre");
    sobre.append(
      elemento("span", "moderar-banido-nome", nome),
      elemento(
        "span",
        "moderar-banido-motivo",
        banido.reason ? FRASES_DOS_BANIDOS.motivo(banido.reason) : FRASES_DOS_BANIDOS.semMotivo,
      ),
      elemento("span", "moderar-banido-prazo", prazoDoBanimento(banido)),
    );
    const desbanir = elemento("button", "moderar-verbo", FRASES_DOS_BANIDOS.desbanir);
    desbanir.type = "button";
    desbanir.dataset.desbanir = String(banido.person);
    desbanir.setAttribute("aria-label", FRASES_DOS_BANIDOS.desbanirDe(nome));
    item.append(sobre, desbanir);
    return item;
  }));
}

// ------------------------------------------------------------------ os atos

/**
 * A frase de consequência de expulsar.
 *
 * Diz o que acontece, quem vê, e — a metade que as pessoas erram — o que
 * **não** acontece: expulsar não é banir, e quem foi expulso pode entrar de
 * novo em seguida. Sem essa linha, quem quer barrar alguém expulsa três vezes e
 * conclui que o produto está quebrado.
 */
function consequenciaDeExpulsar(quem) {
  return (
    `${quem.nome} sai do servidor agora, e quem está em ${quem.voice_room} vê a saída.\n` +
    `Isso não é banimento: ${quem.nome} pode voltar logo depois.`
  );
}

/**
 * A frase de consequência de banir, que muda com o prazo — e é por isso que o
 * prazo existe nesta tela.
 *
 * **Banir para sempre tem volta desde o protocolo 13**: quem pode banir tira o
 * banimento na lista de banidos desta camada, e a frase diz onde ela fica.
 * `temVolta` é a resposta do retrato (`podeVerBanidos`): diante de um servidor
 * de antes da 1.0 não há verbo de desbanir, e a frase continua sendo a de
 * antes — o que foi barrado só volta pelas mãos de quem tem acesso ao arquivo
 * do servidor no computador que o hospeda. Dizer que há volta onde não há é o
 * erro que esta caixa existe para não cometer.
 *
 * Um prazo é o banimento que se desfaz sozinho, e a frase diz qual dos casos
 * está prestes a sair.
 */
function consequenciaDeBanir(quem, ate, temVolta = false) {
  const comum =
    `${quem.nome} sai do servidor agora e não vai conseguir voltar a ele.\n`;
  if (ate === null) {
    if (temVolta) return comum + FRASES_DOS_BANIDOS.banirTemVolta;
    return (
      comum +
      "É para sempre. O SEELE não tem botão para desfazer um banimento neste servidor, " +
      "que é de antes da 1.0: só dá para reverter mexendo nos arquivos do servidor, " +
      "no computador que o hospeda."
    );
  }
  return (
    comum +
    `O banimento acaba em ${new Date(ate * 1000).toLocaleString()}. Depois disso, a pessoa pode voltar.`
  );
}

/**
 * A frase de consequência de mover.
 *
 * O ato mais fácil de subestimar dos quatro: ninguém é desconectado, e por isso
 * parece pequeno. Ele tira uma pessoa de onde ela estava sem que ela tenha
 * pedido, e é preciso dizer as três coisas que acontecem — ela recebe um aviso,
 * a sala de onde ela saiu a vê sair, e a sala para onde foi a vê entrar.
 */
function consequenciaDeMover(quem, destino) {
  return (
    `${quem.nome} vai ser levado de ${quem.voice_room} para ${destino} sem ter pedido, ` +
    `e continua no servidor.\n` +
    `A pessoa recebe um aviso de que foi movida; quem está em ${quem.voice_room} a vê sair, ` +
    `e quem está em ${destino} a vê entrar.`
  );
}

/**
 * A frase de consequência de apagar uma sala de voz.
 *
 * Diz as três coisas que quem aperta não vive: quanta gente é posta para fora,
 * que isso acontece no meio do que estiverem falando, e que cada uma é avisada.
 * E a que mais engana: a Linha presa à sala de voz **não** vai junto. Sem essa linha,
 * quem quer acabar com uma conversa apaga a sala de voz, olha a Linha ainda ali, e
 * conclui que o produto não fez o que disse.
 */
function consequenciaDeApagarVoiceRoom(voice_room, linhaPresa) {
  const dentro = voice_room.people.length;
  const gente =
    dentro === 0
      ? `Não há ninguém dentro de ${voice_room.name} agora.`
      : `${dentro} ${dentro === 1 ? "pessoa vai" : "pessoas vão"} sair de ` +
        `${voice_room.name} agora, mesmo no meio da conversa, e cada uma recebe ` +
        `um aviso dizendo o que aconteceu.`;
  const texto = linhaPresa
    ? `\nO canal #${linhaPresa.name} continua, com tudo que foi escrito nele: ele não é apagado junto.`
    : "";
  return `${gente}${texto}\nNão dá para recuperar esta sala depois.`;
}

/**
 * A frase de consequência de apagar uma Linha.
 *
 * Os três números são requisito e não enfeite: quantas mensagens, de quanta
 * gente, desde quando. Eles vêm de `peso_da_linha`, contados no banco do servidor
 * no instante de perguntar — esta janela segura uma página de histórico e
 * chutaria para baixo por todo o passado da Linha, e um número quase certo numa
 * caixa que promete destruir mil e oitocentas mensagens é pior que nenhum.
 *
 * A Linha vazia tem ramo próprio porque não tem data para dar: «escritas desde»
 * não existe quando ninguém escreveu.
 */
function consequenciaDeApagarLinha(linha, peso, voice_roomsPresos) {
  const escrito =
    peso.messages === 0
      ? `Ninguém escreveu nada em #${linha.name} ainda.`
      : `Isso apaga ${peso.messages.toLocaleString()} ` +
        `${peso.messages === 1 ? "mensagem" : "mensagens"} de ${peso.authors} ` +
        `${peso.authors === 1 ? "pessoa" : "pessoas"}, ` +
        `${peso.messages === 1 ? "escrita" : "escritas"} desde ` +
        `${dataDeInicio(peso.oldest_at_seconds)}. Não dá para ` +
        `recuperá-las depois.`;
  // Uma sala de voz que apontava para esta Linha sobrevive e sai sem Linha nenhuma. É
  // uma mudança que ninguém pediu, e as caixas deste produto nomeiam o que
  // fazem.
  const soltos =
    voice_roomsPresos.length === 0
      ? ""
      : `\n${voice_roomsPresos.map((voice_room) => voice_room.name).join(", ")} ` +
        `${voice_roomsPresos.length === 1 ? "fica" : "ficam"} sem canal, e ` +
        `${voice_roomsPresos.length === 1 ? "continua" : "continuam"} existindo.`;
  return (
    `${escrito}${soltos}\n` +
    `Quem estiver lendo #${linha.name} vai deixar de ver o canal na hora.`
  );
}

/**
 * A data a partir da qual há coisa escrita, como uma pessoa a lê.
 *
 * O ano entra quando não é este. `12/03` é o que se quer ler quando foi este
 * ano e é uma mentira por omissão quando foi há três — e o número que a caixa
 * promete destruir merece uma data que não precise de contexto.
 */
function dataDeInicio(segundos) {
  if (!segundos) return "sempre";
  const quandoFoi = new Date(segundos * 1000);
  const mesmoAno = quandoFoi.getFullYear() === new Date().getFullYear();
  return quandoFoi.toLocaleDateString(
    [],
    mesmoAno
      ? { day: "2-digit", month: "2-digit" }
      : { day: "2-digit", month: "2-digit", year: "numeric" },
  );
}

// ------------------------------------------------------------------- ligação

// Delegação, e não um ouvinte por botão. A lista de pessoas não é mais refeita a
// cada retrato: desde o lote AX (pendência 63, (b)) a linha é reaproveitada pelo
// id da pessoa (`reconciliarALista`, em `tela-sessao.js`), e o mesmo botão pode
// passar a apontar outro verbo, ou nascer e sumir, de um quadro para o outro.
// Um ouvinte por botão guardaria o que valia quando ele nasceu; o delegado lê o
// `data-moderar-pessoa` de agora, que o `vestirComo` atualiza a cada quadro. A
// mesma técnica de `alternarCanal`.
// **A porta é o nome da pessoa na faixa, e não um botão ao lado dela.**
//
// Ela era um `MODERAR` escrito dentro da lista de salas, e a comp da 0.9.0 não
// o desenha: a lista de quem está numa sala é, lá, uma lista de nomes e mais
// nada. A faixa da direita é onde as pessoas moram, e o nome de cada uma vira o
// botão — nenhum elemento novo aparece na tela, e o verbo continua alcançável.
//
// O botão antigo, além de fora do desenho, **não funcionava**: ele escrevia
// `data-moderar-persono` (de `dataset.moderarPersono`) e este seletor procurava
// `data-moderar-pessoa`. Nunca casaram, e clicar nele não fazia nada.
$("lista-roster").addEventListener("click", (evento) => {
  const alvo = evento.target.closest("button[data-moderar-pessoa]");
  if (!alvo) return;
  abrirModeracao(alvo.dataset.moderarPessoa);
});

$("lista-mensagens").addEventListener("click", (evento) => {
  const alvo = evento.target.closest("button[data-moderar-mensagem]");
  if (!alvo) return;
  const mensagem = mensagens.find((m) => String(m.id) === alvo.dataset.moderarMensagem);
  if (!mensagem) return;
  abrirConfirmacao(
    "Remover mensagem?",
    `A mensagem de ${apelidoApresentado(mensagem.author, mensagem.author_nickname)} das ${relogio(mensagem.at_seconds)} some ` +
      `deste canal para todos, e não dá para recuperar.\n` +
      `«${mensagem.body}»`,
    "Remover",
    () => invoke("remover_mensagem", { message: mensagem.id }),
  );
});

// Apagar uma sala passa por esta mesma máquina, e não por uma caixa própria: a
// regra é a mesma — dizer a consequência **é** a confirmação — e uma segunda
// forma de confirmar seria uma segunda forma de esquecer de escrever a frase.
//
// Delegação, como as duas de cima: a coluna de salas também é reaproveitada,
// pela sala e pela pessoa (`reconciliarALista`, lote AX), e o ouvinte delegado
// lê os `data-*` de agora, que o `vestirComo` atualiza a cada quadro.
$("lista-voice_rooms").addEventListener("click", async (evento) => {
  const alvo = evento.target.closest("button[data-apagar-voice-room]");
  if (!alvo) return;
  const id = Number(alvo.dataset.apagarVoiceRoom);
  const snapshot = await lerSnapshot();
  if (!snapshot) return;
  const voice_room = snapshot.voice_rooms.find((c) => c.id === id);
  if (!voice_room) return;
  // A Linha presa é lida da sala de voz, e não adivinhada pelo nome: um servidor pode ter
  // uma Linha chamada como a sala e nenhuma ligação entre as duas.
  const presa = snapshot.channels.find((linha) => linha.id === voice_room.channel) ?? null;
  abrirConfirmacao(
    `Apagar a sala de voz ${voice_room.name}?`,
    consequenciaDeApagarVoiceRoom(voice_room, presa),
    `Apagar ${voice_room.name}`,
    // camelCase: ver a nota em `tela-sessao.js`, no `enter_voice_room`.
    () => invoke("apagar_voice_room", { voiceRoom: id }),
  );
});

// Renomear, na mesma delegação e antes de apagar.
//
// **Sem caixa de confirmação**, ao contrário do `×` logo acima: a confirmação
// existe para dizer a consequência de um ato que não se desfaz, e trocar o nome
// de um canal se desfaz digitando o antigo de volta. O diálogo que abre já é a
// escolha do nome, e cancelar nele não muda nada.
$("lista-linhas").addEventListener("click", (evento) => {
  const alvo = evento.target.closest("button[data-renomear-linha]");
  if (!alvo) return;
  const id = Number(alvo.dataset.renomearLinha);
  // O nome de agora vem do último snapshot desenhado, e não de uma captura de
  // quando este botão nasceu: a coluna de canais é reaproveitada pelo id do canal
  // (`reconciliarALista`, pendência 64), o mesmo botão atravessa os retratos, e
  // entre o desenho e o clique outra pessoa pode ter renomeado o mesmo canal.
  const linha = desenhado?.channels?.find((l) => l.id === id);
  if (!linha) return;
  abrirNomear({
    titulo: "Renomear canal",
    rotulo: "Nome do canal",
    exemplo: linha.name,
    valor: linha.name,
    acao: "Renomear",
    aoConfirmar: (escolhido) => invoke("renomear_linha", { channel: id, name: escolhido }),
  });
});

$("lista-linhas").addEventListener("click", async (evento) => {
  const alvo = evento.target.closest("button[data-apagar-linha]");
  if (!alvo) return;
  const id = Number(alvo.dataset.apagarLinha);
  const snapshot = await lerSnapshot();
  if (!snapshot) return;
  const linha = snapshot.channels.find((l) => l.id === id);
  if (!linha) return;

  // O peso vem antes da caixa, e a caixa não abre sem ele. Os três números são
  // a confirmação inteira; sem eles o que sobraria é «apagar a Linha?», que é a
  // pergunta que não informa nada.
  let peso = null;
  try {
    peso = await invoke("peso_da_linha", { channel: id });
  } catch (falha) {
    abrirRecusa(
      `Apagar o canal #${linha.name}?`,
      `Não foi possível contar as mensagens de #${linha.name}, e o canal não foi apagado.\n` +
        `${fraseDeErro(falha)}`,
    );
    return;
  }

  abrirConfirmacao(
    `Apagar o canal #${linha.name}?`,
    consequenciaDeApagarLinha(
      linha,
      peso,
      snapshot.voice_rooms.filter((voice_room) => voice_room.channel === id),
    ),
    `Apagar #${linha.name}`,
    () => invoke("apagar_linha", { channel: id }),
  );
});

$("alerta-ejetar").addEventListener("click", () => {
  // O alerta some junto: ele não é sobre a pessoa que está prestes a ser
  // escolhida — o `Notice` não carrega sujeito nenhum — e deixá-lo aceso atrás
  // da caixa sugeriria que é.
  $("banner").hidden = true;
  abrirModeracao(null);
});

$("abrir-banidos").addEventListener("click", () => abrirBanidos());

// O DESBANIR, por delegação na lista: as fileiras são reescritas quando a
// lista chega, e quem diz de quem se trata é o `data-desbanir` de agora.
$("moderar-banidos-lista").addEventListener("click", (evento) => {
  const alvo = evento.target.closest("button[data-desbanir]");
  if (!alvo) return;
  const banido = banidosLidos?.find((um) => String(um.person) === alvo.dataset.desbanir);
  if (!banido) return;
  const nome = apelidoApresentado(banido.person, banido.nickname);
  armarAto(
    FRASES_DOS_BANIDOS.desbanirDe(nome),
    FRASES_DOS_BANIDOS.consequenciaDeDesbanir(nome),
    () => invoke("desbanir_pessoa", { person: banido.person }),
    FRASES_DOS_BANIDOS.tituloDeDesbanir(nome),
  );
});

// A lista chega por evento, e não pela resposta do pedido: o servidor a manda
// em partes, e o core avisa quando ela fecha (`Event::BanidosChanged`).
listen("seele://event", (evento) => {
  if (evento.payload === "BanidosChanged") lerOsBanidos();
});

$("moderar-expulsar").addEventListener("click", () => {
  const quem = quemEstaEscolhido();
  if (!quem) return;
  armarAto(`Expulsar ${quem.nome}`, consequenciaDeExpulsar(quem), () =>
    invoke("expulsar_pessoa", { person: quem.id }),
    `Expulsar ${quem.nome}?`,
  );
});

$("moderar-banir").addEventListener("click", async () => {
  const motivo = $("moderar-motivo").value.trim();
  // **O teto do fio, em bytes, antes de armar** (pendência 58, item 55; lote
  // C55 da F5). Era um `maxlength="200"` no campo, que contava caracteres: 200
  // ideogramas são 600 bytes, e o fio leva 512. O núcleo recusava o
  // banimento sem mandar o quadro, e quem baniu achava que tinha banido. A
  // recusa fica junto do motivo, e o ato não arma.
  const grandeDemais = await passaDoTeto("motivo_do_banimento", motivo);
  const aviso = $("moderar-motivo-erro");
  aviso.hidden = !grandeDemais;
  aviso.textContent = grandeDemais ?? "";
  if (grandeDemais) {
    $("moderar-motivo").focus();
    return;
  }
  const quem = quemEstaEscolhido();
  if (!quem) return;
  const dias = Number($("moderar-ate").value);
  // O comando quer um instante absoluto em segundos, e o único relógio que esta
  // janela tem é o desta máquina — a frase de consequência diz isso, porque um
  // computador adiantado barra por mais tempo do que quem apertou escolheu.
  const ate = dias > 0 ? Math.floor(Date.now() / 1000) + dias * SEGUNDOS_POR_DIA : null;
  // Se este servidor tem como desfazer um banimento, pelo retrato de agora.
  const temVolta = podeVerBanidos(await lerSnapshot());
  armarAto(`Banir ${quem.nome}`, consequenciaDeBanir(quem, ate, temVolta), () =>
    invoke("banir_pessoa", {
      person: quem.id,
      // O motivo é para o registro de quem hospeda e nunca chega a quem foi
      // banido. Vazio vira `null`, que é como o Rust escreve «não houve».
      reason: motivo === "" ? null : motivo,
      expiresAt: ate,
    }),
    dias > 0 ? `Banir ${quem.nome} por ${dias} ${dias === 1 ? "dia" : "dias"}?` : `Banir ${quem.nome} para sempre?`,
  );
});

$("moderar-mover").addEventListener("click", () => {
  const quem = quemEstaEscolhido();
  if (!quem) return;
  const para = $("moderar-para");
  const destino = para.options[para.selectedIndex]?.textContent ?? "";
  armarAto(`Mover ${quem.nome}`, consequenciaDeMover(quem, destino), () =>
    invoke("mover_pessoa", { person: quem.id, voiceRoom: Number(para.value) }),
    `Mover ${quem.nome}?`,
  );
});

// Trocar de pessoa refaz os destinos: a jaula em que ela está não é destino, e
// quem está escolhido muda sem a caixa fechar.
$("moderar-quem").addEventListener("change", desenharDestinos);

$("moderar-cancelar").addEventListener("click", desarmarAto);
$("moderar-fechar").addEventListener("click", fecharModeracao);
fecharAoClicarFora("moderar", fecharModeracao);

$("moderar-confirmar").addEventListener("click", async () => {
  const ato = atoArmado;
  if (!ato) return;
  try {
    await ato.executar();
  } catch (falha) {
    // A caixa fica aberta com o erro dentro. Fechar levaria a frase embora
    // junto, e quem apertou ficaria sem saber se o ato saiu ou não.
    const erro = $("moderar-erro");
    erro.hidden = false;
    // Um ato que já traduziu a recusa (APAGAR um cargo, `cargos.js`) a manda
    // pronta: a frase dele nomeia o motivo do servidor, e a genérica não.
    erro.textContent = typeof falha?.FrasePronta === "string" ? falha.FrasePronta : fraseDeErro(falha);
    return;
  }
  // **Um DESBANIR volta à lista, e não fecha a caixa**: a confirmação de que
  // ele saiu é a pessoa sair da lista, e o servidor responde ao pedido com a
  // lista inteira de novo (`BanidosChanged`). Fechar aqui deixaria quem
  // apertou sem ver se o ato valeu.
  if (caixaDosBanidos) {
    atoArmado = null;
    pedirOsBanidos({ pedir: false });
    mostrarOPainelDosBanidos();
    await atualizar();
    return;
  }
  fecharModeracao();
  // O pedido entrou na fila; quem responde é o servidor, pelo mesmo evento de
  // sempre. Redesenhar aqui é o que tira a pessoa da lista no quadro seguinte
  // quando ele responde depressa.
  await atualizar();
});

// Escape fecha, como em toda coisa que se põe por cima nesta janela. Só com a
// caixa na frente, ou engoliria a tecla de quem está fechando uma busca.
window.addEventListener("keydown", (evento) => {
  if (evento.key === "Escape" && !$("moderar").hidden && !evento.defaultPrevented) {
    evento.preventDefault();
    fecharModeracao();
  }
});
