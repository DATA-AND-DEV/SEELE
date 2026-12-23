// SEELE — a tela de operação (`#tela-sessao`).
//
// O projetor: cada `desenhar*` recebe o snapshot inteiro e escreve a tela, sem
// estado derivado. Também a busca, a faixa de veredito, a bateria interna, o
// push-to-talk e a caixa de convite de quem hospeda — tudo que só existe
// enquanto há sessão.
//
// ---- o que esta tela desenha, e o que ela recusa a desenhar ----
//
// A composição é a do comp **v3** (`comp v3`, tela
// `principal`), inventariada em `.superpowers/sdd/comp-inventario-v3.md` §6.
// Quatro colunas — a trilha de servidores, as salas e os canais, o canal
// aberto, a faixa de pessoas — em `60px 268px minmax(0,1fr) 328px`.
//
// A quarta era o painel de sinal, e a troca é o achado da avaliação de
// usabilidade: numa ferramenta de comunicação, a faixa permanente estava com o
// dado de diagnóstico e a lista de pessoas não existia em tela nenhuma. Agora
// ela é das pessoas, o sinal de cada uma é uma linha dentro do cartão dela, e a
// média da sala desceu para o rodapé de telemetria.
//
// Em janela estreita elas não apertam todas juntas, e a ordem é decisão: a
// faixa de pessoas recolhe primeiro, a coluna de salas e canais vira gaveta
// depois, e a conversa é a última a ceder largura. Ver `alternarCanais` aqui e
// o rodapé de `tela-sessao.css`.
//
// O que o v3 muda de fundo, e é do que trata metade deste arquivo: cada sala de voz
// mostra **quem está dentro** antes de se entrar nele, entrar e sair viraram
// botões com rótulo, as mensagens ganharam avatar de iniciais, e a busca deixou
// de viver aberta.
//
// ---- a regra do valor que não existe, e a inversão do v3 ----
//
// O v2 mandava desenhar a moldura e deixar o valor visivelmente não medido: um
// travessão com `title`, nunca um número plausível.
// `crates/seele-core/src/state.rs` guarda a outra metade dessa ideia num teste
// cujo nome é a frase inteira — uma taxa não medida lê zero, e não cem.
//
// Ela continua valendo onde a ausência **responde** a uma pergunta que a tela
// acabou de fazer: a média sem connection inserido, a barra da bateria, as três
// células do alerta. E ela foi invertida onde a ausência se repetia por
// fileira — pendências por Linha, subsistema por pessoa, atraso por pessoa —,
// porque meia dúzia de travessões explicados numa tela que existe para ser
// simples é ruído, não honestidade. Ver o cabeçalho de `tela-sessao.css`.
//
// O que ficou sem dado, e o que cada um exigiria, está em
// `.superpowers/sdd/tela-server.md`.

"use strict";

/** O último snapshot desenhado, para não redesenhar o que não mudou. */
let desenhado = null;
// A lista da voz é desenhada antes de a barra do operador ser atualizada.
let idDoRetratoLocal = null;
/** A Linha aberta, para saber para onde vai o que se digita. */
let linhaAberta = null;
/** O texto de exemplo do campo de fábrica, e o último que `desenharCanais` escreveu. */
const EXEMPLO_DE_FABRICA = document.getElementById("campo-mensagem")?.placeholder ?? "";
let exemploEscrito = null;
/** Um desenho de mensagens que a tela escondida engoliu. Ver `desenharMensagens`. */
let mensagensPorDesenhar = false;

/**
 * Quantos lugares a primeira sala do servidor tem, para a sala nova copiar, ou
 * `null` enquanto não há sala nenhuma de onde copiar — ver `desenharCanais`.
 *
 * Era `250` até o lote C55 da F5: o teto do fio (`MAX_VOICE_ROOM_LIMIT`)
 * escrito à mão, como piso da ignorância. O teto agora vem do Rust, e quem o
 * aplica é `lugaresParaASalaNova`, na hora de criar.
 */
let lugaresDeUmaSalaNova = null;
/**
 * O endereço que esta janela discou, para a porta do cabeçalho.
 *
 * Não vem do `Snapshot`: o protocolo não carrega para onde nos conectamos. Quem
 * o tem é a tela de autenticação, que o recebeu da tela de entrada, e ela o
 * entrega aqui no instante em que abre a sessão. `null` fora de sessão, e
 * apagado ao ejetar — um endereço que sobrevive à sessão diz do próximo Server
 * a porta do anterior.
 */
let alvoDoServer = null;

/** A tela de autenticação diz em que endereço esta sessão está começando. */
function guardarAlvoDoServer(endereco) {
  alvoDoServer = endereco || null;
}

/**
 * Em que endereço esta sessão está, ou `null`.
 *
 * Existe para `base.js`, que carrega **antes** desta tela e por isso não pode
 * ler `alvoDoServer` direto: um `let` de um script que ainda não rodou está na
 * zona morta, e lê-lo lança em vez de devolver indefinido. Uma função é
 * içada quando este arquivo roda, e um `typeof` sobre ela é seguro até lá.
 *
 * É o endereço com que o aceite foi gravado, e é por isso que o carregador
 * precisa dele: só o conjunto a que **este** destino disse sim pode ser
 * buscado sem perguntar de novo.
 */
function alvoDaSessao() {
  return alvoDoServer;
}
/**
 * Os servidores do histórico, como a trilha os lista.
 *
 * A mesma lista da tela de entrada, do mesmo comando e na mesma ordem — do mais
 * recente para o mais antigo, que é a única ordem útil numa lista de atalhos.
 *
 * Lida uma vez por sessão e guardada aqui, e não a cada quadro: o histórico só
 * muda quando alguém entra num servidor ou esquece um, e `desenharTopo` roda
 * duas vezes por segundo. Uma ida ao disco por quadro para uma lista que muda
 * uma vez por dia é o mesmo desperdício que o `icon_revision` existe para
 * evitar, por outra porta.
 */
let conhecidosDaTrilha = [];
/**
 * O servidor que esta janela hospeda, quando a sessão está **noutro** (tarefa
 * 20 da F7): o VOLTAR AO MEU SERVIDOR da trilha. `null` quando não há servidor
 * no ar, ou quando a sessão já está nele. Lido com o histórico, uma vez por
 * sessão.
 */
let meuServidorNaTrilha = null;
/**
 * O que a trilha já tem desenhado, para não reconstruir os botões dela.
 *
 * `null` quer dizer «desenhe de novo». Não é economia de pintura: os botões do
 * histórico são criados por código, e reconstruí-los a cada quadro arrancaria
 * da árvore justamente o que estiver sob o cursor ou com o foco — que é o botão
 * que a pessoa está a ponto de apertar. É o mesmo cuidado que `fecharModeracao`
 * documenta do outro lado, e aqui é a causa em vez do sintoma.
 */
let trilhaDesenhada = null;
/** Se a barra de espaço já está segurando o microfone. */
let falando = false;
/**
 * Quando esta sessão começou a ser desenhada, para o campo `UPTIME`.
 *
 * O inventário §16 classifica o uptime como **local**: não é um valor que
 * atravesse a fronteira, é o relógio desta máquina contando desde a conexão.
 * O instante registrado é o do primeiro snapshot desenhado, que é a primeira
 * volta de IPC depois de `connect` — a diferença para o instante da conexão é o
 * tempo de um `await`, e não vale um campo novo no protocolo para corrigir.
 *
 * `null` fora de sessão, e zerado ao ejetar: um uptime que sobrevive à sessão
 * conta o tempo de outro Server.
 *
 * `comeco`, e a escolha da palavra não é gosto: `tests/frontend.rs` proíbe a
 * tradução portuguesa de `start` em qualquer script, porque é assim que o campo
 * de um `Match` chegaria se alguém traduzisse os nomes que a busca serializa —
 * e ali a tradução desenha `<mark>` vazio, calada, sem erro em lugar nenhum. O
 * guarda é literal de propósito, e a palavra que ele veta não tem sinônimo
 * seguro: este relógio não tem nada a ver com busca e mesmo assim o reprovava.
 */
let comecoDaSessao = null;
/**
 * O volume de cada pessoa, por apelido, **como o Rust respondeu** da última vez.
 * F1-vazamento.
 *
 * O volume mora na conexão, e chega por `volumes_locais`. Até a 0.16 ele morava
 * num mapa desta janela, `volumes`, que lembrava o que ela tinha mandado — e a
 * lembrança sobrevivia à sessão: o 150 dado à Rafa de um servidor aparecia no
 * deslizante da Rafa de outro, que tocava a 100. Com a voz que abre a cada
 * entrada numa sala, ela ainda mostrava um volume que a voz nova não tinha.
 *
 * Este mapa é só a última leitura: `lerVolumes` o troca inteiro pela resposta
 * a cada quadro, e a sessão que acaba o esvazia (`esquecerOEstadoDaSessao`). O
 * gesto escreve aqui a posição que acabou de mandar, para o redesenho seguinte
 * não pular de volta antes de a leitura confirmar — e a leitura seguinte manda.
 */
const volumesLidos = new Map();

/**
 * Quantas vezes uma leitura de volumes em voo ficou velha: a cada gesto e a
 * cada sessão que acaba. Rodada 1 do lote I-b, M-3.
 *
 * Uma leitura que sai antes do gesto volta com o que o Rust tinha antes dele, e
 * aplicada ela devolvia o deslizante à posição de antes — com o Rust já no valor
 * novo. A leitura guarda este número ao sair e é descartada se ele andou.
 */
let geracaoDosVolumes = 0;

/** A posição que um gesto acabou de mandar, até a próxima leitura a confirmar. */
function marcarVolume(apelido, percent) {
  geracaoDosVolumes += 1;
  volumesLidos.set(apelido, percent);
}

/** Esquece os volumes lidos, e a leitura que ainda estiver em voo. */
function esquecerVolumes() {
  geracaoDosVolumes += 1;
  volumesLidos.clear();
}

/**
 * Relê os volumes do Rust, e diz se algum mudou.
 *
 * Uma falha deixa a leitura anterior de pé: sem sessão, `volumes_locais`
 * responde vazio, e não com erro. Uma resposta que saiu antes do último gesto,
 * ou da sessão que acabou, é descartada: ver `geracaoDosVolumes`.
 */
async function lerVolumes() {
  const geracao = geracaoDosVolumes;
  let lidos;
  try {
    lidos = (await invoke("volumes_locais")) ?? {};
  } catch (falha) {
    console.warn("volumes_locais:", falha);
    return false;
  }
  if (geracao !== geracaoDosVolumes) return false;
  const entradas = Object.entries(lidos);
  const mudou =
    entradas.length !== volumesLidos.size ||
    entradas.some(([apelido, percent]) => volumesLidos.get(apelido) !== percent);
  if (!mudou) return false;
  volumesLidos.clear();
  for (const [apelido, percent] of entradas) volumesLidos.set(apelido, percent);
  return true;
}
/**
 * Se esta sessão pode tirar a mensagem **de outra pessoa** da Linha.
 *
 * Um campo de módulo e não um parâmetro porque `desenharMensagens` é chamado de
 * três lugares — o snapshot, a busca e a limpeza dela — e só um deles tem um
 * snapshot em mãos. Apagar a **própria** mensagem não consulta isto: não pede
 * permissão nenhuma, e a da `specs/04` diz «de outra pessoa».
 */
let podeRemoverMensagem = false;
/**
 * Os casamentos da busca corrente, agrupados por índice de mensagem.
 *
 * Vem prontos do Rust. Os deslocamentos são em **caracteres** e valem sobre o
 * corpo normalizado — ver `corpoComRealce`.
 */
let casamentosPorMensagem = new Map();
/**
 * Qual mensagem e qual ocorrência dentro dela o cursor da busca está.
 *
 * `{ indice, ordinal }` — o índice da mensagem na ordem em que a tela desenha
 * e qual ocorrência dentro dela. `null` sem busca. Os dois números vêm prontos do
 * Rust — o ordinal é o `Search::ordinal_in_message` do core. Aqui não se conta
 * nada: contar seria a mesma contagem que decide o `[n/m]`, escrita de novo e
 * livre para discordar.
 */
let ocorrenciaAtual = null;

// ------------------------------------------------- o valor que ninguém mediu

/** O que se escreve onde havia para escrever um número e não há. */
const SEM_MEDIDA = "—";

/**
 * **Escreve o texto de um campo só quando ele muda, e no nó que já existe**
 * (pendência 63; lote R63 da F5).
 *
 * `textContent =` troca o nó de texto por um novo **mesmo com o texto igual** —
 * medido no Chromium e no WebKit, que não pulam a troca. O tique de 500 ms
 * escreve o contador, a telemetria e o `#voz-estado` duas vezes por segundo, e
 * cada troca desfazia a seleção de quem copiava um número, dava ao leitor de
 * tela outro nó, e mexia numa região viva sem nada para dizer.
 *
 * Com o texto igual, nada é escrito. Com o texto novo, muda o `nodeValue` do
 * nó que está ali, e não o nó: para o leitor de tela é o mesmo texto com outro
 * conteúdo, e uma seleção num número vizinho, que não mudou, não é tocada.
 * Fora desse caso — o campo vazio, ou com mais de um filho — vale o
 * `textContent` de sempre, e o resultado na tela é o mesmo.
 */
function escreverOTexto(nodo, texto) {
  const so = nodo.firstChild;
  if (so !== null && so === nodo.lastChild && so.nodeType === Node.TEXT_NODE && texto !== "") {
    if (so.nodeValue !== texto) so.nodeValue = texto;
  } else if (so !== null || texto !== "") {
    nodo.textContent = texto;
  }
}

/**
 * Marca um campo como não medido, e diz o que faltaria para medi-lo.
 *
 * O travessão é o mesmo que `quando()` já usava em `base.js`, e é deliberado
 * que ele **não** se pareça com um valor: um `0`, um `--` ou um `···` no lugar
 * de uma contagem de operadores seriam lidos como "zero operadores", "ainda
 * carregando" e "medindo", e nenhuma das três é verdade. A verdade é que este
 * produto não tem por onde saber.
 *
 * O motivo vai no `title` e não num rodapé: ele responde a uma pergunta que só
 * quem reparou no travessão está fazendo.
 */
function naoMedido(nodo, motivo) {
  escreverOTexto(nodo, SEM_MEDIDA);
  // A classe e o `title` também só quando mudam: `classList.add` de uma classe
  // que já está, e o `title` igual, reescrevem o atributo do mesmo jeito — é
  // uma mutação por campo, duas vezes por segundo (lote R63).
  if (!nodo.classList.contains("ausente")) nodo.classList.add("ausente");
  if (nodo.title !== motivo) nodo.title = motivo;
}

/** O contrário: um valor que existe, no mesmo campo. */
function medido(nodo, texto) {
  escreverOTexto(nodo, texto);
  if (nodo.classList.contains("ausente")) nodo.classList.remove("ausente");
  // Sem `title`, tirá-lo não muta nada: não há guarda a pôr.
  nodo.removeAttribute("title");
}

/**
 * A barra de blocos do comp: `n` células, cheias na proporção de `pct`.
 *
 * Igual à `blocos()` do comp e à da TUI, e a igualdade é o ponto — 20 blocos
 * são 5% cada nos dois clientes, e quem aprendeu a ler a barra no terminal lê
 * a mesma barra aqui. Nunca sozinha: o número que ela desenha está sempre ao
 * lado (`specs/06-clientes-gui.md`).
 */
function blocos(pct, total) {
  const cheios = Math.max(0, Math.min(total, Math.round((pct / 100) * total)));
  return "█".repeat(cheios) + "░".repeat(total - cheios);
}

// ------------------------------------------------------------------ veredito

/**
 * A frase de um veredito de identidade, ou `null` quando não há o que dizer.
 *
 * A comparação já aconteceu — em Rust, dentro do `connect`, antes de isto ser
 * chamado. O que chega aqui é o resultado dela mais a impressão digital para
 * uma pessoa conferir por outro canal, que é a única coisa que se faz com uma
 * impressão digital (ADR 0003). Nada nesta função compara nada.
 *
 * `Known` não vira frase de propósito: repetir "a chave é a mesma de sempre" a
 * cada entrada é ensinar a não ler a linha no dia em que ela não for.
 *
 * **O primeiro contato também não vira frase** (`FirstContact` e
 * `FirstContactVerified`): ver a decisão de 30/11/2026 logo abaixo.
 *
 * A recusa de um convite que aponta para outra chave não chega como veredito —
 * ela derruba a conexão, e a frase dela vive em `fraseDeErro`. A da chave
 * trocada (`PinChanged`) também.
 *
 * `deOnde` diz de onde veio a impressão que o `connect` conferiu (`"Link"` ou
 * `"Lista"`) e se a lista guardou a aceita (`deOndeVeio`, em `tela-boot.js`).
 * A comparação é a mesma para as duas origens; a frase não pode ser, porque
 * uma impressão que veio da lista de servidores não tem link nenhum a acusar.
 * Sem `deOnde`, a frase é a do link, que era a única antes de a volta pela
 * lista conferir.
 */
function fraseDoVeredito(veredito, deOnde = null) {
  if (!veredito || veredito === "Known") return null;

  // **O primeiro contato entra calado** (decisão do dono, 30/11/2026, ao ver o
  // app rodando: «tira a mensagem de primeiro contato»). Antes, `tofu.rs`
  // pedia que a casca dissesse o que acabou de confiar: «fixar em silêncio é
  // fixar sem ninguém saber que havia o que conferir». A faixa acendia no topo
  // da sessão a cada primeira entrada — inclusive no servidor que a própria
  // pessoa acabara de hospedar — e saiu, nas duas formas:
  //
  // - `FirstContact` («PRIMEIRO CONTATO — A IDENTIFICAÇÃO DESTE SERVIDOR FOI
  //   GUARDADA», com a impressão para comparar por outro meio);
  // - `FirstContactVerified` («PRIMEIRO CONTATO VERIFICADO — O CONVITE (ou A
  //   LISTA) CONFIRMOU A CHAVE»).
  //
  // **A consequência, com franqueza**: o primeiro contato sem confirmação — quem
  // entra por um endereço digitado, sem link nem lista — passa a ser
  // silencioso, e a impressão do servidor deixa de aparecer nesse momento.
  // Quem quiser comparar a impressão por outro meio não é mais convidado a
  // isso. No mesmo dia saiu também a linha da tela de conferir que a mostrava
  // no primeiro contato verificado («Sim, tirar», `entrarNaAutenticacao`): a
  // impressão não aparece em lugar nenhum na primeira entrada. O que protege continua igual e fora desta função: o veredito vem do
  // Rust, o pino é gravado e conferido nas entradas seguintes, a chave trocada
  // (`PinChanged`) e o convite que aponta para outra chave (`InviteMismatch`)
  // continuam derrubando a entrada, e o `InviteDisagrees` continua acendendo a
  // faixa abaixo.
  if (veredito.FirstContact || veredito.FirstContactVerified) return null;

  // O servidor é o mesmo de sempre, e quem discorda do pino é a impressão.
  // Ressalva, não queda. `InviteDisagrees` só nasce num alvo de escopo
  // público, onde o endereço é o mesmo em qualquer rede e o pino prova o
  // servidor (`TofuVerifier::decide`): «servidor de sempre» é verdade ali.
  if (veredito.InviteDisagrees) {
    // Os dois códigos vão depois do texto para gente, para quem compara.
    const recebido = `\ncódigo recebido: ${veredito.InviteDisagrees.offered}`;
    // **Da lista, não há link a acusar.** A lista guardava outra impressão
    // para este servidor (a de uma lista gravada pela 0.15.0, que guardava a
    // do link qualquer que fosse o veredito), e o `connect` grava a ofertada
    // no lugar dela (`impressao_a_guardar`). A faixa só diz que a lista passou
    // a guardar a dele quando a gravação deu certo: o `connect` diz se deu.
    // Quando não gravou, são dois motivos, e a frase serve aos dois: a gravação
    // que falhou (o `seele.log` diz qual erro) e o servidor desta máquina, que
    // o `connect` não anota na lista de propósito (`hospedado_aqui`). Nos dois,
    // a lista continua com a impressão antiga; «não conseguiu» seria falso no
    // segundo.
    if (deOnde?.origem === "Lista") {
      if (deOnde.aListaGuardou) {
        return (
          "A identificação deste servidor mudou desde a última vez.\n" +
          "Você entrou no servidor de sempre, e a sua lista foi atualizada com a identificação nova.\n" +
          `código na lista: ${veredito.InviteDisagrees.expected}` +
          recebido
        );
      }
      return (
        "A identificação deste servidor não é a mesma da sua lista.\n" +
        "Você entrou no servidor de sempre, mas a lista continua com a identificação antiga.\n" +
        `código na lista: ${veredito.InviteDisagrees.expected}` +
        recebido
      );
    }
    return (
      "Este link não é deste servidor.\n" +
      "Você entrou no servidor de sempre; o link aponta para outro.\n" +
      `código no link: ${veredito.InviteDisagrees.expected}` +
      recebido
    );
  }
  return null;
}

/**
 * Se o aviso de fone já apareceu **nesta execução**.
 *
 * Por execução, e não por sessão: nada o zera ao sair de um servidor nem ao
 * entrar noutro. O SEELE continua sem cancelar eco de uma sessão para a
 * seguinte, e um aviso que volta a cada servidor vira um aviso que se aprende a
 * fechar sem ler. Uma vez por abertura do app é o bastante para quem esqueceu o
 * fone hoje, e pouco o bastante para quem já está com ele.
 *
 * Um sim ou não, e não um `Set` de salas: a frase é sobre esta máquina, e não
 * sobre a sala em que se entrou.
 */
let foneJaAvisado = false;

/**
 * A geração da sessão em que a faixa de fone acendeu.
 *
 * A marca é da execução, e a faixa é da sessão. Não dispensada, ela ficava
 * acesa dentro da tela de sessão escondida e reaparecia sobre o servidor
 * seguinte. `ejetar` a apaga ao sair pelo SAIR DO SERVIDOR; a saída pelo fim de
 * sessão mora em `tela-fim.js`, e para ela é o primeiro quadro de uma geração
 * nova (`geracaoDaSessao`, em `base.js`) que apaga.
 */
let geracaoDoAvisoDeFone = 0;

/**
 * A faixa de fone, na primeira entrada numa sala de voz desta execução.
 *
 * Do retrato, e não do clique que entra: o que importa é a voz ter começado, e
 * quem diz isso é `occupied_by_us`, qualquer que tenha sido o caminho até a
 * sala. Um aviso preso ao botão calaria no primeiro caminho que não passasse
 * por ele.
 *
 * Revelada antes de escrita, como a do veredito: um `role="status"` escondido
 * no instante em que o texto muda não é anunciado.
 */
function desenharAvisoDeFone(snapshot) {
  if (!CASCA.avisoDeFone()) { porOEscondido($("aviso-fone"), true); return; }
  if (!$("aviso-fone").hidden && geracaoDoAvisoDeFone !== geracaoDaSessao) {
    $("aviso-fone").hidden = true;
  }
  if (foneJaAvisado) return;
  if (!snapshot.voice_rooms.some((sala) => sala.occupied_by_us)) return;
  foneJaAvisado = true;
  geracaoDoAvisoDeFone = geracaoDaSessao;
  $("aviso-fone").hidden = false;
  // A frase é da casca (P9, `CASCA` em `base.js`): no desktop, a `AVISO_DE_FONE`;
  // no navegador, onde o eco do navegador vem ligado, a dele.
  $("aviso-fone-texto").textContent = CASCA.avisoDeFone();
}

/**
 * Onde fica guardado, nesta máquina, que o aviso do microfone por voz foi lido.
 *
 * No armazenamento da janela, como as preferências dos alertas sonoros
 * (`alertas-sonoros.js`): é uma marca desta tela, e não um ajuste do microfone.
 * O `.v1` é do formato: uma frase que mude de assunto ganha outra chave.
 */
const AVISO_DO_MICROFONE_LIDO = "seele.aviso-do-microfone-por-voz.v1";

/**
 * Se o aviso do microfone por voz já foi lido. `null` é «ainda não perguntei
 * ao armazenamento»: ele é síncrono, e é lido uma vez, e não a cada quadro.
 */
let avisoDoMicrofoneLido = null;

/** Se o aviso já foi lido nesta máquina. Sem armazenamento, vale a memória. */
function oAvisoDoMicrofoneFoiLido() {
  if (avisoDoMicrofoneLido === null) {
    try {
      avisoDoMicrofoneLido = localStorage.getItem(AVISO_DO_MICROFONE_LIDO) === "sim";
    } catch {
      avisoDoMicrofoneLido = false;
    }
  }
  return avisoDoMicrofoneLido;
}

/**
 * Guarda que o aviso do microfone por voz foi lido, e apaga a faixa.
 *
 * Dois caminhos chegam aqui: o ENTENDI da faixa, e escolher um modo em
 * CONFIGURAÇÕES (`escolherModo`, em `tela-server.js`) — quem escolheu achou o
 * lugar que a frase ensina, qualquer que tenha sido a escolha.
 */
function marcarOAvisoDoMicrofoneComoLido() {
  avisoDoMicrofoneLido = true;
  try {
    localStorage.setItem(AVISO_DO_MICROFONE_LIDO, "sim");
  } catch {
    // Sem onde gravar, a marca vale até a janela fechar, e a faixa volta na
    // próxima abertura: repetir um aviso é melhor que não o dar.
  }
  porOEscondido($("aviso-microfone"), true);
}

/**
 * A faixa que diz que o microfone abre sem tecla (sempre aberto, ou por voz), a
 * quem entra numa sala de voz.
 *
 * Pedido do dono (13/11/2026): quem usa pela primeira vez fala sem tecla, com o
 * microfone sempre aberto. A
 * faixa é a outra metade desse padrão — a pessoa passa a ir ao ar sem apertar
 * nada, e precisa saber disso, ver onde aparece que está sendo ouvida, e achar
 * onde se troca para a tecla.
 *
 * **Do retrato, a cada quadro**, e não de um evento: ela vale com o modo em voz
 * e dentro de uma sala, e some sozinha quando qualquer um dos dois deixa de ser
 * verdade — inclusive ao trocar para a tecla com ela na tela. Com o microfone
 * que não abriu (`audio_available`), quem fala é a faixa do áudio, e esta se
 * cala: dizer «abre quando você fala» de um microfone fechado seria mentira.
 *
 * Lida uma vez, não volta (`marcarOAvisoDoMicrofoneComoLido`). Revelada antes
 * de escrita, como a do fone.
 */
function desenharAvisoDoMicrofonePorVoz(snapshot) {
  // Os dois modos que põem a pessoa no ar sem tecla: o sempre aberto, que é o
  // de quem chega, e o por voz. Cada um com a frase dele.
  const semTecla = ["Open", "VoiceActivated"].includes(snapshot.voice_mode);
  const frase = semTecla ? CASCA.avisoDoMicrofonePorVoz(snapshot.voice_mode) : "";
  const mostrar = Boolean(frase)
    && snapshot.audio_available === true
    && snapshot.voice_rooms.some((sala) => sala.occupied_by_us)
    && !oAvisoDoMicrofoneFoiLido();
  porOEscondido($("aviso-microfone"), !mostrar);
  if (mostrar) porOTexto($("aviso-microfone-texto"), frase);
}

/**
 * A faixa do áudio que não abriu, a partir do estado. Pendência 52.
 *
 * O áudio abre ao entrar numa sala, numa thread própria e com prazo. Quando o
 * prazo vence, a sala segue só com a conversa por escrito, e esta faixa diz isso
 * e o que fazer. Sem ela, a pessoa estaria numa sala muda sem saber por quê.
 *
 * Do retrato a cada quadro, e não de um evento: sair da sala muda o estado para
 * `fora_de_sala`, e a faixa apaga sozinha. Revelada antes de escrita, como a do
 * fone, pela mesma razão do `role="status"`.
 */
function desenharAberturaDoAudio(snapshot) {
  // O estado da abertura primeiro: quando a voz não abriu, é isso que se diz.
  // Com ela de pé, a faixa fala do microfone calado pelo sistema, se for o caso.
  const frase =
    ABERTURA_DO_AUDIO[snapshot.abertura_do_audio]?.frase ?? fraseDoMicrofoneCalado(snapshot);
  porOEscondido($("aviso-audio"), frase === null);
  if (frase !== null && $("aviso-audio-texto").textContent !== frase) {
    $("aviso-audio-texto").textContent = frase;
  }
}

/**
 * A frase do microfone que entrega zero exato, ou `null`. F1-microfone-macos.
 *
 * Do campo que a ponte manda, e só no macOS: é o sistema dele que entrega um
 * microfone bloqueado como silêncio sem erro. No Windows o consentimento é
 * lido antes de abrir, e a frase mandaria a pessoa a um menu que não existe.
 * A plataforma é a que `arrumarBarraDaJanela` (`base.js`) perguntou ao Rust.
 */
function fraseDoMicrofoneCalado(snapshot) {
  // O navegador que só deu o microfone sem o cancelamento de eco (a página: o
  // `semEcoPorque` do motor). Dito a quem fala, sem o porquê técnico.
  if (snapshot.telemetry?.cancelamento_de_eco_desligado === true) return SEM_CANCELAMENTO_DE_ECO;
  if (snapshot.telemetry?.microfone_entrega_silencio_digital !== true) return null;
  if ($("barra-janela").dataset.plataforma !== "macos") return null;
  return MICROFONE_EM_SILENCIO_NO_MACOS;
}

/**
 * Acende — ou apaga — a faixa de veredito da sessão.
 *
 * `deOnde` segue para a frase: ver `fraseDoVeredito`.
 */
function mostrarVeredito(veredito, deOnde = null) {
  const frase = fraseDoVeredito(veredito, deOnde);
  // **A faixa é da sessão em que o `connect` a apurou** (achado do CUA com
  // três sessões: na vista de A, a faixa mostrava a impressão de B, a última a
  // entrar). A camada das sessões a guarda com a sessão da vista e a troca
  // junto com a vista (`camada-sessoes.js`).
  if (typeof guardarOVereditoDaVista === "function") guardarOVereditoDaVista(frase);
  pintarVeredito(frase);
}

/** Desenha a faixa do veredito, ou a apaga com `null`. */
function pintarVeredito(frase) {
  // Mostrar a faixa **antes** de escrever nela. Um `role="status"` só é lido
  // quando o texto muda com a região já visível: escrever primeiro e revelar
  // depois faz vários leitores de tela tratarem a mudança como conteúdo que
  // sempre esteve ali, e o veredito passa calado por quem mais precisa dele.
  $("veredito").hidden = frase === null;
  $("veredito-texto").textContent = frase ?? "";
}

// ------------------------------------------------------------------- desenho

let identidadesApresentadas = Object.create(null);
/**
 * Se o servidor desta sessão conhece editar mensagem (protocolo 13), como o
 * último retrato disse. `false` até o primeiro retrato com o número.
 */
let mesaDeTextoNoServidor = false;
function apelidoApresentado(id, legado, mapa = identidadesApresentadas) {
  return apelidoNoRetrato(id, legado, mapa);
}
function desenhar(snapshot) {
  if (!snapshot) return;
  sincronizarIcone(snapshot).catch((falha) => console.warn("ícone do servidor:", falha));
  // O banner do servidor (protocolo 18), em `banner-do-servidor.js`.
  if (typeof sincronizarBanner === "function") {
    sincronizarBanner(snapshot).catch((falha) => console.warn("banner do servidor:", falha));
  }
  const novasIdentidades = snapshot.identidades_apresentadas ?? Object.create(null);
  if (JSON.stringify(novasIdentidades) !== JSON.stringify(identidadesApresentadas)) mensagensPorDesenhar = true;
  identidadesApresentadas = novasIdentidades;

  // **O tema do servidor antes de tudo** (tarefa 17d da F3): a sessão — e a
  // tela do fim — já se desenham com ele, ou sem ele.
  aplicarOTemaDoServidor(snapshot.tema_do_servidor ?? null);

  if (snapshot.ended) {
    mostrarFim(snapshot.ended);
    return;
  }

  // O primeiro quadro da sessão é onde o uptime começa a contar.
  if (comecoDaSessao === null) {
    comecoDaSessao = Date.now();
    // E é onde o histórico é lido: neste ponto o `connect` já anotou o servidor
    // em que se acabou de entrar, então a trilha nasce com ele dentro.
    recarregarTrilha();
  }

  // Antes de qualquer desenho: `desenharMensagens` a lê, e ela chega do
  // servidor como `may_remove_message` — resolvida no PERMISSIONS a partir das
  // permissões desta conexão, e não decidida aqui.
  podeRemoverMensagem = snapshot.may_remove_message === true;
  // E se o servidor conhece a edição (`servidorTemAMesaDeTexto`, em `base.js`).
  // O retrato da entrada não traz o número negociado, e uma reconexão pode
  // trazer outro: quando a resposta muda, a conversa é redesenhada, ou o
  // EDITAR ficaria como estava até alguém escrever.
  const temAMesa = servidorTemAMesaDeTexto(snapshot);
  if (temAMesa !== mesaDeTextoNoServidor) {
    mesaDeTextoNoServidor = temAMesa;
    mensagensPorDesenhar = true;
  }

  // A linha «ficou para trás · reconectando» some quando a geração nova está
  // no ar (`camada-sessoes.js`).
  if (typeof desenharFicouParaTras === "function") desenharFicouParaTras(snapshot);

  idDoRetratoLocal = snapshot.me == null ? null : String(snapshot.me);
  desenharTopo(snapshot);
  desenharCanais(snapshot);
  desenharOperador(snapshot);
  desenharLinha(snapshot);
  // A escolha entre transmissões mora em `palco-imagem.js`, que é quem sabe
  // qual está sendo recebida de fato — o anúncio de que alguém começou chega a
  // todo mundo, a imagem só a quem pediu.
  desenharTransmissoes(snapshot);
  abrirLinhaSozinho(snapshot);
  sincronizarMensagens(snapshot.messages_revision);
  sincronizarForaDoAr(snapshot.fora_do_ar_revision);
  // Os eventos da tela aos MODs da API 6, pela comparação com o retrato de
  // antes (rascunho da API 6, §7.2).
  avisarOsModsDaTela(snapshot);
  // E o desenho que a tela escondida engoliu, agora que ela pode ter altura.
  if (mensagensPorDesenhar) desenharMensagens();
  // Os retratos, quando a revisão anda. `desenharMensagens` é chamada de novo se
  // algo mudou — sem isso, uma imagem nova só apareceria na próxima mensagem.
  sincronizarRetratos(snapshot)
    .then((mudou) => {
      if (mudou) {
        desenharMensagens();
        desenharOperador(snapshot);
      }
    })
    .catch((falha) => console.warn("retratos:", falha));
  // Os perfis oficiais (0.19, `perfis.js`), quando o `perfis_revision` anda: o
  // armazém relê e redesenha o que mostra perfil. Antes das pessoas, para a
  // linha nova já sair com o nome exibido de agora.
  if (typeof sincronizarPerfis === "function") sincronizarPerfis(snapshot);
  desenharPessoas(snapshot);
  // Os volumes, do Rust: o deslizante nasce com a última leitura, e uma leitura
  // que mudou repinta os que não estão sob o dedo. Ver `volumesLidos`.
  lerVolumes()
    .then((mudou) => {
      if (mudou) pintarVolumesDoRoster();
    })
    .catch((falha) => console.warn("volumes:", falha));
  desenharTelemetria(snapshot);
  desenharAviso(snapshot);
  desenharAvisoDeFone(snapshot);
  desenharAvisoDoMicrofonePorVoz(snapshot);
  desenharAberturaDoAudio(snapshot);
  // Um lugar na chamada (protocolo 20): este aparelho foi tirado da chamada
  // porque a mesma conta entrou por outro (`camada-outro-aparelho.js`).
  if (typeof desenharChamadaTirada === "function") desenharChamadaTirada(snapshot);
  // O palco dos MODs sobre a chamada, também com a chamada escondida: sair da
  // sala o desmonta, e é este desenho que vê a sala mudar (`tela-chamada.js`).
  if (typeof desenharOPalcoDosMods === "function") desenharOPalcoDosMods(snapshot);

  // Os alertas da sala e da conexão comparam este quadro com o de antes, e por
  // isso vêm antes de `desenhado` ser trocado: o primeiro quadro da sessão (e
  // o seguinte à troca de sessão, que zera `desenhado`) não têm anterior.
  globalThis.alertasSonoros?.notarSala(desenhado, snapshot);
  globalThis.alertasSonoros?.notarEnlace(desenhado, snapshot);
  desenhado = snapshot;
  // Com os nós de MOD já recolocados: o som do que saiu da tela — a pessoa que
  // saiu da sala, o canal que sumiu — para, como o `<audio>` parava. Ver
  // `calarOsSonsQueSairamDaTela`, em `base.js`.
  calarOsSonsQueSairamDaTela();
  // Por último, o que a casca do navegador redesenha por cima deste quadro (P6,
  // `CASCA` em `base.js`). No desktop a lista está vazia.
  for (const f of CASCA.depoisDeDesenhar) f(snapshot);
}

/**
 * O cabeçalho: a marca, o servidor, o estado da conexão, o apelido e o
 * relógio.
 *
 * O bloco do servidor é o `TÓQUIO-3 / SERVER CENTRAL · 7743` do comp (§3.1),
 * com a segunda linha escrita `SERVIDOR · 7743`. Ele mora aqui e em mais lugar
 * nenhum — a ficha `C·02 / SERVER` que já o mostrou era um painel que o comp
 * não desenha, e saiu junto com a trilha voltando.
 */
function esvaziarBarraDoServidor() {
  // A comp deixa os dois campos vazios na entrada — `s.tela === "boot" ? ""`
  // nos dois. Sem isto a barra fica com o nome e o estado do servidor de onde
  // se acabou de sair, que é uma janela dizendo que está conectada a um
  // servidor de que já saiu. Foi o que apareceu em campo na tela inicial.
  const rotulo = $("barra-servidor-nome");
  rotulo.textContent = "";
  rotulo.removeAttribute("title");
  const sub = $("barra-servidor-sub");
  sub.textContent = "";
  delete sub.dataset.padrao;
  delete sub.dataset.frase;
}

function desenharTopo(snapshot) {
  // O estado do enlace **é** o subtítulo do servidor, e não um selo à parte: a
  // comp escreve `servidorSub: s.tela === "boot" ? "" : "SERVIDOR · CONEXÃO
  // SEGURA"`, numa barra que tem quatro coisas e mais nenhuma. Ele morava aqui
  // num `#padrao` próprio, com o retrato do servidor e o apelido ao lado, e os
  // três não cabiam nos 32px — o relato de campo foi «o ícone do servidor
  // cortado no meio lá em cima que o padding de conexão segura fora».
  //
  // As três frases são as três do `Trust` de `client.rs`. O `data-padrao`
  // continua sendo o nome do enum, que é por onde a folha escolhe a cor: uma
  // conexão não verificada não pode ser pintada como se fosse a boa.
  //
  // **A conexão segura não é dita** (0.19.1): é o estado normal, e o selo ao
  // lado de todo nome era ruído. SEM CONEXÃO e NÃO VERIFICADA continuam, que
  // são o aviso.
  const sub = $("barra-servidor-sub");
  sub.dataset.padrao = snapshot.link_state;
  const frase = {
    Offline: "Sem conexão",
    Unverified: "Servidor ainda não confirmado",
    Verified: "Conexão protegida",
  }[snapshot.link_state];
  // Só quando muda (2.0.9): escrever o mesmo texto troca o nó, e a cada troca
  // o motor refaz o estilo da sessão inteira, oito vezes por segundo.
  porOTexto(sub, frase && snapshot.link_state !== "Verified" ? `Servidor · ${frase}` : "Servidor");
  // **A frase inteira continua escrita, para o celular** (0.19.2): o selo do
  // topo do celular (`cel-selo-seguro`, um item do núcleo de confiança) a lia
  // do texto desta barra, e com o «CONEXÃO SEGURA» fora do desktop ele passou a
  // dizer só «SERVIDOR» — medido pela bancada do celular. O desktop cala o
  // estado bom; o selo do celular continua dizendo os três.
  sub.dataset.frase = frase ? `Servidor · ${frase}` : "Servidor";

  const nome = snapshot.server;
  const rotulo = $("barra-servidor-nome");
  if (nome) {
    // Como o `medido`, sem tirar o `title` que se põe logo abaixo: tirar e pôr a
    // cada desenho eram duas mudanças por nada (2.0.9).
    escreverOTexto(rotulo, nome);
    if (rotulo.classList.contains("ausente")) rotulo.classList.remove("ausente");
    // O `title` porque o nome pode ser mais largo que o bloco e sair em
    // reticências: o cabeçalho é o único lugar onde ele está por extenso.
    porOTitulo(rotulo, nome);
  } else {
    // Um servidor sem nome é ele não tendo mandado um, e não um nome vazio.
    naoMedido(rotulo, "Servidor sem nome");
  }

  desenharCabecaDoServidor(snapshot);
  desenharTrilha(snapshot);
}

/**
 * O nome do servidor no alto da coluna de salas, com o chip do estado da
 * conexão — a mesma informação do `#barra-servidor-*`, vestida como o canvas
 * 0.19 a desenha. O nome é o que o servidor anunciou, e o chip é uma das
 * frases do `Trust`.
 *
 * **O chip só aparece quando a conexão não está segura** (0.19.1): o SEGURA
 * ao lado de todo nome era ruído, e o endereço (`seele://<ip>`) também saiu
 * daqui. SEM CONEXÃO e NÃO VERIFICADA continuam, porque são o aviso.
 */
function desenharCabecaDoServidor(snapshot) {
  const nome = $("canais-servidor-nome");
  if (!nome) return;
  const escrever = (no, texto) => { if (no.textContent !== texto) no.textContent = texto; };
  escrever(nome, snapshot.server || "");
  porOTitulo(nome, snapshot.server || "");
  // Só aqui: o cabeçalho da conversa não repete o servidor (2.0.2).
  // O menu do nome do servidor fala pelo nome dele (`menu-servidor.js`).
  // Ele também guarda o retrato: as permissões dos itens vêm dele, a cada
  // quadro, e não da configuração, que só se redesenha aberta.
  if (typeof rotularOMenuDoServidor === "function") rotularOMenuDoServidor(snapshot);
  const chip = $("canais-servidor-chip");
  porODado(chip, "padrao", snapshot.link_state);
  porOEscondido(chip, !snapshot.link_state || snapshot.link_state === "Verified");
  escrever($("canais-servidor-chip-texto"), FRASES_DA_CABECA_DO_SERVIDOR.conexao[snapshot.link_state] ?? "");
  // O selo do servidor cego (ADR 0076), em `cego.js`.
  if (typeof desenharServidorCego === "function") desenharServidorCego(snapshot);
  desenharMarcaEApoioDoServidor(snapshot);
}

/**
 * **A imagem e a linha de apoio do cabeçalho da coluna** (Interface 2.0, o
 * protótipo aprovado `ServerMenu.tsx`).
 *
 * A imagem é a mesma que a trilha desenha (`iconeDesenhado`, de
 * `tela-server.js`, baixada só quando a revisão anda); sem imagem, a sigla do
 * nome, pela mesma regra da trilha (`sigla`). As duas são desenho: o nome
 * inteiro está ao lado, e o quadrado é `aria-hidden`.
 *
 * A linha de apoio diz só o que o app sabe. O protótipo escreve «Servidor de
 * amigos» para quem não hospeda, e o app não sabe de quem um servidor é: sabe
 * se ele roda nesta máquina (`onde_estou` responde `Guardado`, a mesma pergunta
 * de `tela-chamada.js`), e qual servidor é: o código dele
 * (`codigo_do_servidor_da_sessao`, da impressão do certificado) e o
 * `seele://nome` que aponta para esse código, se o serviço de contas o
 * conferiu (`apoioDoServidor`, em `camada-servidores.js`). Então: «Seu
 * servidor», o `seele://nome`, ou o código.
 *
 * **Nunca o IP:porta** (pedido do dono de 04/12, «nada de IP à vista»): o
 * endereço mora em Configurações › Este servidor › Conexão. Enquanto as
 * respostas não chegam, a linha fica vazia, para o código de quem hospeda não
 * piscar antes de virar «Seu servidor».
 */
let hospedagemDaCabeca = { chave: null, guardado: null, codigo: null };
/** O último retrato desenhado no cabeçalho, para redesenhar quando uma resposta chega. */
let retratoDaCabeca = null;

function perguntarSeOServidorEDestaMaquina(chave) {
  if (hospedagemDaCabeca.chave === chave) return;
  hospedagemDaCabeca = { chave, guardado: null, codigo: null };
  const redesenhar = () => {
    if (hospedagemDaCabeca.chave === chave && retratoDaCabeca) {
      desenharMarcaEApoioDoServidor(retratoDaCabeca);
    }
  };
  Promise.resolve()
    .then(() => invoke("onde_estou"))
    .catch(() => null)
    .then((onde) => {
      if (hospedagemDaCabeca.chave === chave) hospedagemDaCabeca.guardado = onde === "Guardado";
      redesenhar();
    });
  Promise.resolve()
    .then(() => invoke("codigo_do_servidor_da_sessao"))
    .catch(() => null)
    .then(async (codigo) => {
      if (hospedagemDaCabeca.chave !== chave || typeof codigo !== "string") return;
      hospedagemDaCabeca.codigo = codigo;
      redesenhar();
      if (typeof conhecerOsNomes === "function" && (await conhecerOsNomes([codigo]))) redesenhar();
    });
}

/**
 * **O ícone animado do servidor no cabeçalho** (protocolo 18): os bytes
 * pedidos pelo hash (`icone_animado_do_servidor`), uma vez por hash. Sem ele,
 * o ícone PNG de sempre (`iconeDesenhado`).
 */
let iconeAnimadoDaCabeca = { hash: null, uri: null };

function iconeAnimadoDoServidor(snapshot) {
  const hash = snapshot?.icone_animado_do_servidor?.hash ?? null;
  if (hash !== iconeAnimadoDaCabeca.hash) {
    iconeAnimadoDaCabeca.hash = hash;
    iconeAnimadoDaCabeca.uri = null;
    if (hash) {
      Promise.resolve()
        .then(() => invoke("icone_animado_do_servidor", { hash }))
        .catch(() => null)
        .then((uri) => {
          if (iconeAnimadoDaCabeca.hash !== hash) return;
          iconeAnimadoDaCabeca.uri = typeof uri === "string" && uri.startsWith("data:image/") ? uri : null;
          if (retratoDaCabeca) desenharMarcaEApoioDoServidor(retratoDaCabeca);
        });
    }
  }
  return iconeAnimadoDaCabeca.uri;
}

function desenharMarcaEApoioDoServidor(snapshot) {
  const marca = $("canais-servidor-marca");
  if (!marca) return;
  retratoDaCabeca = snapshot;
  const uri = iconeAnimadoDoServidor(snapshot)
    ?? (typeof iconeDesenhado === "object" && iconeDesenhado ? iconeDesenhado.uri : null);
  const imagem = $("canais-servidor-imagem");
  porImagemQueSeMexe(imagem, uri);
  porOEscondido(imagem, !uri);
  porOTexto($("canais-servidor-sigla"), uri || !snapshot.server ? "" : sigla(snapshot.server));
  porODado(marca, "imagem", uri ? "sim" : "nao");
  porOEscondido(marca, !uri && !snapshot.server);

  const sessao = typeof vistaDaJanela === "object" && vistaDaJanela ? `${vistaDaJanela.sessao ?? ""}:${vistaDaJanela.geracao ?? 0}` : "";
  perguntarSeOServidorEDestaMaquina(`${sessao}|${alvoDoServer ?? ""}`);
  const apoio = hospedagemDaCabeca.guardado === null
    ? ""
    : hospedagemDaCabeca.guardado
      ? FRASES_DA_CABECA_DO_SERVIDOR.seu
      : typeof apoioDoServidor === "function"
        ? apoioDoServidor(hospedagemDaCabeca.codigo)
        : "";
  const linha = $("canais-servidor-apoio");
  porOTexto(linha, apoio);
  porOEscondido(linha, !apoio);
}

/**
 * **O estado sob o nome da pessoa** (Interface 2.0; o protótipo escreve
 * «Disponível» com um ponto verde). Só o que o retrato já diz, no vocabulário
 * do glossário: fora de chamada, «Disponível» (ou «Sem conexão», com a ligação
 * caída); numa chamada, o que pesa mais primeiro — «Som desligado», depois
 * «Microfone desligado», «Falando», e «Na chamada». Com a voz noutra sessão, só
 * «Na chamada»: o microfone e o som daqui não são os de lá.
 *
 * É desenho, e não o anúncio: quem lê a tela ouve a troca pelo `#voz-estado`
 * (`role="status"`), e o botão do nome tem o nome acessível dele.
 */
function estadoDaPessoa(snapshot, vozNoutra) {
  const F = FRASES_DO_ESTADO_DA_PESSOA;
  if (snapshot.link_state === "Offline") return ["sem-conexao", F.semConexao];
  if (vozNoutra) return ["chamada", F.naChamada];
  if (!snapshot.voice_rooms?.some((sala) => sala.occupied_by_us)) return ["disponivel", F.disponivel];
  if (snapshot.total_isolation) return ["som-desligado", F.somDesligado];
  if (snapshot.muted) return ["microfone-desligado", F.microfoneDesligado];
  if (snapshot.speaking) return ["falando", F.falando];
  return ["chamada", F.naChamada];
}

function desenharEstadoDaPessoa(snapshot) {
  const linha = $("operador-estado");
  if (!linha) return;
  const vozNoutra = typeof vozNoutraSessao === "function" ? vozNoutraSessao() : null;
  const [chave, frase] = estadoDaPessoa(snapshot, vozNoutra);
  porOTexto(linha, frase);
  porODado(linha, "estado", chave);
  porOEscondido(linha, false);
}

/**
 * A sigla de um servidor, para a coluna de 60px.
 *
 * `TÓQUIO-3` vira `T3`, como no comp. A primeira letra de cada corrida de
 * letras ou algarismos, até três — e é abreviação de desenho, nunca um dado: o
 * nome inteiro está no cabeçalho e no nome acessível do botão. Uma sigla que
 * fosse a única forma do nome na tela seria informação perdida.
 */
function sigla(nome) {
  const partes = nome.toUpperCase().match(/[\p{L}\p{N}]+/gu);
  if (!partes) return "—";
  return partes
    .map((parte) => [...parte][0])
    .join("")
    .slice(0, 3);
}

/**
 * A sigla de um servidor que só se conhece pelo endereço.
 *
 * O histórico guarda endereço, apelido, último canal e data — e **não** o nome
 * que o servidor anuncia (`crates/seele-core/src/conhecidos.rs`: quatro
 * colunas, num arquivo dividido com o `connection`). Então a coluna de 60px abrevia o
 * que existe, que é o endereço.
 *
 * `sigla` não serve aqui e o motivo é concreto: a primeira letra de cada corrida
 * de `192.168.0.7` dá `110`, três algarismos que não são o endereço e que são os
 * **mesmos** para toda máquina daquela rede — uma abreviação que não distingue é
 * pior que nenhuma. Num IPv4 quem distingue é o último campo, que é como as
 * pessoas leem esses endereços em voz alta; num nome, a primeira etiqueta dele.
 *
 * O endereço inteiro fica no nome acessível do botão, que é o que um leitor de
 * tela anuncia. A sigla é abreviação de desenho, nunca um dado.
 */
function siglaDoAlvo(alvo) {
  // Sem a porta e sem os colchetes de um IPv6: nenhum dos dois identifica o
  // servidor, e os dois comeriam a coluna inteira.
  const host = alvo.replace(/:\d+$/, "").replace(/[[\]]/g, "");
  const ipv4 = /^\d{1,3}\.\d{1,3}\.\d{1,3}\.(\d{1,3})$/.exec(host);
  if (ipv4) return ipv4[1];
  const etiqueta = host.split(".")[0].toUpperCase();
  // Por ponto de código, pela mesma razão que `iniciaisDoApelido`: cortar por
  // índice parte um par substituto ao meio e desenha um caractere de
  // substituição no lugar da inicial.
  return [...etiqueta].slice(0, 3).join("") || SEM_MEDIDA;
}

/**
 * Relê o histórico do disco e redesenha a trilha com ele.
 *
 * Falhar não é motivo para tela nenhuma: a lista de atalhos é conveniência, e o
 * Rust já devolve lista vazia quando o arquivo não abre. O que sobra aqui é a
 * ponte cair, e nesse caso a trilha fica com o servidor atual — que é a coluna
 * como ela era antes desta lista existir.
 */
async function recarregarTrilha() {
  try {
    conhecidosDaTrilha = await invoke("conhecidos");
  } catch (falha) {
    console.warn("conhecidos:", falha);
    return;
  }
  // **O VOLTAR AO MEU SERVIDOR** (tarefa 20 da F7): sair não derruba mais o
  // servidor que esta janela hospeda, e quem foi visitar outro precisa do
  // caminho de volta. Só com a sessão **noutro** servidor (`Outro`): dentro do
  // próprio, oferecer voltar a ele seria oferecer entrar onde já se está. No
  // navegador, que não hospeda, a ponte responde que não há, e nada aparece.
  meuServidorNaTrilha = null;
  try {
    const [meu, onde] = await Promise.all([invoke("meu_servidor"), invoke("onde_estou")]);
    if (meu && onde === "Outro") {
      meuServidorNaTrilha = { alvo: meu.alvo, nome: meu.nome || "Seu servidor" };
    }
  } catch {
    meuServidorNaTrilha = null;
  }
  trilhaDesenhada = null;
  if (desenhado) desenharTrilha(desenhado);
}

/**
 * **Uma região da API 6 no modo `adicionar`** (rascunho §3; tarefa 5): o que os
 * MODs acrescentam, montado pelo caminho dos outros pontos, no contêiner da
 * região. Escondida quando ninguém acrescenta nada: uma faixa vazia é uma
 * régua sobre nada.
 *
 * **Reconciliada, e não repovoada** (pendência 63; lote R63 da F5). O tique
 * de 500 ms passa por aqui em cada região, e o `replaceChildren` de antes
 * tirava o conteúdo do MOD do documento e o punha de volta, e trocava o botão
 * da ação por um novo, que `acoesDasContribuicoes` monta a cada retrato: o
 * foco nele caía no `<body>` e a seleção no texto do MOD se desfazia, duas
 * vezes por segundo. Agora é o caminho da lista de pessoas
 * (`reconciliarALista`):
 *
 * - o conteúdo vem montado do registro, e é o mesmo nó entre um retrato e o
 *   seguinte (`montarContribuicao`): entra pelo marcador (`nosDeMod`), e não
 *   sai do documento;
 * - o botão da ação tem chave — o MOD e a ação, contados —, e o que já estava
 *   na tela fica, vestido com o botão montado agora. Pela posição, a saída da
 *   ação de um MOD daria o botão dela à ação do vizinho;
 * - **o clique age com o dado de agora**: o ouvinte é um só, no contêiner
 *   (`ligarAcoesDeApresentacao`), e lê os `data-*` do botão na hora do
 *   clique; o `vestirComo` os reescreve no botão reaproveitado — o canal do
 *   `compositor`, quando o canal aberto muda. Nada no botão guarda o retrato
 *   em que ele nasceu.
 *
 * `contexto` `null` é a região sem onde valer agora — o compositor sem canal
 * aberto —, e ela fica vazia.
 */
function aplicarARegiao(ponto, conteiner, alvo = "", contexto = {}) {
  if (!conteiner) return;
  // A região que a casca não tem fica vazia, e quem contribui para ela sabe
  // (`regiaoAusente`, em `base.js`; tarefa 5, Step 8).
  const vale = contexto !== null && !regiaoAusente(ponto);
  const conteudo = vale ? conteudoDasContribuicoes(ponto, alvo) : [];
  const acoes = vale ? acoesDasContribuicoes(ponto, alvo, contexto) : [];
  const vazia = conteudo.length + acoes.length === 0;
  // Vazia e sem nada na tela, o caso de quase todo quadro: nada a reconciliar.
  if (!vazia || conteiner.firstChild !== null) {
    const vezes = new Map();
    for (const botao of acoes) {
      const chave = `acao:${botao.dataset.modDaAcao}\u0000${botao.dataset.acaoDeMod}`;
      const vez = vezes.get(chave) ?? 0;
      vezes.set(chave, vez + 1);
      chaveNaLista.set(botao, `${chave}#${vez}`);
    }
    reconciliarALista(conteiner, [...nosDeMod(conteudo), ...acoes], ":scope > [data-acao-de-mod]");
  }
  ligarAcoesDeApresentacao(conteiner);
  // E o `hidden` só quando muda, como o texto do rodapé (`escreverOTexto`).
  if (conteiner.hidden !== vazia) conteiner.hidden = vazia;
}

/**
 * A coluna de 60px: o servidor em que se está, e os do histórico embaixo.
 *
 * O atual é desenhado à parte, e não como o primeiro da lista, porque ele pode
 * não estar nela: um servidor hospedado nesta máquina não é anotado no
 * histórico — `127.0.0.1` não é lugar aonde se volta — e é justamente ele que
 * esta coluna existe para dizer.
 *
 * Ele também sai da lista de baixo. Repeti-lo ali seria oferecer entrar onde já
 * se está, e a troca que isso dispararia é uma sessão derrubada para reabrir a
 * mesma sessão.
 */
function desenharTrilha(snapshot) {
  // A região `redes` antes da comparação abaixo: o que os MODs acrescentam muda
  // sem o histórico mudar, e a comparação só sabe do histórico.
  aplicarARegiao("redes", $("trilha-mods"));
  const nome = snapshot.server;
  // O ícone animado (protocolo 18) ganha do PNG quando há um.
  const uri = iconeAnimadoDoServidor(snapshot) ?? iconeDesenhado.uri;
  // Com várias sessões (E3 da 0.17, `camada-sessoes.js`), o histórico não
  // repete as abertas, e o VOLTAR AO MEU SERVIDOR vira o grupo NO AR.
  const varias = typeof variasSessoes === "function" && variasSessoes();
  const abertos = varias ? alvosAbertos() : new Set();
  const outros = conhecidosDaTrilha.filter((conhecido) => conhecido.alvo !== alvoDoServer && !abertos.has(conhecido.alvo));
  const voltar = varias ? null : meuServidorNaTrilha;
  // A chave inclui nome e presença de imagem: sem isso, um servidor que ganhou
  // distintivo desde o último desenho não seria redesenhado — a lista teria
  // mudado e a comparação diria que não.
  const chave = [
    varias ? "varias" : "uma",
    voltar ? `voltar|${voltar.alvo}|${voltar.nome}` : "",
    ...outros.map((conhecido) => `${conhecido.alvo}|${conhecido.nome ?? ""}|${conhecido.icone ? 1 : 0}|${conhecido.tem_icone_animado ? 1 : 0}|${typeof apoioDoConhecido === "function" ? apoioDoConhecido(conhecido) : ""}`),
  ].join("\n");
  if (
    trilhaDesenhada !== null &&
    trilhaDesenhada.nome === nome &&
    trilhaDesenhada.alvo === alvoDoServer &&
    trilhaDesenhada.icone === uri &&
    trilhaDesenhada.outros === chave
  ) {
    return;
  }
  trilhaDesenhada = { nome, alvo: alvoDoServer, icone: uri, outros: chave };

  vestirItemDaTrilha(
    $("trilha-server"),
    nome ? sigla(nome) : SEM_MEDIDA,
    // Um servidor sem nome é ele não tendo mandado um, e não um nome vazio — e
    // um botão sem nome acessível é anunciado pela sigla, que é desenho.
    nome || "servidor sem nome",
    uri,
  );

  // O VOLTAR AO MEU SERVIDOR vai primeiro, e pelo mesmo clique dos outros
  // (`pedirTrocaDeServidor`, com o nome na caixa): é um servidor como os outros,
  // e é o único que esta janela sabe que está no ar.
  const itemDeVoltar = voltar
    ? (() => {
        const linha = elemento("li");
        const botao = elemento("button", "trilha-item trilha-outro trilha-voltar");
        botao.type = "button";
        botao.dataset.alvo = voltar.alvo;
        botao.dataset.nome = voltar.nome;
        vestirItemDaTrilha(botao, sigla(voltar.nome), `Voltar a ${voltar.nome}`, null);
        botao.title = `Voltar a ${voltar.nome}`;
        linha.append(botao);
        return [linha];
      })()
    : [];
  repovoar(
    $("trilha-outros"),
    [...itemDeVoltar, ...outros.map((conhecido) => {
      const linha = elemento("li");
      const botao = elemento("button", "trilha-item trilha-outro");
      botao.type = "button";
      // O apelido viaja junto porque é com ele que se entra: o histórico guarda
      // com que nome se entrou da última vez em cada servidor, e trocar de
      // servidor sem levá-lo entraria com o apelido de outro lugar.
      botao.dataset.alvo = conhecido.alvo;
      botao.dataset.apelido = conhecido.apelido;
      // **Com nome e imagem**, agora que o histórico os guarda. O comentário
      // aqui dizia o contrário — «o histórico guarda endereços, e a imagem de um
      // servidor só existe enquanto se está dentro dele» — e era verdade e era
      // o defeito: uma coluna de endereços IP não é uma lista que alguém use
      // para escolher para onde voltar. Ninguém decora o IP do amigo.
      //
      // O endereço continua sendo o recuo, e é o certo: uma entrada anotada por
      // uma versão anterior, ou por uma visita pelo terminal, não tem nome.
      //
      // **Sem IP à vista** (pedido do dono de 04/12): o que separa dois
      // servidores de mesmo nome no rótulo é o `seele://nome` ou o código
      // (`apoioDoConhecido`, em `camada-servidores.js`), e não o endereço.
      // Uma linha antiga, sem nome nem código, diz «Servidor sem nome».
      const apoio = typeof apoioDoConhecido === "function" ? apoioDoConhecido(conhecido) : "";
      const rotulo = conhecido.nome || apoio || "Servidor sem nome";
      const nomeInteiro = conhecido.nome && apoio ? `${conhecido.nome} · ${apoio}` : rotulo;
      if (conhecido.tem_icone_animado && typeof imagemDoConhecido === "function") {
        imagemDoConhecido("icone_animado_do_conhecido", conhecido).then((animado) => {
          if (animado && botao.isConnected) vestirItemDaTrilha(botao, "", nomeInteiro, animado);
        });
      }
      vestirItemDaTrilha(
        botao,
        conhecido.nome ? sigla(conhecido.nome) : siglaDoAlvo(conhecido.alvo),
        nomeInteiro,
        // `uriDeIcone` de `tela-server.js`, e não uma cópia aqui: escrever
        // `image/png` num segundo arquivo é o que `frontend.rs` proíbe, e com
        // razão. A exceção que ele abre é para **um** lugar compor o tipo, e
        // são os mesmos bytes — os que o protocolo já provou serem PNG nas duas
        // pontas antes de este app os gravar em disco.
        conhecido.icone ? uriDeIcone(conhecido.icone) : null,
      );
      botao.title = rotulo;
      linha.append(botao);
      return linha;
    })],
  );
}

/**
 * Põe num botão da trilha o que couber em 56px, e o nome inteiro por baixo.
 *
 * A imagem ganha da sigla quando existe: numa coluna de ícones, uma imagem se
 * reconhece de relance e três letras se leem. Ela vai com `alt=""` porque o
 * botão já tem nome acessível — uma descrição aqui faria um leitor de tela
 * anunciar o mesmo servidor duas vezes seguidas.
 *
 * O `title` repete o nome acessível de propósito: o que está desenhado no botão
 * é uma abreviação, e quem usa o ponteiro não tem outro lugar onde ler o nome
 * inteiro de um servidor do histórico.
 */
function vestirItemDaTrilha(botao, abreviacao, nomeInteiro, uri) {
  if (uri) {
    const imagem = document.createElement("img");
    imagem.className = "trilha-icone";
    // Um GIF anima, e para com o movimento reduzido (`base.js`).
    porImagemQueSeMexe(imagem, uri);
    imagem.alt = "";
    botao.replaceChildren(imagem);
  } else {
    botao.textContent = abreviacao;
  }
  // Com a sigla à vista, o nome lido a inclui (WCAG 2.5.3: o nome contém o
  // que se vê); com a imagem, o nome basta.
  botao.setAttribute("aria-label", uri || !abreviacao || abreviacao === nomeInteiro ? nomeInteiro : `${nomeInteiro}, ${abreviacao}`);
  botao.title = nomeInteiro;
}

/**
 * As iniciais de um apelido, para o avatar das mensagens.
 *
 * `NUNES.S` vira `IS`, como no comp. Sem ponto, as duas primeiras letras;
 * com uma letra só, essa letra. Por ponto de código e não por índice de unidade
 * de código — um apelido que comece com emoji devolveria meio par substituto,
 * que é um caractere de substituição desenhado no lugar da inicial.
 *
 * É desenho e nunca dado: o nome inteiro está sempre ao lado, e o avatar sai
 * `aria-hidden` por isso mesmo.
 *
 * `iniciaisDoApelido` e não `iniciais`, que é o nome do comp: os scripts desta
 * janela dividem **um** escopo global (ADR 0019, e o topo de `base.js`), e a
 * tela de chamada desenha o mesmo avatar por cartão. Duas declarações de
 * `function iniciais` no mesmo escopo não são erro em lugar nenhum — a última
 * carregada simplesmente vence, e as duas telas passam a usar a regra de uma
 * delas. Quando a segunda existir, o lugar deste desenho é `base.js`, como o
 * `relogio` e o `marcaSync` que já moram lá.
 */
function iniciaisDoApelido(apelido) {
  // Quem não tem nome não tem iniciais (`NOME_DE_QUEM_NAO_TEM_NOME`).
  if (typeof NOME_DE_QUEM_NAO_TEM_NOME === "string" && apelido === NOME_DE_QUEM_NAO_TEM_NOME) return "?";
  const partes = apelido.split(".").filter((parte) => parte.length > 0);
  const primeira = [...(partes[0] ?? "")];
  const segunda = [...(partes[1] ?? "")];
  return ((primeira[0] ?? "") + (segunda[0] ?? primeira[1] ?? "")).toUpperCase();
}

/**
 * Os VoiceRooms e as Linhas, em duas listas com cabeçalho próprio.
 *
 * ---- ver quem está dentro antes de entrar ----
 *
 * A mudança de fundo do v3 (§6.2), e ela não custa protocolo nenhum: `voice_rooms_of`
 * popula `VoiceRoom.people` a partir de `room.roster(voice_room.id)` para **todo** VoiceRoom, e
 * não só para o ocupado. O produto sabia quem estava em cada sala e desenhava
 * uma barra de blocos no lugar dos nomes.
 *
 * ---- entrar é um botão, e sair também ----
 *
 * No v2 a linha inteira era o alvo do clique, sem rótulo e sem foco de teclado
 * — o ouvinte estava no `<ul>` e nenhum `<li>` era apertável. Agora cada VoiceRoom
 * traz um botão de 38px que diz o que faz.
 *
 * O comp escreve `VOCÊ ESTÁ AQUI` na sala de voz ocupado e não liga o botão a nada.
 * Aqui ele diz `SAIR DA SALA` e ejeta, e a divergência é deliberada: `sair`
 * ganhou lugar próprio no v3 justamente porque no v2 ninguém o achava, e o
 * único outro lugar em que ele existe é a tela de chamada. Trocar um botão
 * mudo por um botão morto seria repetir o erro que o v3 corrige. Que se está
 * dentro continua dito, e por duas vias: a marca laranja na borda da sala de voz e o
 * `(você)` ao lado do próprio nome na lista de quem está lá.
 */
/**
 * **A ordem que um MOD dá à navegação**, quando ele a substitui e é o escolhido
 * (rascunho §3, tarefa 5): `{ salas?, canais? }`, ou `null`.
 */
function arranjoDaNavegacao() {
  return arranjoDe("servidor.navegacao");
}

/** A ordem que o MOD escolhido dá a um ponto de lista, ou `null`. */
function arranjoDe(ponto) {
  if (regiaoAusente(ponto)) return null;
  const escolhida = contribuicoesDosMods.escolherSubstituicao(
    ponto,
    "",
    typeof modPreferidoPara === "function" ? modPreferidoPara(ponto) : "",
  ).escolhida;
  return escolhida?.conteudo ?? null;
}

/** Quantos grupos uma lista substituída mostra, e quanto do título de cada um. */
const TETO_DE_GRUPOS = 32;
const TETO_DO_TITULO_DE_GRUPO = 64;

/**
 * **As linhas do produto, na ordem e nos grupos que o MOD deu** (rascunho §3).
 *
 * As linhas são as que o produto montou — com ENTRAR, renomear e apagar —, e
 * só a ordem muda. **Ninguém some**: quem não está em grupo nenhum vai para um
 * grupo do produto, no fim, com o título do produto. Um identificador de quem
 * não está, ou repetido, é ignorado: a lista muda mais depressa do que o MOD a
 * reescreve. Um grupo sem ninguém presente não aparece.
 *
 * O título do grupo é texto do MOD, e por isso `textContent`, cortado.
 */
/**
 * **Quantos identificadores dos grupos de `arranjo` nenhuma linha usa**: os
 * que não estão em `ids`, e os repetidos (tarefa 5, Step 5). É o que
 * `emGrupos` deixa de fora calado, contado contra **todos** os identificadores
 * da lista: a lista de pessoas é ordenada seção a seção, e quem está noutra
 * seção não é ignorado.
 */
function quantosIgnorados(arranjo, ids) {
  if (!arranjo || !Array.isArray(arranjo.grupos)) return 0;
  const existem = new Set([...ids].map(String));
  const vistos = new Set();
  let ignorados = 0;
  for (const grupo of arranjo.grupos.slice(0, TETO_DE_GRUPOS)) {
    for (const id of (Array.isArray(grupo?.ids) ? grupo.ids : []).map(String)) {
      if (!existem.has(id) || vistos.has(id)) ignorados += 1;
      vistos.add(id);
    }
  }
  return ignorados;
}

function emGrupos(linhas, dados, arranjo, tituloDosOutros, classe = "canais-grupo") {
  if (!arranjo || !Array.isArray(arranjo.grupos)) return linhas;
  const porId = new Map(dados.map((dado, i) => [String(dado.id), linhas[i]]));
  const usadas = new Set();
  const saida = [];
  const cabecalho = (titulo) => {
    const item = elemento("li", classe, titulo);
    item.setAttribute("role", "presentation");
    return item;
  };
  for (const grupo of arranjo.grupos.slice(0, TETO_DE_GRUPOS)) {
    // **Um id repetido no mesmo grupo também é ignorado**, pelo `Set`: o
    // `filter` consulta `usadas` antes de o laço a encher, e o repetido
    // passava. Com a lista repovoada, a mesma fileira posta duas vezes só se
    // movia; reconciliada (`reconciliarALista`), a segunda vira uma fileira a
    // mais — a mesma sala duas vezes na coluna.
    const dele = [...new Set((Array.isArray(grupo?.ids) ? grupo.ids : []).map(String))]
      .filter((id) => porId.has(id) && !usadas.has(id));
    if (dele.length === 0) continue;
    saida.push(cabecalho(String(grupo.titulo ?? "").slice(0, TETO_DO_TITULO_DE_GRUPO)));
    for (const id of dele) {
      usadas.add(id);
      saida.push(porId.get(id));
    }
  }
  // Uma seção onde nenhum grupo do MOD tem ninguém fica como é: um subtítulo
  // OUTRAS PESSOAS sobre a seção inteira não diria nada.
  if (saida.length === 0) return linhas;
  const outras = dados.map((dado) => String(dado.id)).filter((id) => !usadas.has(id));
  if (outras.length > 0) {
    saida.push(cabecalho(tituloDosOutros));
    for (const id of outras) saida.push(porId.get(id));
  }
  return saida;
}

function desenharCanais(snapshot) {
  const voice_rooms = snapshot.voice_rooms.map((voice_room) => {
    // `voice_room` com sublinhado, e não `voice room`: aqui é **nome de
    // classe**, e um espaço faz o navegador aplicar duas classes — `voice` e
    // `room` — que não têm regra nenhuma. O `<li>` perdia padding, borda e
    // fundo, e a lista de salas aparecia grudada no canto. A varredura de
    // renomeação trocou `cage` pela forma em prosa aqui dentro.
    const item = elemento(
      "li",
      voice_room.occupied_by_us ? "voice_room aberto" : "voice_room",
    );
    // A coluna também é reconciliada, e a sala é a chave: o ENTRAR NA SALA
    // trocado a cada quadro saía da árvore de acessibilidade (pendência 63,
    // (b)). Ver `reconciliarALista`.
    chaveNaLista.set(item, `sala:${voice_room.id}`);

    const cabeca = elemento("span", "canal-cabeca");

    // **O nome é o botão de renomear**, como a comp da 0.9.0 o desenha — e não
    // um lápis ao lado dele. O alvo do gesto é a coisa que se quer mudar, que
    // é o que quem usa já tenta primeiro; um ícone à parte é um segundo
    // elemento na fileira para dizer o que o primeiro já diz.
    //
    // Só para quem administra as salas. Para os outros o nome continua sendo
    // texto — um botão que recusa é pior que a ausência dele, porque promete
    // um caminho e o fecha depois do clique.
    if (snapshot.may_manage_voice_rooms === true) {
      const nome = elemento("button", "voice_room-nome", voice_room.name);
      nome.type = "button";
      nome.title = `renomear ${voice_room.name}`;
      nome.setAttribute("aria-label", `Renomear ${voice_room.name}`);
      nome.addEventListener("click", () => {
        // O nome de agora, e não o do quadro em que este botão nasceu: a coluna
        // é reconciliada, e o botão atravessa os retratos com o ouvinte dele.
        const agora = desenhado?.voice_rooms?.find((sala) => sala.id === voice_room.id)?.name
          ?? voice_room.name;
        abrirNomear({
          titulo: "Renomear sala",
          rotulo: "Nome da sala",
          exemplo: agora,
          valor: agora,
          acao: "Renomear",
          aoConfirmar: (escolhido) =>
            invoke("renomear_voice_room", {
              voiceRoom: voice_room.id,
              name: escolhido,
            }),
        });
      });
      cabeca.append(nome);
    } else {
      cabeca.append(elemento("span", "voice_room-nome", voice_room.name));
    }
    // `4/8` — a ocupação em número. Ela não acompanha mais uma barra de blocos:
    // a lista de nomes logo abaixo é a mesma informação com os nomes dentro,
    // e duas leituras da mesma coisa numa coluna de 268px é uma a mais.
    cabeca.append(elemento("span", "voice_room-ocupacao", `${voice_room.people.length}/${voice_room.limit}`));

    const dentro = elemento("ul", "voice_room-dentro");
    if (voice_room.people.length === 0) {
      // Palavra, e não travessão: uma sala de voz vazia é uma medida, e o produto a
      // tem. O travessão é para o que ninguém mediu.
      dentro.append(elemento("li", "voice_room-vazio", "Ninguém aqui"));
    } else {
      dentro.append(...voice_room.people.map((pessoa) => linhaDeQuemEstaDentro(pessoa, snapshot)));
    }

    // **As ações sobem para a linha do nome**, como a comp da 0.9.0 as põe.
    //
    // Antes eram uma fileira própria embaixo, com `ENTRAR`/`SAIR` e o apagar
    // lado a lado. A comp separa por peso: o que se faz raramente — apagar,
    // sair — vira quadrado de 22px ao lado do nome; o que se faz sempre —
    // entrar — fica como barra de largura cheia, e **só quando se está fora**.
    //
    // Sair deixa de ser uma barra do tamanho de entrar. As duas nunca aparecem
    // juntas, e dar-lhes o mesmo peso fazia a lista parecer que oferecia as
    // duas o tempo todo.
    cabeca.append(elemento("span", "espaco"));
    // O chip do canvas 0.19: a sala em que esta janela está. É o mesmo dado de
    // `occupied_by_us` que já escolhe o botão VER A CHAMADA, dito também na
    // linha do nome.
    // Na coluna estreita só «AQUI» cabe na mesma linha do nome, da contagem e
    // do botão de apagar (`tela-sessao.css`, `.voice_room-aqui-longo`); o resto
    // da frase aparece quando a coluna tem largura, e fica no `title`.
    if (voice_room.occupied_by_us) {
      const aqui = elemento("span", "voice_room-aqui");
      aqui.title = "Você está nesta sala";
      aqui.append(elemento("span", "voice_room-aqui-longo", "Você está "), "aqui");
      cabeca.append(aqui);
    }

    // A última sala de voz vem desabilitada e não escondida: a razão de ela
    // não poder ir embora é coisa que se lê, e uma ausência não se lê.
    const apagar = botaoDeApagarVoiceRoom(voice_room, snapshot, snapshot.voice_rooms.length === 1);
    if (apagar) cabeca.append(apagar);

    // **A fileira da sala nunca sai da sala.** Ela tinha um botão de desligar —
    // o círculo com a haste em cima, o mesmo símbolo de um aparelho que se apaga
    // — e ele chamava `leave_voice_room`. Saiu a pedido de quem usa: quem sai da sala
    // sai pelo `SAIR DA SALA` escrito no operador, que é o único lugar onde essa
    // saída mora agora, e diz em palavras o que faz.
    //
    // O que sobrou na fileira é **navegação, e só**: entrar na sala, ou — se já
    // se está nela — voltar para a grade depois de ter ido ler um canal. Os dois
    // sentidos do antigo alternador `CONVERSA`/`CHAMADA` viraram isto: clica-se
    // na sala para ver a chamada, e no canal para ver a conversa.
    const dentro_da_sala = voice_room.occupied_by_us;
    const ir = elemento(
      "button",
      dentro_da_sala ? "voice_room-entrar aqui" : "voice_room-entrar",
      dentro_da_sala ? "Voltar à chamada" : "Entrar na sala",
    );
    ir.type = "button";
    ir.dataset.voice_room = String(voice_room.id);
    ir.dataset.dentro = dentro_da_sala ? "sim" : "nao";
    ir.dataset.senha_necessaria = voice_room.password_required ? "sim" : "nao";
    ir.title = dentro_da_sala
      ? `voltar para a grade de ${voice_room.name}; você já está dentro`
      : `entrar e falar com quem está em ${voice_room.name}`;
    item.append(cabeca, dentro, ir);
    // O que a casca acrescenta à sala (`CASCA.vestirASala`, em `base.js`; no
    // desktop, nada), na linha montada: antes da reconciliação, para ela casar
    // o acréscimo com o do quadro anterior em vez de tirá-lo.
    CASCA.vestirASala(item, voice_room, snapshot);
    return item;
  });
  // **`servidor.navegacao` substituído** (rascunho §3, tarefa 5): o MOD dá a
  // ordem e os grupos de cada lista, e as linhas são as de cima, do produto.
  const arranjo = arranjoDaNavegacao();
  identificadoresIgnorados.set(
    "servidor.navegacao",
    quantosIgnorados(arranjo?.salas, snapshot.voice_rooms.map((sala) => sala.id))
      + quantosIgnorados(arranjo?.canais, snapshot.channels.map((canal) => canal.id)),
  );
  const listaDeSalas = emGrupos(voice_rooms, snapshot.voice_rooms, arranjo?.salas, "Outras salas");
  // Deixar cada linha já filtrada antes de compará-la à da tela. Tirar e
  // devolver `hidden` em cada retrato interrompia o foco e o giro no WebKit.
  globalThis.CELULAR?.ajudante?.("prepararSalas")?.(listaDeSalas, snapshot);
  reconciliarALista($("lista-voice_rooms"), listaDeSalas);

  const linhas = snapshot.channels.map((linha) => {
    const item = elemento("li", null);
    // A coluna de canais também é reconciliada, e o canal é a chave: repovoada
    // a cada retrato, ela tirava do documento o botão que tinha o foco do
    // teclado, e o foco caía no `<body>` a cada tique (pendência 64). Os
    // ouvintes do canal são delegados no `#lista-linhas` e leem o id do botão
    // e o retrato de agora, e não um canal preso no quadro em que ele nasceu.
    chaveNaLista.set(item, `canal:${linha.id}`);

    // Botão de verdade, e não um `<li>` com `cursor: pointer`: o ouvinte estava
    // no `<ul>`, então a lista inteira era inalcançável pelo teclado e nenhum
    // leitor de tela a anunciava como algo que se aperta.
    const botao = elemento("button", linha.open ? "linha aberto" : "linha");
    botao.type = "button";
    botao.dataset.linha = String(linha.id);
    if (linha.open) botao.setAttribute("aria-current", "true");

    // O `#` é ASCII e está na face, então é caractere e não desenho. Decoração
    // ao lado do nome, e por isso sem nome acessível.
    const cerquilha = elemento("span", "linha-cerquilha", "#");
    cerquilha.setAttribute("aria-hidden", "true");
    botao.append(cerquilha, elemento("span", "linha-rotulo", linha.name));
    // **`canal.item`** — ícone, distintivo, contagem ou decoração que um MOD
    // põe ao lado do nome do canal. Dentro do botão, porque é dele que a linha
    // fala; o clique continua sendo o do produto — abrir o canal. Pelo
    // marcador, como os pontos da lista de pessoas (`noDeMod`).
    botao.append(...nosDeMod(conteudoDasContribuicoes("canal.item", String(linha.id))));

    // **As não lidas do canal** (a mesa de texto da 1.0). `Channel` traz
    // `nao_lidas` — quantas mensagens de outras pessoas chegaram com o canal
    // fechado — e `mencoes`, quantas delas chamam quem está logado. O core as
    // zera quando o canal abre, e o canal aberto vem sempre com zero: a conta
    // some ao abrir sem esta tela lembrar de nada.
    //
    // **A conta é desta sessão, e do que chegou**: fechar o app a zera, e o
    // que foi dito enquanto se estava fora não entra nela. Num servidor de
    // antes da 1.0 ela só anda nos canais já abertos nesta conexão (ele só
    // manda a conversa de um canal a quem o abriu).
    //
    // O número é o que se vê; a frase inteira é o que se ouve, porque «3» ao
    // lado de um nome não diz do que é a conta. E quem foi chamado lê um `@`
    // antes do número, e não só outra cor (`specs/06`).
    const marca = marcaDeNaoLidas(linha);
    if (marca) botao.append(marca);

    item.append(botao);
    // Irmãos do botão, e não filhos: um `<button>` dentro de outro não é
    // marcação válida, e o alvo do clique de abrir a Linha é a fileira inteira.
    //
    // **Empilhados e grudados**, o `×` em cima e o lápis embaixo, numa coluna de
    // 22px à direita do nome. Lado a lado eles roubariam 44px de uma coluna de
    // 268px, que é onde o nome do canal mora; a fileira tem 40px de altura e
    // duas caixas de 20 cabem nela sem que nada cresça.
    const apagar = botaoDeApagarLinha(linha, snapshot);
    const renomear = botaoDeRenomearLinha(linha, snapshot);
    if (apagar || renomear) {
      item.className = "linha-fileira";
      const controles = elemento("div", "linha-controles");
      if (apagar) controles.append(apagar);
      if (renomear) controles.append(renomear);
      item.append(controles);
    }
    if (linha.open) linhaAberta = linha.id;
    return item;
  });
  reconciliarALista($("lista-linhas"), emGrupos(linhas, snapshot.channels, arranjo?.canais, "Outros canais"));

  // Os dois formulários de criar sala só aparecem para quem pode criar. Quem
  // responde é o servidor, em `may_manage_voice_rooms`, resolvido pelo PERMISSIONS a
  // partir das permissões desta conexão. Esconder aqui não impede ninguém de
  // nada — `CreateVoiceRoom` de quem não tem `ManageVoiceRooms` é recusado lá, e há teste
  // de conformidade provando que a recusa é de lá. Isto é não oferecer o que
  // não ia funcionar.
  const pode = snapshot.may_manage_voice_rooms === true;
  // Os dois `+` dos cabeçalhos, no lugar dos formulários que a comp tirou.
  porOEscondido($("nova-voice_room"), !pode);
  porOEscondido($("nova-linha"), !pode);

  // O tamanho padrão da sala nova vem de uma sala que já existe, e não de um
  // número escrito no JavaScript: quem hospeda já disse que tamanho quer
  // quando montou o servidor, e repetir a escolha dele é mais honesto que
  // inventar quinze.
  //
  // A regra é anterior à comp e **sobreviveu a ela**: a comp tirou o campo de
  // lugares do formulário, e tirar um campo não é escolher um número. Ela
  // passou de valor inicial de um `<input>` a resposta guardada aqui, lida na
  // hora de criar.
  if (snapshot.voice_rooms.length > 0) {
    lugaresDeUmaSalaNova = snapshot.voice_rooms[0].limit;
  }
}

/**
 * **A sala de voz como item da lista** (Interface 2.0, fidelidade ao protótipo
 * aprovado, `desktop-conversa.png`): o alto-falante, o nome e quantas pessoas
 * estão dentro, numa linha só, e a linha inteira é o botão. O clique é o mesmo
 * ENTRAR NA SALA de antes (o mesmo `button[data-voice_room]`, com os mesmos
 * dados, que `alternarCanal` lê); já dentro, ele volta à chamada.
 *
 * É o `CASCA.vestirASala` do computador e da página no computador: a linha que
 * `desenharCanais` monta é a de sempre (e é a que o celular veste do jeito
 * dele, em `celular-servidor.js`), e aqui ela é rearrumada, sempre do mesmo
 * jeito para o mesmo estado e sem tocar na chave, como o contrato do
 * `vestirASala` pede (`base.js`).
 *
 * - O limite de lugares sai do número visível (o protótipo mostra só quantos
 *   estão dentro) e fica no nome acessível e na dica.
 * - Renomear deixa de ser o clique no nome, que agora entra: vira o lápis, que
 *   aparece com a lixeira ao passar o ponteiro ou com o foco na linha (os dois
 *   só para quem administra as salas, como antes).
 * - «Ninguém aqui» e o chip «Você está aqui» saem de vista: a sala vazia é a
 *   linha sem ninguém embaixo, e a sala em que se está fica marcada como a
 *   aberta.
 */
function vestirASalaComoItem(item, sala) {
  const cabeca = item.querySelector(".canal-cabeca");
  const ir = item.querySelector("button[data-voice_room]");
  if (!cabeca || !ir) return;
  const nome = cabeca.querySelector(".voice_room-nome");
  const ocupacao = cabeca.querySelector(".voice_room-ocupacao");
  const quantas = sala.people.length;
  const lugares = quantas === 1 ? "1 pessoa" : `${quantas} pessoas`;

  ir.replaceChildren(
    glifo("salaDeVoz"),
    elemento("span", "voice_room-titulo", sala.name),
    elemento("span", "voice_room-conta", String(quantas)),
  );
  ir.setAttribute(
    "aria-label",
    sala.occupied_by_us
      ? `Voltar à chamada em ${sala.name}, ${lugares} de ${sala.limit}`
      : `Entrar na sala ${sala.name}, ${lugares} de ${sala.limit}`,
  );

  const controles = elemento("span", "voice_room-controles");
  if (nome && nome.tagName === "BUTTON") {
    // O botão de renomear de `desenharCanais`, com o ouvinte dele, vestido de
    // lápis: o nome visível agora mora no botão de entrar.
    nome.replaceChildren(glifo("lapis"));
    nome.classList.add("voice_room-renomear");
    controles.append(nome);
  } else if (nome) {
    nome.remove();
  }
  ocupacao?.remove();
  cabeca.querySelector(".voice_room-aqui")?.remove();
  cabeca.querySelector(".espaco")?.remove();
  const apagar = cabeca.querySelector(".voice_room-apagar");
  if (apagar) controles.append(apagar);
  cabeca.prepend(ir);
  if (controles.childNodes.length > 0) cabeca.append(controles);
  item.querySelector(".voice_room-vazio")?.closest("li")?.remove();

  // Quem está dentro: a foto pequena (as iniciais, sem foto) antes do nome, e
  // o estado como dado da linha, para a folha desenhar as barras de quem fala
  // no lugar da palavra (a palavra continua lá, para o leitor de tela).
  const linhas = item.querySelectorAll(".voice_room-dentro > li.voice_room-pessoa");
  sala.people.forEach((pessoa, i) => {
    const linha = linhas[i];
    if (!linha) return;
    linha.dataset.estado = pessoa.muted ? "mudo" : pessoa.speaking ? "fala" : "quieto";
    const nomeDaLinha = linha.querySelector(".voice_room-pessoa-nome")?.textContent ?? "";
    const foto = elemento("span", "voice_room-pessoa-foto", iniciaisDoApelido(nomeDaLinha));
    foto.setAttribute("aria-hidden", "true");
    vestirAvatar(foto, pessoa.id);
    linha.prepend(foto);
  });
}

/**
 * A marca de não lidas de um canal, ou `null` quando não há o que contar.
 *
 * Dois nós: o que se vê (`@` quando alguma chama quem está logado, e o
 * número, com teto de «99+» para a fileira não crescer) e a frase que o leitor
 * de tela anuncia junto com o nome do canal.
 */
function marcaDeNaoLidas(linha) {
  const quantas = Number(linha.nao_lidas ?? 0);
  if (linha.open || !(quantas > 0)) return null;
  const chamadas = Number(linha.mencoes ?? 0);
  const marca = elemento("span", chamadas > 0 ? "linha-nao-lidas com-chamada" : "linha-nao-lidas");
  const visto = elemento("span", "linha-nao-lidas-conta", `${chamadas > 0 ? "@ " : ""}${quantas > 99 ? "99+" : quantas}`);
  visto.setAttribute("aria-hidden", "true");
  const dito = elemento(
    "span",
    "linha-nao-lidas-frase",
    chamadas > 0
      ? FRASES_DA_CONVERSA.naoLidasComMencao(quantas, chamadas)
      : FRASES_DA_CONVERSA.naoLidas(quantas),
  );
  marca.append(visto, dito);
  return marca;
}

/**
 * Uma pessoa na lista de quem está dentro de uma sala de voz.
 *
 * O comp marca o estado com um ponto colorido e nada mais.
 * `specs/06-clientes-gui.md` proíbe informação que só a cor carregue, e um ponto
 * é também só forma — então o que muda o estado vira **palavra**: `fala` e
 * `mudo`. O repouso não ganha palavra nenhuma, pela mesma razão que a pastilha
 * `EM ESCUTA` do roster não ganha bloco: é onde toda linha está quase sempre, e
 * marcá-lo é não marcar nada.
 *
 * O glifo continua, desenhado e `aria-hidden`: ele é o que dá a varredura da
 * coluna de relance, e quem escuta a tela já recebe a palavra.
 */
function linhaDeQuemEstaDentro(pessoa, snapshot) {
  const item = elemento("li", "voice_room-pessoa");
  chaveNaLista.set(item, `pessoa:${pessoa.id}`);
  item.append(glifo(pessoa.speaking ? "falando" : "silencio"));
  // O nome da linha (0.19, um nome só): o exibido do perfil, ou o apelido.
  const exibido = typeof perfilOficial === "function" ? perfilOficial(pessoa.id)?.nome_exibido?.trim() : "";
  item.append(elemento("span", "voice_room-pessoa-nome", exibido || apelidoApresentado(pessoa.id, pessoa.nickname)));
  if (pessoa.is_self) item.append(elemento("span", "voice_room-pessoa-eu", "(você)"));
  if (pessoa.muted) {
    item.append(elemento("span", "voice_room-pessoa-marca", "mudo"));
  } else if (pessoa.speaking) {
    item.append(elemento("span", "voice_room-pessoa-marca", "fala"));
  }
  // **Sem porta de moderação aqui.** A comp da 0.9.0 desenha esta lista como
  // uma lista de nomes e mais nada, e a porta foi para o nome da pessoa na
  // faixa da direita — ver o ouvinte de `lista-roster` em `camada-moderar.js`.
  return item;
}

/**
 * O glifo de um botão do operador (microfone, fone), **trocado só quando o
 * desenho muda**. O tique refazia o `<svg>` e o punha no lugar do anterior
 * duas vezes por segundo: uma troca de nó debaixo do ponteiro (no WebKit, o
 * clique que começa num nó e termina noutro se perde), e um registro que
 * acordava os espelhos do botão (`composicao-0174.js`).
 *
 * O que foi posto fica anotado no próprio botão (`glifoPosto`), e não num
 * mapa deste arquivo: não é estado de sessão nenhuma. Se outro código trocou
 * os filhos do botão, a anotação não casa e o glifo é posto de novo.
 */
function porOGlifoComEstado(botao, nome, cortado, rotulo) {
  const posto = botao.glifoPosto;
  const chave = `${nome}\n${cortado ? "cortado" : "inteiro"}\n${rotulo}`;
  if (posto && posto.chave === chave && botao.firstChild === posto.no && botao.lastChild === posto.no) return;
  const no = glifoComEstado(nome, cortado, rotulo);
  botao.replaceChildren(no);
  botao.glifoPosto = { chave, no };
}

/** A tira do operador, no rodapé da coluna de canais. */
function desenharOperador(snapshot) {
  aplicarARegiao("operador.barra", $("operador-mods"));
  // Um nome só (0.19): o exibido do perfil oficial, ou o apelido.
  const exibidoDoOperador = typeof perfilOficial === "function" ? perfilOficial(snapshot.me)?.nome_exibido?.trim() : "";
  // Tudo daqui para baixo escreve só o que mudou (`porOTexto` e as irmãs, em
  // `base.js`): este desenho roda a cada tique, com o retrato quase sempre
  // igual ao de antes.
  porOTexto($("operador-nome"), exibidoDoOperador || apelidoApresentado(snapshot.me, snapshot.nickname));
  // **Embaixo do nome, nem «operador» nem a sala** (0.19, pedido do dono): a
  // sala em que se está já vem marcada na lista de salas e no painel da
  // chamada. O que fica embaixo, desde a Interface 2.0, é o estado da pessoa
  // (o protótipo aprovado: «Disponível», «Microfone desligado»…), uma palavra
  // e não uma frase de sala (`desenharEstadoDaPessoa`).
  porOEscondido(document.querySelector("#tela-sessao .operador-rotulo"), true);
  desenharEstadoDaPessoa(snapshot);
  // O apelido também abre a linha de escrever, como no canvas: `alex ❯`.
  const prompt = document.querySelector("#form-mensagem .prompt");
  const fraseDoPrompt = `${apelidoApresentado(snapshot.me, snapshot.nickname)} \u276f`;
  if (prompt && prompt.textContent !== fraseDoPrompt) prompt.textContent = fraseDoPrompt;
  // O próprio retrato, no quadrado que já mostrava a inicial. `snapshot.me` é
  // quem esta janela é para o servidor; sem ele não há a quem pedir a imagem.
  // A inicial ao lado do nome, como a comp a desenha — e é a mesma que a prévia
  // do perfil mostra para quem não pôs imagem, para que as duas contem a mesma
  // coisa sobre a mesma pessoa.
  // A inicial vai a `vestirAvatar` como argumento, e não escrita antes: com
  // retrato, escrevê-la e apagá-la em seguida eram duas trocas por tique.
  vestirAvatar($("operador-inicial"), snapshot.me, (snapshot.nickname || "?").trim().charAt(0).toUpperCase());
  // E a capa de quem usa, **no fundo da barra do operador inteira** (rascunho
  // §4; o pedido do dono, reafirmado em 08/10). O microfone, o fone e o SAIR
  // são do núcleo (§10): ficam sobre placas opacas da cor do fundo nativo, com
  // o contraste que têm sem capa (as placas, em `tela-sessao.css`).
  if (snapshot.speaking) anotarQuemFala(snapshot.me);
  const barraDoOperador = document.querySelector("#tela-sessao .operador");
  if (barraDoOperador) vestirCapa(barraDoOperador, snapshot.me);

  // **SAIR DA SALA ou SAIR DO SERVIDOR, a cada quadro.** O rótulo só era
  // reescrito pelo desenho da chamada, e só com a chamada na frente: quem saía
  // da sala pela chamada voltava à conversa com o rodapé ainda dizendo SAIR DA
  // SALA, e quem entrava pela lista via SAIR DO SERVIDOR até abrir a grade. O
  // simulador do iOS achou o primeiro em 05/10/2026. A função é de
  // `tela-chamada.js`, que carrega antes do primeiro quadro.
  desenharORodapeDoOperador(snapshot.voice_rooms.find((c) => c.occupied_by_us) ?? null, snapshot.minha_transmissao);

  // O botão diz em que estado o microfone está, e não o que apertá-lo vai
  // fazer. Um botão escrito com o verbo é um botão que ninguém sabe ler quando
  // volta a olhar para a tela.
  // **Ícones, como a comp da 0.9.0 os desenha**, e não mais as palavras que
  // estavam aqui. O microfone é uma cápsula com haste e pé; o som, um fone com
  // arco e duas conchas — e os dois ganham uma **barra diagonal** quando estão
  // desligados.
  //
  // A barra não é enfeite: é ela que carrega o estado sem depender de cor, que
  // é o que `06-clientes-gui.md` cobra. Um microfone laranja contra um cinza
  // some da leitura de quem não distingue os dois; um cortado contra um
  // inteiro, não. E o `aria-label` diz a mesma coisa em palavra, para quem não
  // vê nenhum dos dois.
  // Só o Ramal do computador mantém a faixa à vista sem chamada. O painel
  // reconhece também a voz em outro servidor e a ligação pessoal.
  const origem = typeof origemDaChamada === "function" ? origemDaChamada(snapshot) : null;
  if (origem?.tipo === "fora") {
    desenharOPainelDaChamada(snapshot, origem);
    escreverOTexto($("voz-estado"), FRASES_DO_RAMAL.foraDaVoz);
    return;
  }
  const mudo = $("botao-mudo");
  // **No modo tecla, a tecla pelo nome.** «abre na tecla» dizia que há uma e não
  // qual — e ela se troca em CONFIGURAÇÕES · ATALHOS e fica gravada. A mesma
  // `teclaDeFalar` que o `keydown` do fim deste arquivo compara, então a frase
  // não diz uma tecla enquanto o ouvinte escuta outra.
  const comoAbre = {
    PushToTalk: `Fale segurando ${nomeDaTecla(teclaDeFalar)}`,
    VoiceActivated: "Microfone liga quando você fala",
    Open: "Microfone sempre ligado",
  }[snapshot.voice_mode] ?? "Microfone disponível";
  const estadoDoMicrofone = snapshot.muted ? "Microfone desligado" : comoAbre;
  const mudoRotulo = estadoDoMicrofone + (!snapshot.muted && snapshot.speaking ? " · falando" : "");
  // **Com a voz noutra sessão** (E3 da 0.17), o `title` diz de qual: lido
  // aqui, antes de escrevê-lo, para ele ser escrito uma vez só por quadro.
  const vozNoutra = typeof vozNoutraSessao === "function" ? vozNoutraSessao() : null;
  porOGlifoComEstado(mudo, "microfone", snapshot.muted, mudoRotulo);
  porOAtributo(mudo, "aria-label", mudoRotulo);
  porOTitulo(mudo, `${estadoDoMicrofone}${vozNoutra ? ` em ${vozNoutra}` : ""} · ${snapshot.muted ? "reativar" : "silenciar"}`);
  porODado(mudo, "ativo", snapshot.muted ? "sim" : "nao");

  const surdo = $("botao-surdo");
  const surdoRotulo = snapshot.total_isolation ? "Som desligado" : "Som ligado";
  porOGlifoComEstado(surdo, "fone", snapshot.total_isolation, surdoRotulo);
  porOAtributo(surdo, "aria-label", surdoRotulo);
  // **«ninguém» dizia gente, e ele cala a tela também.**
  //
  // O isolamento total silencia todas as fontes de uma vez — é o `set_master` do
  // misturador, e está escrito em `voice.rs` que quem se isola «não ouve nem a
  // voz nem a tela». A decisão é boa; o que faltava era a interface contá-la.
  //
  // Custou uma investigação inteira: «sem áudio na transmissão» levou a cruzar
  // dois logs, medir cadeia por cadeia e provar que o som saía, chegava e era
  // misturado — para no fim ser «tava com o áudio mutado, não sabia que mutava a
  // live também».
  porOTitulo(surdo, snapshot.total_isolation
    ? "Ligar o som de novo"
    : "Desligar todo o som, inclusive o da tela compartilhada");
  porODado(surdo, "ativo", snapshot.total_isolation ? "sim" : "nao");

  // A linha que substituiu o botão de falar: o que o microfone e o som estão
  // fazendo, nas palavras da comp — «microfone aberto · ouvindo».
  //
  // **Três coisas diferentes, e a frase dizia duas delas ao mesmo tempo.** A
  // validação nativa de 20/09/2026: «o cabeçalho dizia "microfone aberto"
  // enquanto o modo selecionado era TECLA». Eram dois itens da mesma lista —
  // «microfone aberto» e «abre com a tecla» —, e o primeiro afirmava sobre
  // **agora** o que só é verdade enquanto a tecla está apertada.
  //
  // As três, na ordem em que quem lê precisa delas:
  //
  // 1. **o aparelho**: mudo ou não. É a única que a pessoa muda com um clique;
  // 2. **como ele abre**: na tecla, por voz, ou sempre. «Aberto» sem ressalva
  //    passou a querer dizer só o terceiro caso, que é o único em que ele
  //    está aberto o tempo todo;
  // 3. **se está indo ao ar agora**, que é o que `speaking` mede.
  //
  // **E só quando muda** (pendência 63; lote R63): a linha é `role="status"` e
  // está à vista, e o tique a reescrevia com o mesmo texto duas vezes por
  // segundo — uma região viva mexida sem nada para dizer. Ver `escreverOTexto`.
  // **Com a voz noutra sessão** (E3 da 0.17), a linha diz para onde a tecla
  // e o microfone vão — a sessão com o foco —, e que aqui não se fala nem se
  // ouve. Dizer «microfone abre enquanto segura ESPAÇO · ouvindo» nesta vista
  // afirmaria sobre esta conversa o que é da outra. A tecla nunca traz a voz
  // para cá: só entrar numa sala daqui.
  //
  // O painel da chamada acima do nome (Interface 2.0, `painel-chamada.js`):
  // aqui, depois do microfone e do fone que ele espelha, e antes da saída da
  // voz noutra sessão — que é justamente um dos casos em que ele aparece.
  if (typeof desenharOPainelDaChamada === "function") desenharOPainelDaChamada(snapshot, origem);
  if (vozNoutra) {
    escreverOTexto($("voz-estado"), [
      snapshot.voice_mode === "PushToTalk"
        ? FRASES_DAS_SESSOES.teclaFalaEm(nomeDaTecla(teclaDeFalar), vozNoutra)
        : FRASES_DAS_SESSOES.microfoneDe(vozNoutra),
      FRASES_DAS_SESSOES.aquiSemVoz,
    ].join(" · "));
    return;
  }
  escreverOTexto($("voz-estado"), [
    estadoDoMicrofone,
    // A tecla fora da janela, quando ela vale ou quando está ligada e não
    // vale: só no modo tecla e com o microfone vivo, que é quando «segura F»
    // está escrito logo antes.
    !snapshot.muted && snapshot.voice_mode === "PushToTalk" ? teclaGlobalNaLinha() : null,
    // E a linha de estado diz o mesmo: quem lê «não está ouvindo» entende
    // «ninguém está falando comigo», e não «o som da tela também está calado».
    snapshot.total_isolation ? "não está ouvindo nada, nem a tela" : "ouvindo",
    !snapshot.muted && snapshot.speaking ? "falando" : null,
  ]
    .filter(Boolean)
    .join(" · "));
}

/**
 * A barra do canal aberto: `#` e o nome, como no comp v3.
 *
 * `LINHA geral` virou `# geral`: a palavra estava dizendo o que o `#` ao lado
 * já dizia, e o cabeçalho da coluna tem um botão a mais agora.
 *
 * Sem canal aberto a frase é uma frase, e não um travessão: nenhum canal
 * aberto é um estado que o produto conhece e sabe nomear, ao contrário de um
 * campo que ninguém mediu.
 */
function desenharLinha(snapshot) {
  const aberta = snapshot.channels.find((linha) => linha.open);

  // **O nome é o botão de renomear**, a mesma regra das salas de voz: o alvo do
  // gesto é a coisa que se quer mudar, e não um lápis ao lado dela.
  //
  // Aqui, e não na lista da esquerda, porque lá o nome já é o botão que **abre**
  // o canal — dois verbos no mesmo alvo. Nesta barra ele é título e não
  // navegação, então o alvo está livre. O preço é que se renomeia o canal em que
  // se está, e não qualquer um da lista; o ganho é uma fileira que não cresce um
  // ícone por ação.
  //
  // Só para quem administra. Para os outros continua sendo texto — um botão que
  // recusa é pior que a ausência dele, porque promete um caminho e o fecha
  // depois do clique.
  const pode = aberta !== undefined && snapshot.may_manage_voice_rooms === true;
  const nome = trocarONomeDaLinha(pode);

  // Só o que mudou, como o resto do quadro (`base.js`): o nome do canal é um
  // botão, e o texto dele trocado a cada tique trocava o nó debaixo do ponteiro.
  porOTexto(nome, aberta ? aberta.name : "nenhum canal aberto");
  porAClasse(nome, "linha-nome-vazio", !aberta);
  // O rótulo da caixa de escrever diz em que canal a mensagem vai.
  const rotuloDoCanal = $("compor-rotulo-canal");
  if (rotuloDoCanal) porOTexto(rotuloDoCanal, aberta ? `#${aberta.name}` : "");
  // E o campo também, como no protótipo aprovado da 2.0 («Escrever em #geral»,
  // a mesma frase do celular): no computador o rótulo de cima fica só para o
  // leitor de tela (`fidelidade-2.css`), e a dica do Enter mora embaixo do
  // campo. O texto de um MOD no campo (a região `compositor`) fica: só se
  // troca o de fábrica ou o que esta linha escreveu.
  const campo = $("campo-mensagem");
  if (campo.placeholder === EXEMPLO_DE_FABRICA || campo.placeholder === exemploEscrito) {
    exemploEscrito = aberta ? `Escrever em #${aberta.name}` : "Escrever no canal";
    porOAtributo(campo, "placeholder", exemploEscrito);
  }
  if (pode) {
    porOTitulo(nome, `renomear #${aberta.name}`);
    porOAtributo(nome, "aria-label", `Renomear o canal ${aberta.name}`);
  }

  // **`canal.cabecalho`** — o que um MOD acrescenta à barra do canal aberto.
  //
  // Repovoado e não reconstruído: os nós vêm montados do registro, e movê-los
  // preserva o que eles seguram. Sem canal aberto não há alvo, e a faixa fica
  // vazia — uma contribuição de canal sem canal é uma afirmação sobre nada.
  // **`canal.cabecalho` substituído** (rascunho §3, tarefa 5): o MOD desenha o
  // miolo, entre o nome do canal e a lupa, e os dois continuam do produto — o
  // nome é também o botão de renomear. Os acréscimos de outros MODs seguem ao
  // lado, em `#canal-cabecalho-mods`.
  const miolo = $("canal-cabecalho-miolo");
  const cabecalhoNaCasca = !regiaoAusente("canal.cabecalho");
  if (miolo) {
    const escolhida = aberta && cabecalhoNaCasca
      ? contribuicoesDosMods.escolherSubstituicao(
        "canal.cabecalho",
        String(aberta.id),
        typeof modPreferidoPara === "function" ? modPreferidoPara("canal.cabecalho") : "",
      ).escolhida
      : null;
    const desenho = escolhida ? montarContribuicao(escolhida, String(aberta.id)) : null;
    repovoar(miolo, desenho ? [desenho] : []);
    porOEscondido(miolo, !desenho);
  }

  const noCabecalho = $("canal-cabecalho-mods");
  if (noCabecalho) {
    repovoar(
      noCabecalho,
      aberta && cabecalhoNaCasca
        ? [
          ...conteudoDasContribuicoes("canal.cabecalho", String(aberta.id)),
          ...acoesDasContribuicoes("canal.cabecalho", String(aberta.id), { canal: aberta.id }),
        ]
        : [],
    );
    ligarAcoesDeApresentacao(noCabecalho);
  }

  // A região `compositor`, acima da fileira de escrever (rascunho §3). Sem canal
  // aberto não há onde escrever, e ela fica vazia como as ferramentas.
  aplicarARegiao("compositor", $("compositor-mods"), "", aberta ? { canal: aberta.id } : null);

  // **`compositor.ferramentas`** — botões que entregam conteúdo a quem escreve.
  //
  // Elas não enviam nada: o §6 do plano é explícito em «botões, comandos e
  // seletores que entregam conteúdo para revisão/envio do usuário». O que o
  // MOD recebe é o clique; o que ele faz com ele é pôr texto no campo pelo
  // caminho dele, e quem aperta ENVIAR continua sendo a pessoa.
  const ferramentas = $("compositor-ferramentas");
  if (ferramentas) {
    repovoar(
      ferramentas,
      aberta
        ? acoesDasContribuicoes("compositor.ferramentas", "", { canal: aberta.id })
        : [],
    );
    ligarAcoesDeApresentacao(ferramentas);
  }
}

/**
 * Devolve o `#linha-nome` do tipo certo, trocando o elemento só quando precisa.
 *
 * `<button>` para quem renomeia, `<span>` para quem lê. A troca acontece uma vez
 * por mudança de permissão, e não a cada desenho: este módulo redesenha duas
 * vezes por segundo, e recriar o nó toda vez tiraria o foco do teclado de quem
 * estivesse justamente ali.
 */
function trocarONomeDaLinha(pode) {
  const atual = $("linha-nome");
  const querido = pode ? "BUTTON" : "SPAN";
  if (atual.tagName === querido) {
    if (!pode) {
      atual.removeAttribute("title");
      atual.removeAttribute("aria-label");
    }
    return atual;
  }

  const novo = elemento(pode ? "button" : "span", "linha-nome");
  novo.id = "linha-nome";
  if (pode) {
    novo.type = "button";
    // O canal vem do último snapshot desenhado, e não de uma captura de quando
    // este botão nasceu: entre a criação e o clique alguém pode ter aberto outro
    // canal, e renomear o de antes seria renomear o que ninguém está vendo.
    novo.addEventListener("click", () => {
      const alvo = desenhado?.channels?.find((linha) => linha.open);
      if (!alvo) return;
      abrirNomear({
        titulo: "Renomear canal",
        rotulo: "Nome do canal",
        exemplo: alvo.name,
        valor: alvo.name,
        acao: "Renomear",
        aoConfirmar: (escolhido) =>
          invoke("renomear_linha", { channel: alvo.id, name: escolhido }),
      });
    });
  }
  atual.replaceWith(novo);
  return novo;
}

/**
 * A conversa que esta tela tem em mãos, e qual revisão ela é.
 *
 * O `snapshot` não a carrega mais. Ele carregava, e o preço era clonar em Rust
 * cada apelido e cada corpo já ditos, serializar tudo em JSON e reconstruir
 * todos os nós do DOM — a cada 500 ms e a cada evento. O custo crescia com a
 * conversa, então uma sessão longa ficava lenta de escrever. Apareceu num teste
 * entre duas máquinas, que é onde uma conversa dura o bastante.
 *
 * Agora o snapshot diz só um número, e este módulo busca a lista quando ele
 * muda. `seele_core::Changed` já sabia disto desde sempre — a documentação dele
 * diz que uma casca que compara dois snapshots para descobrir que chegou
 * mensagem é uma casca refazendo o trabalho do core. Era o que esta fazia.
 */
let mensagens = [];
let revisaoDesenhada = null;
let buscandoMensagens = false;

/**
 * O FORA DO AR que esta tela tem em mãos, e qual revisão dele (P6, D-fio-4):
 * os membros deste servidor que não estão conectados agora, só id e apelido.
 *
 * Fora do `snapshot` pelo motivo da conversa, e por mais um: um MOD da API 5
 * recebe o retrato inteiro, e a lista de membros de um servidor não é coisa que
 * um MOD que roda hoje tenha ganhado. O retrato diz só o número
 * (`fora_do_ar_revision`), e esta tela busca a lista quando ele anda — pelo
 * `membros_fora_do_ar`, como a conversa pelo `messages`.
 */
let foraDoAr = [];
let revisaoDoForaDoAr = null;
let buscandoForaDoAr = false;

/** Se um pedido de abrir Linha está em voo, para não mandar outro por cima. */
let abrindoLinha = false;

/**
 * Abre a primeira Linha quando nenhuma está aberta.
 *
 * # O defeito que isto fecha, e ele foi de campo
 *
 * Entrar na sessão abre a primeira Linha sozinho, em `tela-auth.js`. Aquilo
 * lia o snapshot **do aperto de mão**, e a lista de Linhas chega do servidor
 * depois dele: numa corrida perdida, nenhuma Linha abria.
 *
 * E não abrir não é só não desenhar. O servidor **só entrega mensagem a quem
 * entrou no canal** — `session.rs` filtra por `channels.contains` —, então uma
 * sessão sem Linha aberta é uma sessão que não recebe conversa nenhuma, sem
 * nada na tela dizendo isso. O relato: *«o chat do meu amigo só puxou uma
 * mensagem minha quando meu amigo mandou uma mensagem»* — porque clicar numa
 * Linha para digitar é o que entrava no canal e buscava o histórico, e aí as
 * duas apareciam juntas.
 *
 * Ler o snapshot na hora certa conserta o caso comum. Isto fecha o resto: roda
 * a cada desenho, e um desenho acontece a cada 500 ms. Se a lista chegar tarde,
 * a Linha abre no tique seguinte.
 *
 * **Não briga com quem escolheu outra.** Só age quando não há nenhuma aberta, e
 * `Room::open_channel` nunca desabre — depois da primeira, esta função não tem
 * mais o que fazer pelo resto da sessão.
 */
function abrirLinhaSozinho(snapshot) {
  if (abrindoLinha || linhaAberta !== null) return;
  const primeira = snapshot.channels?.[0];
  if (!primeira) return;
  abrindoLinha = true;
  invoke("open_channel", { channel: primeira.id })
    .catch((falha) => console.warn("abrir a primeira Linha:", falha))
    .finally(() => {
      abrindoLinha = false;
    });
}

/**
 * Busca e redesenha a conversa, se ela mudou desde a última vez.
 *
 * A guarda contra chamadas simultâneas importa: o tique de 500 ms e o evento de
 * mensagem chegam por caminhos diferentes e podem se cruzar, e duas buscas em
 * voo escreveriam a lista duas vezes — a segunda possivelmente com dados mais
 * velhos que a primeira.
 */
async function sincronizarMensagens(revisao) {
  if (revisao === revisaoDesenhada || buscandoMensagens) return;
  buscandoMensagens = true;
  // **A resposta é da sessão que pediu** (rodada 1 do lote I-b, M-1). Um pedido
  // que sai na sessão A e volta depois de ela acabar traz a conversa de A, e
  // escrevê-la — com a revisão de A — punha essa conversa na sessão seguinte,
  // que a primeira sincronização dela podia nem corrigir se as revisões
  // coincidissem. Toda saída zera a geração (`encerrarOAmbienteDosMods`).
  const geracao = geracaoDaSessao;
  try {
    const lidas = await invoke("messages");
    if (geracao !== geracaoDaSessao) return;
    mensagens = lidas;
    revisaoDesenhada = revisao;
    conferirOModoDeCompor();
    desenharMensagens();
  } catch (erro) {
    if (erro !== "NotConnected") console.warn("messages:", erro);
  } finally {
    buscandoMensagens = false;
  }
}

/**
 * Busca o FORA DO AR e repinta a lista de pessoas, se ele mudou desde a última
 * vez. As mesmas duas guardas de `sincronizarMensagens`: uma busca em voo por
 * vez, e a resposta só vale na sessão que a pediu.
 *
 * O número não anda a cada `PersonState` (pendência 63): só a lista de
 * membros, um apelido de membro, ou alguém entrando ou saindo do servidor o
 * movem (`Changed.membros`, em `seele-sessao`).
 */
async function sincronizarForaDoAr(revisao) {
  if (revisao === revisaoDoForaDoAr || buscandoForaDoAr) return;
  buscandoForaDoAr = true;
  const geracao = geracaoDaSessao;
  try {
    const lidos = await invoke("membros_fora_do_ar");
    if (geracao !== geracaoDaSessao) return;
    foraDoAr = lidos ?? [];
    revisaoDoForaDoAr = revisao;
    redesenharAsPessoas();
  } catch (erro) {
    if (erro !== "NotConnected") console.warn("membros_fora_do_ar:", erro);
  } finally {
    buscandoForaDoAr = false;
  }
}

/**
 * Quanto tempo cabe entre duas mensagens da mesma pessoa antes de a segunda
 * deixar de ser continuação da primeira.
 *
 * Quinze minutos, e o número é o que separa uma rajada de uma volta. A mesma
 * pessoa retomando o assunto depois do almoço não é a mesma fala continuando: o
 * cabeçalho único diria que aquele bloco todo aconteceu na hora do primeiro.
 */
const JUNTA_ATE_SEGUNDOS = 900;

/**
 * O dia local de uma mensagem, como chave de comparação. `null` sem hora.
 *
 * Ano, mês e dia da máquina de quem lê, e não do relógio de quem escreveu: o
 * divisor responde «que dia era para mim», que é a pergunta de quem está
 * rolando a conversa para trás.
 */
function diaDaMensagem(segundos) {
  if (!segundos) return null;
  const quandoFoi = new Date(segundos * 1000);
  return `${quandoFoi.getFullYear()}-${quandoFoi.getMonth()}-${quandoFoi.getDate()}`;
}

/**
 * O que o divisor de dia escreve.
 *
 * `HOJE` e `ONTEM` por extenso, e a data nos outros: são as duas respostas que
 * dispensam a conta, e são as duas que quem rola para trás faz o tempo todo.
 * A conta é entre meias-noites locais, e não em múltiplos de 24 horas — às
 * nove da manhã, «ontem às vinte e duas» está a onze horas, e onze horas
 * arredondadas para baixo dariam «hoje».
 */
function rotuloDoDia(segundos) {
  const data = new Date(segundos * 1000);
  const meiaNoite = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const dias = Math.round((meiaNoite(new Date()) - meiaNoite(data)) / 86400000);
  // Com o dia ao lado (o canvas `Main`: «── hoje · 31 out ──»): «hoje» diz
  // quando, e a data diz qual, para quem lê a conversa depois da meia-noite.
  const MESES = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
  const curta = `${data.getDate()} ${MESES[data.getMonth()]}`;
  if (dias === 0) return `Hoje · ${curta}`;
  if (dias === 1) return `Ontem · ${curta}`;
  return data
    .toLocaleDateString([], { day: "2-digit", month: "2-digit", year: "numeric" })
    .toUpperCase();
}

/** A faixa que separa dois dias de conversa. */
function divisorDeDia(segundos) {
  // Item da lista, e não `aria-hidden`: a data é informação e quem escuta a
  // tela também está perguntando de que dia é o que vem a seguir. Os traços
  // dos dois lados são da folha, em `::before`/`::after`, e por isso não
  // chegam a leitor nenhum.
  return elemento("li", "mensagens-dia", rotuloDoDia(segundos));
}

/**
 * Uma mensagem da conversa.
 *
 * Na sequência de falas da mesma pessoa, o nome aparece uma vez.
 * No desktop o avatar abre o perfil até quando a primeira fala já rolou.
 */
function itemDeMensagem(mensagem, indice, segue) {
  const item = elemento("li", mensagem.own ? "mensagem propria" : "mensagem");
  if (segue) item.classList.add("mensagem-segue");
  // O índice viaja no nó, e é por isso que `desenharBusca` não conta filhos.
  //
  // `setAttribute` e não `dataset`: escrita com ponto, esta propriedade fica
  // com a mesma sequência de caracteres que `tests/frontend.rs` proíbe em
  // qualquer script — o nome em português de um campo que um `Match`
  // serializa, que ali chegaria como `undefined` e pintaria realce vazio sem
  // erro nenhum. O guarda é literal e está certo em ser; quem desvia é esta
  // linha.
  item.setAttribute("data-mensagem", String(indice));
  // O `id` que o servidor deu, para a citação de uma resposta achar a
  // original e rolar até ela. Uma pendente ainda não tem.
  if (mensagem.id) item.setAttribute("data-mensagem-id", String(mensagem.id));
  // **A mensagem que chama quem está logado** (`mentions_me`, decidido no
  // core pela regra de `seele-sessao/src/mencao.rs`): destacada, e dita — a
  // marca «chamou você» vai na cabeça, porque o destaque é cor.
  if (mensagem.mentions_me) item.classList.add("mensagem-chamou");
  // A original para a qual uma citação acabou de rolar: acesa por um instante.
  if (mensagem.id && mensagem.id === mensagemApontada) item.classList.add("mensagem-apontada");

  if (segue) {
    // A hora continua visível mesmo nas falas que não repetem o nome.
    item.append(
      elemento("span", "mensagem-hora mensagem-hora-calha", relogio(mensagem.at_seconds)),
    );
  }
  const ramal = $("tela-sessao")?.dataset?.moldura === "ramal";
  const nome = apelidoApresentado(mensagem.author, mensagem.author_nickname);
  const pessoa = ramal && mensagem.author != null ? { id: mensagem.author, nome } : null;
  const matiz = String(Number(mensagem.author) % 5);
  if (!segue || ramal) {
    const letras = iniciaisDoApelido(nome);
    const avatar = pessoa ? botaoDaFicha(pessoa, letras, "mensagem-avatar")
      : elemento("span", "mensagem-avatar", letras);
    if (!pessoa) avatar.setAttribute("aria-hidden", "true");
    if (ramal) avatar.dataset.matiz = matiz;
    vestirAvatar(avatar, mensagem.author);
    item.append(avatar);
  }

  const conteudo = elemento("span", "mensagem-conteudo");
  const cabeca = elemento("span", "mensagem-cabeca");
  if (!segue) {
    const autor = pessoa ? botaoDaFicha(pessoa, nome, "mensagem-autor")
      : elemento("span", "mensagem-autor", nome);
    autor.setAttribute("data-matiz", matiz);
    cabeca.append(autor);
    cabeca.append(elemento("span", "mensagem-hora", relogio(mensagem.at_seconds)));
  }
  if (mensagem.mentions_me) cabeca.append(elemento("span", "mensagem-chamou-marca", FRASES_DA_CONVERSA.chamouVoce));
  if (mensagem.edited) cabeca.append(elemento("span", "editada", "editada"));
  // Tirar a mensagem do canal, quando esta sessão pode tirar esta mensagem.
  // Desenhado e nunca revelado pelo ponteiro: um controle que só existe no
  // hover é um controle escondido, e o v3 gastou uma tela inteira desfazendo
  // essa lição. `camada-moderar.js` decide se há o que oferecer, e pergunta
  // primeiro se a mensagem é da própria pessoa — essa não pede permissão.
  //
  // Numa continuação sem edição e sem botão o cabeçalho não tem o que dizer, e
  // aí ele não é escrito: uma linha vazia por mensagem devolveria o espaço que
  // agrupar acabou de poupar.
  //
  // **Responder e editar moram ao lado dele** (a mesa de texto da 1.0), num
  // grupo só: responder em toda mensagem gravada, editar só na própria — e só
  // num servidor que conhece a edição. Os três são revelados juntos, pelo
  // ponteiro e pelo teclado.
  const acoes = elemento("span", "mensagem-acoes");
  const responder = botaoDeResponder(mensagem);
  if (responder) acoes.append(responder);
  const editar = botaoDeEditar(mensagem);
  if (editar) acoes.append(editar);
  const remover = botaoDeRemoverMensagem(mensagem, podeRemoverMensagem);
  if (remover) acoes.append(remover);
  if (acoes.childElementCount > 0) {
    // No Ramal a largura do histórico (não a da janela) escolhe entre os
    // textos e os ícones. Preservar cada botão, sua permissão e o nome.
    if ($("tela-sessao").dataset.moldura === "ramal") {
      for (const botao of acoes.children) {
        const nome = botao === responder ? "responder" : botao === editar ? "lapis" : "lixeira";
        botao.title = botao.getAttribute("aria-label");
        botao.replaceChildren(glifo(nome), elemento("span", "ramal-acao-nome", botao.textContent));
      }
    }
    cabeca.append(acoes);
  }

  // **A citação de uma resposta**, acima de tudo o que a mensagem diz: quem
  // escreveu a original e o começo do que ela dizia. O fio traz só o número
  // (`replies_to`), e a original é procurada na página carregada — ver
  // `citacaoDaResposta`.
  const citacao = citacaoDaResposta(mensagem);
  if (citacao) conteudo.append(citacao);
  if (cabeca.childElementCount > 0) conteudo.append(cabeca);

  // O corpo **cru**, e isto não é detalhe de pintura. `.mensagens .corpo` é
  // `white-space: pre-wrap`: esta janela mostra quebra de linha e espaço
  // duplo como eles chegaram, e é essa string que a busca do outro lado da
  // ponte recebeu. Colapsar aqui deslocaria o realce em toda mensagem de mais
  // de uma linha; colapsar dos dois lados alinharia o realce achatando a
  // conversa, que é o preço errado a pagar por um índice.
  // **`conversa.mensagem` substituída** (rascunho §3, tarefa 5): o MOD desenha o
  // corpo, num miolo fechado; a cabeça acima, os acréscimos, o anexo e o selo
  // abaixo continuam do produto. Só numa mensagem que o servidor gravou: uma
  // pendente tem `id` zero, e todas as pendentes dividiriam o mesmo alvo.
  //
  // **A busca vence**: marcada, a mensagem volta ao corpo nativo — o realce é o
  // que a pessoa procura, e o produto não marca dentro do desenho de um MOD.
  // Na casca que não tem a região, a mensagem é a nativa (Step 8).
  const alvoDaMensagem = mensagem.id && !regiaoAusente("conversa.mensagem") ? String(mensagem.id) : "";
  const marcada = (casamentosPorMensagem.get(indice)?.length ?? 0) > 0;
  const substituta = alvoDaMensagem && !marcada
    ? contribuicoesDosMods.escolherSubstituicao(
      "conversa.mensagem",
      alvoDaMensagem,
      typeof modPreferidoPara === "function" ? modPreferidoPara("conversa.mensagem") : "",
    ).escolhida
    : null;
  const desenhoDoMod = substituta ? montarContribuicao(substituta, alvoDaMensagem) : null;
  // Os nós do MOD entram pelo marcador (`noDeMod`): são os mesmos de um desenho
  // para o outro, e a conversa reconciliada (`desenharMensagens`) os põe onde o
  // marcador está, sem tirá-los do documento (lote R63).
  // A mensagem de um servidor cego que ainda não abriu (`cego.js`).
  const trancada = typeof corpoDaMensagemCega === "function" ? corpoDaMensagemCega(mensagem) : null;
  if (trancada) {
    conteudo.append(trancada);
  } else if (desenhoDoMod) {
    const miolo = elemento("span", "mensagem-miolo");
    miolo.append(noDeMod(desenhoDoMod));
    conteudo.append(miolo);
  } else {
    const corpo = elemento("span", "corpo");
    const aceso = ocorrenciaAtual?.indice === indice ? ocorrenciaAtual.ordinal : null;
    corpo.append(...corpoComRealce(mensagem.body, casamentosPorMensagem.get(indice), aceso));
    conteudo.append(corpo);
  }
  if (alvoDaMensagem) conteudo.append(...nosDeMod(conteudoDasContribuicoes("conversa.mensagem", alvoDaMensagem)));
  // O arquivo, embaixo do texto. ADR 0027: o texto sobrevive ao arquivo, e é
  // por isso que este bloco continua aparecendo depois de os bytes irem
  // embora — com o nome, o tamanho, e a frase que diz o que houve.
  if (mensagem.attachment) conteudo.append(blocoDeAnexo(mensagem.attachment));
  // E o estado do envio, quando ele não é «gravada». Uma mensagem confirmada
  // não ganha selo nenhum: um selo em toda linha seria ruído por cima da
  // conversa inteira para dizer o que é verdade sobre quase tudo.
  const selo = seloDoEnvio(mensagem);
  if (selo) conteudo.append(selo);

  item.append(conteudo);
  return item;
}

/**
 * O `id` da mensagem para a qual uma citação acabou de rolar, ou `null`.
 * `itemDeMensagem` a acende, e `irParaACitada` a apaga depois de um instante.
 */
let mensagemApontada = null;

/**
 * Se uma mensagem já foi gravada pelo servidor: tem `id`, e o envio dela não
 * está pendente. Só uma gravada pode ser respondida ou editada — uma pendente
 * não tem número que o servidor conheça.
 */
function mensagemGravada(mensagem) {
  return Boolean(mensagem?.id) && (!mensagem.estado || mensagem.estado === "Confirmada");
}

/** O botão de responder a uma mensagem, ou `null` numa que ainda não foi gravada. */
function botaoDeResponder(mensagem) {
  if (!mensagemGravada(mensagem)) return null;
  const botao = elemento("button", "mensagem-acao", FRASES_DA_CONVERSA.responder);
  botao.type = "button";
  botao.dataset.responder = String(mensagem.id);
  botao.setAttribute(
    "aria-label",
    FRASES_DA_CONVERSA.responderA(
      apelidoApresentado(mensagem.author, mensagem.author_nickname),
      relogio(mensagem.at_seconds),
    ),
  );
  return botao;
}

/**
 * Se esta sessão pode editar esta mensagem: é dela, está gravada, e o
 * servidor conhece a edição (protocolo 13). Num servidor da 0.19 o controle
 * não aparece — um botão que responde «o servidor é antigo» é pior que a
 * ausência dele. Quem confere de verdade é o servidor.
 */
function podeEditarMensagem(mensagem) {
  return Boolean(mensagem?.own) && mensagemGravada(mensagem) && mesaDeTextoNoServidor;
}

/** O botão de editar a própria mensagem, ou `null`. */
function botaoDeEditar(mensagem) {
  if (!podeEditarMensagem(mensagem)) return null;
  const botao = elemento("button", "mensagem-acao", FRASES_DA_CONVERSA.editar);
  botao.type = "button";
  botao.dataset.editar = String(mensagem.id);
  botao.setAttribute("aria-label", FRASES_DA_CONVERSA.editarA(relogio(mensagem.at_seconds)));
  return botao;
}

/**
 * A citação que uma resposta mostra acima do corpo, ou `null` para quem não
 * responde a nada.
 *
 * **Com a original carregada**, é um botão: o autor e o começo do corpo, numa
 * fileira só (o corte é da folha), e o clique rola até ela. **Sem ela** — é
 * mais antiga que a página, ou foi apagada —, é texto: «mensagem anterior». O
 * fio só traz o número, e esta tela não inventa o que a outra dizia.
 */
function citacaoDaResposta(mensagem) {
  if (!mensagem.replies_to) return null;
  const original = mensagens.find((outra) => outra.id === mensagem.replies_to);
  if (!original) {
    return elemento("span", "mensagem-citacao-ausente", FRASES_DA_CONVERSA.citacaoAusente);
  }
  const autor = apelidoApresentado(original.author, original.author_nickname);
  const botao = elemento("button", "mensagem-citacao");
  botao.type = "button";
  botao.dataset.citada = String(original.id);
  // O nome do botão vem do autor e do trecho visíveis. A ação explica o salto
  // sem substituir o texto usado por quem dá comandos de voz.
  botao.setAttribute("aria-description", FRASES_DA_CONVERSA.irParaACitada(autor));
  botao.append(
    elemento("span", "mensagem-citacao-autor", autor),
    elemento("span", "mensagem-citacao-corpo", resumoDoCorpo(original)),
  );
  return botao;
}

/**
 * O começo do corpo de uma mensagem, numa fileira: as quebras viram espaço, e
 * o corte em 140 caracteres é só para o nó não carregar um corpo de 4 KiB — o
 * que se vê quem corta é a folha, pela largura. Uma mensagem só com arquivo
 * diz o nome dele.
 */
function resumoDoCorpo(mensagem) {
  const texto = String(mensagem.body ?? "").replace(/\s+/g, " ").trim();
  if (texto) return [...texto].slice(0, 140).join("");
  return mensagem.attachment?.file_name ?? FRASES_DA_CONVERSA.citacaoSemTexto;
}

/**
 * Rola até a mensagem citada e a acende por um instante.
 *
 * Pelo `id`, na hora do clique: a conversa é reconciliada, e o nó é o mesmo de
 * um quadro ao seguinte, mas a original pode ter saído da página entre o
 * desenho e o clique — e aí a citação passa a dizer «mensagem anterior» no
 * próximo desenho, que é pedido aqui.
 */
function irParaACitada(id) {
  const alvo = $("lista-mensagens").querySelector(`li[data-mensagem-id="${id}"]`);
  if (!alvo) {
    desenharMensagens();
    return;
  }
  mensagemApontada = id;
  desenharMensagens();
  alvo.scrollIntoView({ block: "center", behavior: "auto" });
  setTimeout(() => {
    if (mensagemApontada !== id) return;
    mensagemApontada = null;
    desenharMensagens();
  }, 1600);
}

/** A frase de cada recusa, por motivo. */
const RECUSAS_DE_MENSAGEM = {
  PermissionDenied: "você não pode escrever neste canal",
  NoSuchChannel: "este canal foi apagado",
  StorageFailed: "o servidor não conseguiu salvar a mensagem",
  // A moderação apagou a mensagem enquanto quem a escreveu estava fora, e a
  // repetição não a traz de volta. Tentar de novo nunca passa: ver `seloDoEnvio`.
  Apagada: "apagada pela moderação",
  // Servidor cego sem a chave do grupo (ADR 0076): nada saiu em claro.
  ServidorCego: FRASES_DO_CEGO.recusaDoEnvio,
};

/**
 * Como a recusa se apresenta, com o número quando ela tem um.
 *
 * `TooLong` chega como objeto porque carrega o teto — e o teto é a metade que
 * importa: «longo demais» sem número manda alguém cortar no escuro, e foi
 * justamente um descompasso de unidade que trouxe este defeito (a janela contava
 * caracteres, o contrato conta bytes).
 */
function fraseDaRecusa(motivo) {
  if (typeof motivo === "string") return RECUSAS_DE_MENSAGEM[motivo] ?? "não enviada";
  if (motivo && typeof motivo === "object" && motivo.TooLong) {
    return "longa demais";
  }
  return "não enviada";
}

/**
 * O selo de uma mensagem que esta máquina escreveu e o servidor não confirmou.
 *
 * `null` para tudo que está gravado, que é a conversa inteira menos o punhado de
 * linhas entre um clique e uma resposta.
 *
 * # Por que ele existe
 *
 * Porque «mandei» e «está gravada» eram a mesma coisa na tela. O campo esvaziava
 * antes de qualquer resposta e a única notícia de que a mensagem existia era ela
 * aparecer — então uma queda, uma recusa de permissão ou um limite de taxa
 * faziam o texto desaparecer sem rastro. R05 da revisão da v15.
 */
function seloDoEnvio(mensagem) {
  const estado = mensagem.estado;
  if (!estado || estado === "Confirmada") return null;

  const selo = elemento("span", "envio");
  const chave = mensagem.client_message_id;

  if (estado === "Enviando") {
    selo.dataset.envio = "enviando";
    selo.append(elemento("span", "envio-frase", "Enviando…"));
    return selo;
  }

  // As duas que pedem decisão de quem escreveu: recusada e sem resposta. As
  // duas ganham os mesmos dois botões, e a frase é o que as separa — porque o
  // que se faz com elas é o mesmo, e o que se sabe sobre elas não é.
  // **A apagada não volta**: a moderação tirou a mensagem do canal, e repetir
  // recebe a mesma recusa. Ela fica com DESISTIR só, que devolve o texto ao
  // campo e fecha a pendente.
  let semVolta = false;
  if (estado === "SemResposta") {
    selo.dataset.envio = "sem-resposta";
    selo.append(
      elemento(
        "span",
        "envio-frase",
        "A conexão caiu antes da confirmação. A mensagem pode ter sido enviada.",
      ),
    );
  } else {
    selo.dataset.envio = "falhou";
    const motivo = typeof estado === "object" ? estado.Recusada : null;
    selo.append(elemento("span", "envio-frase", `Não foi salva: ${fraseDaRecusa(motivo)}`));
    semVolta = motivo === "Apagada";
  }

  if (chave) {
    const tentar = elemento("button", "envio-acao", "Tentar de novo");
    tentar.type = "button";
    tentar.dataset.pendente = chave;
    tentar.dataset.acao = "reenviar";
    const desistir = elemento("button", "envio-acao", "Descartar");
    desistir.type = "button";
    desistir.dataset.pendente = chave;
    desistir.dataset.acao = "descartar";
    // «Desistir» devolve o texto ao compositor — ver `agirNaPendente`. O nome
    // diz o que a pessoa está decidindo, e não o que o programa faz com a lista.
    desistir.title = "Volta o texto para a caixa de mensagem";
    if (semVolta) selo.append(desistir);
    else selo.append(tentar, desistir);
  }
  return selo;
}

/**
 * Escreve a conversa inteira: um cabeçalho por rajada, um divisor por dia.
 *
 * A lista não é mais uma mensagem por linha da lista — ela tem dois tipos de
 * filho —, e é por isso que cada mensagem leva o próprio índice num
 * `data-mensagem`. `desenharBusca` alcançava a mensagem pelo lugar dela entre
 * os filhos, e o primeiro divisor desalinharia essa conta em um, calado, para
 * todas as mensagens do dia seguinte.
 *
 * **Reconciliada pelo id da mensagem, e não repovoada** (pendência 63; lote
 * R63 da F5). A lista era refeita inteira quando chegava mensagem, e também
 * quando alguém chegava ao servidor ou um retrato mudava
 * (`sincronizarRetratos`), sem nada mudar na conversa: o foco no link ou no
 * REMOVER caía no `<body>`, a seleção se desfazia, e o leitor de tela perdia o
 * nó (433 de 434 ids AX trocados, medido em 16/10). Agora é o caminho da lista
 * de pessoas (`reconciliarALista`): cada mensagem tem a chave do envio
 * quando a traz — as próprias, a mesma na pendente e na gravada (lote ECO) —,
 * e senão a do id que o servidor deu; e cada divisor a do dia; a
 * mensagem que chega entra, a que sai sai, e as outras ficam com o mesmo nó,
 * só com o que mudou nelas. O REMOVER e o link continuam agindo com o dado de
 * agora: os ouvintes são delegados na lista e leem o `data-*` que o
 * `vestirComo` reescreve, e `mensagens`.
 */
function desenharMensagens() {
  const lista = $("lista-mensagens");

  // Sem layout não há o que redesenhar, e insistir corrompe a leitura de quem
  // volta. A chamada e o Terminal server abrem por cima da sessão, e um evento
  // que chegue com uma delas aberta cai aqui com a lista em `display: none` —
  // onde `scrollHeight`, `scrollTop` e `clientHeight` valem todos 0. A conta
  // abaixo vira `0 - 0 - 0 < 32`, isto é, "estava no fim", para justamente
  // quem tinha subido para ler. (E o `repovoar` de antes da reconciliação
  // trocava todos os filhos, o que zerava a rolagem de qualquer forma.)
  //
  // A lista é redesenhada ao voltar — `fecharChamada` e `fecharServer` pedem
  // isso —, então sair daqui não deixa nada velho na tela.
  //
  // **Mas a primeira vez não tem quem peça, e por isso a bandeira.** `conectar`
  // chama `desenhar(snapshot)` antes de `entrarNaAutenticacao`, de propósito —
  // para a sessão chegar pronta em vez de esperar o primeiro tique do laço —, e
  // nesse instante `#tela-sessao` ainda está escondida. `sincronizarMensagens`
  // já marcou a revisão como desenhada quando a execução chega aqui, e a
  // revisão só anda **quando alguém fala**: sem a bandeira, a conversa que já
  // existia ficava invisível até outra pessoa escrever.
  if (lista.clientHeight === 0) {
    mensagensPorDesenhar = true;
    return;
  }
  mensagensPorDesenhar = false;

  // Só rola sozinho se já estava no fim: puxar alguém de volta para baixo no
  // meio de uma leitura é pior do que não acompanhar.
  // Ao clicar na foto, no nome ou em um anexo, uma revisão que chega
  // entre apertar e soltar o botão não pode deslocar o alvo do ponteiro.
  const noFim = lista.scrollHeight - lista.scrollTop - lista.clientHeight < 32
    && !lista.querySelector("button:active");

  const itens = [];
  // O mesmo dia pode abrir dois divisores — a hora é do servidor, e a ordem é
  // a do id —, e cada um tem a chave contada, para os dois não disputarem um nó.
  const dias = new Map();
  let anterior = null;
  mensagens.forEach((mensagem, indice) => {
    const dia = diaDaMensagem(mensagem.at_seconds);
    const trocouDeDia = dia !== null && dia !== diaDaMensagem(anterior?.at_seconds);
    if (trocouDeDia) {
      const divisor = divisorDeDia(mensagem.at_seconds);
      const vez = dias.get(dia) ?? 0;
      dias.set(dia, vez + 1);
      chaveNaLista.set(divisor, `dia:${dia}#${vez}`);
      itens.push(divisor);
    }
    // Sem hora dos dois lados não há como saber se a rajada é a mesma, e o
    // desconhecido abre cabeçalho: repetir o nome custa uma linha, e engolir
    // o nome de quem falou custa a autoria.
    // **Pela chave do autor, e não pelo apelido** (rascunho §3, tarefa 5): com
    // dois apelidos iguais, a mensagem da segunda pessoa saía sem cabeça,
    // debaixo da primeira — e com o corpo desenhado por um MOD, a cabeça é a
    // única autoria à vista.
    const segue =
      anterior !== null &&
      !trocouDeDia &&
      anterior.author === mensagem.author &&
      Boolean(anterior.at_seconds) &&
      Boolean(mensagem.at_seconds) &&
      mensagem.at_seconds - anterior.at_seconds <= JUNTA_ATE_SEGUNDOS;
    const item = itemDeMensagem(mensagem, indice, segue);
    // A chave do envio, quando há uma, e o id do servidor quando não há (lote
    // ECO). A ponte só manda a `client_message_id` nas próprias: na pendente,
    // que tem id zero, na confirmada que a substitui — a mesma, na mesma
    // revisão em que a pendente sai — e na relida do histórico, com a que o
    // servidor gravou. É a única coisa que a pendente e a gravada dividem, e
    // por isso vem antes do id: com o id na frente, a gravada caía noutra
    // chave, e quem a escreveu perdia o link, o REMOVER, a seleção e o nó do
    // leitor de tela. O resto é no nó: a reconciliação dos filhos tira o selo
    // do envio, e o `vestirComo` reescreve o id e os `data-*`.
    const chave = mensagem.client_message_id
      ? `envio:${mensagem.client_message_id}`
      : mensagem.id ? `mensagem:${mensagem.id}` : null;
    if (chave !== null) chaveNaLista.set(item, chave);
    itens.push(item);
    anterior = mensagem;
  });

  // **O canal vazio diz que está vazio** (o protótipo aprovado da 2.0): uma
  // frase, e não a lista em branco. Só depois da primeira leitura do canal
  // (`revisaoDesenhada`), para não dizer «vazio» de um canal que ainda está
  // chegando.
  if (itens.length === 0 && revisaoDesenhada !== null && linhaAberta !== null) {
    const vazio = elemento("li", "mensagens-vazio", FRASES_DA_CONVERSA.canalVazio);
    chaveNaLista.set(vazio, "vazio");
    itens.push(vazio);
  }

  reconciliarALista(lista, itens, ":scope > li");
  if (noFim) lista.scrollTop = lista.scrollHeight;
  // A imagem aberta em tela cheia saiu da conversa (outro canal, a sessão
  // acabou, a prévia saiu do bolso): a camada fecha junto.
  if (typeof conferirOVisualizador === "function") conferirOVisualizador();
}

/**
 * O teclado, a saída da tela cheia e o rascunho com mais linhas encolhem
 * a conversa mesmo sem chegar uma mensagem. As duas interfaces do Ramal
 * acompanham o fim só para quem já estava nele.
 */
function acompanharLeituraDaConversa() {
  const historico = $("lista-mensagens");
  if (!historico) return;
  let acompanhar = true;
  let largura = 0;
  let altura = 0;
  let topo = 0;
  let inicioOculto = null;
  let realceDeixado = null;
  const campoBusca = $("campo-busca");
  const realceAtual = () => campoBusca?.value ? historico.querySelector(".realce-atual") : null;
  const aparece = alvo => {
    const lista = historico.getBoundingClientRect();
    const marca = alvo.getBoundingClientRect();
    return marca.top >= lista.top - 1 && marca.bottom <= lista.bottom + 1;
  };
  const lembrarLeitura = () => {
    // No WebKit, a rolagem da medida anterior pode chegar já na nova.
    // Não a confunda com alguém subindo para ler, nem meça a vista oculta.
    if (!altura || historico.clientHeight !== altura || historico.clientWidth !== largura) return;
    topo = historico.scrollTop;
    acompanhar = historico.scrollHeight - altura - topo <= 1;
    // Se a pessoa rolou para ler outro trecho, não a puxe de volta.
    const alvo = realceAtual();
    realceDeixado = alvo && !aparece(alvo) ? alvo : null;
  };
  historico.addEventListener("scroll", lembrarLeitura, { passive: true });
  new ResizeObserver(() => {
    altura = historico.clientHeight;
    largura = historico.clientWidth;
    if (!altura) {
      inicioOculto = historico.querySelector("[data-mensagem-id]");
      return;
    }
    // A busca pode encontrar a palavra no mesmo quadro em que a barra
    // encolhe a conversa. A ocorrência escolhida tem prioridade sobre o fim.
    const alvo = realceAtual();
    if (alvo && alvo !== realceDeixado) {
      if (!aparece(alvo)) alvo.scrollIntoView({ block: "center" });
    } else if (acompanhar) {
      historico.scrollTop = historico.scrollHeight;
    } else if (inicioOculto && historico.scrollTop === 0 &&
               inicioOculto === historico.querySelector("[data-mensagem-id]")) {
      // O WebKit pode zerar a rolagem ao esconder a conversa. Só recupere
      // a posição se a lista ainda começa pela mesma mensagem.
      historico.scrollTop = topo;
    }
    inicioOculto = null;
    lembrarLeitura();
  }).observe(historico);
}

/**
 * Parte o corpo em pedaços aceso e apagado.
 *
 * Recebe os intervalos prontos do Rust: com dobramento de acento e de caixa o
 * frontend não teria como saber onde o casamento começou. Os deslocamentos são
 * em caracteres, não em unidades de código — daí o `[...corpo]`, que é o que
 * mantém o realce no lugar num corpo com emoji.
 *
 * `aceso` é qual destes intervalos é o do cursor, ou `null` se o cursor está
 * noutra mensagem. Sem ele todas as ocorrências saíam idênticas e a pessoa não
 * enxergava onde estava dentro de uma mensagem que casa três vezes. A ordem
 * desta lista é a mesma em que o core contou, e é o que faz o índice bater.
 *
 * **Casamentos sobrepostos reemitem caractere.** Para "aa" em "aaa",
 * `occurrences` devolve `(0,2)` e `(1,3)`. Nesta função, ao contrário de
 * `ui.rs` no terminal, não há guarda para `start < cursor`: o segundo
 * casamento fatia `caracteres.slice(1, 3)` sem descontar que o índice 1 já
 * saiu no primeiro `<mark>`, e o caractere sobreposto é desenhado duas vezes —
 * "aaa" digitado pela pessoa vira "aaaa" na tela. `docs/pendencias.md` #14
 * registra isto; não é corrigido aqui.
 */
function corpoComRealce(corpo, intervalos, aceso = null) {
  if (!intervalos || intervalos.length === 0) return comLinks(corpo);
  const caracteres = [...corpo];
  const pedacos = [];
  let cursor = 0;
  for (const [ordinal, { start, end }] of intervalos.entries()) {
    if (start > cursor) {
      pedacos.push(...comLinks(caracteres.slice(cursor, start).join("")));
    }
    const classe = ordinal === aceso ? "realce realce-atual" : "realce";
    pedacos.push(elemento("mark", classe, caracteres.slice(start, end).join("")));
    cursor = end;
  }
  if (cursor < caracteres.length) {
    pedacos.push(...comLinks(caracteres.slice(cursor).join("")));
  }
  return pedacos;
}

/**
 * Onde um endereço começa e termina dentro do texto de uma mensagem.
 *
 * Deliberadamente curto: `http://` ou `https://` seguido do que não é espaço.
 * O que fecha frase — ponto, vírgula, parêntese — é devolvido ao texto, porque
 * «veja em https://exemplo.br.» tem um ponto que é da frase e não do endereço,
 * e engoli-lo manda a pessoa para um lugar que não existe.
 */
const ENDERECO_NO_TEXTO = /https?:\/\/[^\s]+/gi;
const PONTUACAO_QUE_FECHA_FRASE = /[.,;:!?)\]}'"»]+$/;

/**
 * Quebra um trecho de texto em pedaços, com os endereços virando links.
 *
 * **O link não leva `href`, e isso é a decisão, não um esquecimento.**
 *
 * Com `href`, um clique do meio ou um cmd-clique navegam **esta** janela para o
 * site. A casca do SEELE não tem barra de endereço nem botão de voltar: o
 * produto seria substituído por uma página que outra pessoa escolheu, sem
 * caminho de volta. O endereço vai num `data-url` e o clique passa pelo
 * `abrir_no_navegador`, que confere o esquema no Rust antes de qualquer coisa
 * sair daqui.
 *
 * O endereço inteiro fica no `title`: quem vai clicar num link escrito por
 * outra pessoa tem o direito de ler para onde ele vai antes.
 *
 * **O que isto não faz:** um endereço partido ao meio pelo realce da busca não
 * vira link. Os pedaços de realce continuam texto, e remendá-los por cima do
 * `<mark>` custaria mais do que vale — o endereço volta a ser clicável assim
 * que a busca fecha.
 */
function comLinks(texto) {
  if (!texto) return [];
  const pedacos = [];
  let cursor = 0;
  ENDERECO_NO_TEXTO.lastIndex = 0;
  for (const achado of texto.matchAll(ENDERECO_NO_TEXTO)) {
    let url = achado[0].replace(PONTUACAO_QUE_FECHA_FRASE, "");
    if (url.length <= "https://".length) continue;
    const comeco = achado.index;
    if (comeco > cursor) {
      pedacos.push(document.createTextNode(texto.slice(cursor, comeco)));
    }
    const link = elemento("span", "link-externo", url);
    link.dataset.url = url;
    link.setAttribute("role", "link");
    link.setAttribute("tabindex", "0");
    link.setAttribute("title", `${url} — abre no navegador`);
    pedacos.push(link);

    // E, quando o endereço é de imagem, a imagem embaixo dele — **se o domínio
    // dele estiver liberado**. O link fica nos dois casos: quem quiser a origem
    // continua podendo abri-la.
    //
    // **A busca não parte mais daqui sozinha.** Desenhar era buscar, e buscar é
    // aparecer: quem escreve a mensagem escolhia o endereço, então ler uma
    // conversa entregava o endereço de origem de quem lê a qualquer servidor
    // colado ali — inclusive a um posto na conversa só para colher isso. ADR
    // 0053. O que parte daqui agora é a pergunta ao que já se sabe; quem manda
    // buscar é o clique em «mostrar imagem».
    if (pareceImagem(url)) {
      const pronta = previasDeLink.get(url);
      if (pronta === undefined) considerarAPrevia(url);
      if (typeof pronta === "string") {
        const img = elemento("img", "previa-de-link");
        img.src = pronta;
        img.alt = "";
        img.setAttribute("title", url);
        pedacos.push(img);
      } else if (pronta && typeof pronta === "object" && pronta.dominio) {
        pedacos.push(convitePrevia(url, pronta.dominio, pronta.recolhida === true));
      } else if (pronta && typeof pronta === "object" && pronta.recusada) {
        // A imagem que não coube numa prévia é dita no lugar dela: só o link,
        // sem uma palavra, lia-se como «a prévia não funciona».
        const recusa = elemento("span", "previa-convite");
        recusa.append(elemento("span", "previa-convite-frase", pronta.recusada));
        pedacos.push(recusa);
      }
    }
    cursor = comeco + url.length;
  }
  if (cursor < texto.length) {
    pedacos.push(document.createTextNode(texto.slice(cursor)));
  }
  return pedacos;
}

/**
 * **Quanto as prévias guardadas desta janela podem ocupar**, por bolso (o dos
 * anexos e o dos links): quantas imagens, e quanto texto de `data:` somado.
 *
 * 48 imagens e 24 MiB de texto: uma prévia reduzida ao lugar dela pesa umas
 * centenas de KiB, e um GIF no teto de bytes da prévia, 5,6 MiB — cabem quatro
 * desses, ou dezenas das outras.
 *
 * **Por que existe** (11/11/2026, a varredura do incidente da capa em 4K): os
 * dois mapas só cresciam até o fim da sessão. Cada prévia aberta numa sessão
 * longa ficava na memória da janela para sempre, como um `data:` de megabytes.
 */
const TETO_DAS_PREVIAS = Object.freeze({ imagens: 48, texto: 24 * 1024 * 1024 });

/**
 * **Um bolso de prévias: um mapa com teto, que despeja a menos usada.**
 *
 * Tem a cara de um `Map` (`get`, `has`, `set`, `delete`, `clear`) porque é o
 * que os dois caminhos de prévia já usavam. O que ele acrescenta:
 *
 * - **Conta só o que pesa.** Uma recusa, ou «não deu», é uma entrada de
 *   poucos bytes; o que ocupa a janela é a imagem (`imagemDe` a acha no valor).
 * - **`get` é uso.** A conversa pergunta por toda prévia que desenha a cada
 *   redesenho, e é isso que deixa por último na fila as que estão à vista.
 * - **Despeja a que foi usada há mais tempo**, nunca a que acabou de entrar,
 *   até caber de novo. `aoDespejar` decide o que fica no lugar — e **diz**: uma
 *   imagem que some da conversa sem uma palavra é a pergunta que volta depois.
 */
class BolsoDePrevias {
  /**
   * @param {(valor: unknown) => (string | null | undefined)} imagemDe O `data:` de um valor, quando ele tem.
   * @param {(chave: unknown, valor: unknown, bolso: BolsoDePrevias) => void} aoDespejar Chamado depois de a entrada sair.
   * @param {{ imagens: number, texto: number }} [teto]
   */
  constructor(imagemDe, aoDespejar, teto = TETO_DAS_PREVIAS) {
    this.imagemDe = imagemDe;
    this.aoDespejar = aoDespejar;
    this.teto = teto;
    this.mapa = new Map();
    /** Quantas entradas têm imagem, e quanto texto de `data:` elas somam. */
    this.imagens = 0;
    this.texto = 0;
  }

  pesoDe(valor) {
    const imagem = this.imagemDe(valor);
    return typeof imagem === "string" ? imagem.length : 0;
  }

  /** Quantas entradas há, com imagem ou sem: o `size` de um `Map`. */
  get size() {
    return this.mapa.size;
  }

  has(chave) {
    return this.mapa.has(chave);
  }

  get(chave) {
    const valor = this.mapa.get(chave);
    // Usada agora: vai para o fim da fila do despejo.
    if (valor !== undefined && this.pesoDe(valor) > 0) {
      this.mapa.delete(chave);
      this.mapa.set(chave, valor);
    }
    return valor;
  }

  set(chave, valor) {
    this.delete(chave);
    this.mapa.set(chave, valor);
    const peso = this.pesoDe(valor);
    if (peso > 0) {
      this.imagens += 1;
      this.texto += peso;
      this.despejarAteCaber(chave);
    }
    return this;
  }

  delete(chave) {
    if (!this.mapa.has(chave)) return false;
    const peso = this.pesoDe(this.mapa.get(chave));
    if (peso > 0) {
      this.imagens -= 1;
      this.texto -= peso;
    }
    return this.mapa.delete(chave);
  }

  clear() {
    this.mapa.clear();
    this.imagens = 0;
    this.texto = 0;
  }

  /** Tira as imagens usadas há mais tempo até o bolso caber, poupando `poupada`. */
  despejarAteCaber(poupada) {
    if (this.imagens <= this.teto.imagens && this.texto <= this.teto.texto) return;
    // Uma cópia das chaves: `aoDespejar` pode pôr uma marca no lugar da que saiu.
    for (const [chave, valor] of [...this.mapa]) {
      if (this.imagens <= this.teto.imagens && this.texto <= this.teto.texto) return;
      if (chave === poupada || this.pesoDe(valor) === 0) continue;
      this.delete(chave);
      this.aoDespejar(chave, valor, this);
    }
  }
}

/**
 * O que já se sabe de cada link de imagem: a imagem, ou que não deu.
 *
 * Uma busca por endereço e por sessão. Sem isto, a conversa redesenha e busca
 * de novo — e cada busca é a janela aparecendo para quem controla o endereço.
 *
 * **Com teto** (`BolsoDePrevias`). A imagem despejada **não é buscada de novo
 * sozinha**: no lugar dela fica o convite com o domínio (`recolhida`), e quem
 * manda buscar é o clique. Apagar a entrada faria o próximo desenho buscá-la,
 * que despejaria outra, que seria buscada no desenho seguinte — uma batida
 * sem fim na porta de quem controla os endereços.
 */
const previasDeLink = new BolsoDePrevias(
  (valor) => (typeof valor === "string" ? valor : null),
  (url, _valor, bolso) => {
    let dominio = "";
    try {
      dominio = new URL(url).hostname.toLowerCase();
    } catch {
      dominio = "";
    }
    // Sem domínio não há convite a fazer: fica «não deu», que também não busca.
    bolso.set(url, dominio ? { dominio, recolhida: true } : false);
  },
);

/**
 * Só o que **parece** imagem é buscado, e isso é a metade que protege.
 *
 * Desenhar um link é buscá-lo, e buscar é aparecer: quem controla o endereço
 * aprende o IP de quem está lendo a conversa. Buscar todo link entregaria isso
 * a qualquer domínio que alguém colasse ali — inclusive a um link posto na
 * conversa só para colher endereços de quem a lê.
 *
 * Pelo caminho terminar em extensão de imagem, o que atravessa é o link
 * **direto** de mídia. Uma página qualquer que fale de um GIF continua sendo só
 * um link clicável — e é o comportamento certo: ela não é uma imagem.
 *
 * **A exceção é um punhado de domínios, e ela tem nome.** Quem manda um GIF
 * manda `tenor.com/view/…`, que é uma página; exigir o link direto era exigir
 * que a pessoa soubesse a diferença, e o produto parecia não mostrar GIF
 * nenhum. Esses domínios saem de `dominios_de_gif`, no Rust, que é também quem
 * resolve a página até a mídia — e a troca que isso faz está escrita lá.
 *
 * O que **não** muda: nenhum domínio que alguém cole na conversa passa a ser
 * buscado. A lista é fechada e vem dentro do produto.
 */
const EXTENSAO_DE_IMAGEM = /\.(gif|png|jpe?g|webp)$/i;

/**
 * Os domínios de GIF, do Rust. Vazio até a resposta chegar, e vazio é o
 * comportamento de antes — nenhuma página buscada.
 */
let dominiosDeGif = [];

function deUmDominioDeGif(host) {
  const nome = host.toLowerCase();
  // O ponto é o que impede `naotenor.com` de se passar por `tenor.com`: sem
  // ele, todo domínio que termine nessas letras entra na lista fechada.
  return dominiosDeGif.some((dominio) => nome === dominio || nome.endsWith(`.${dominio}`));
}

function pareceImagem(url) {
  try {
    const endereco = new URL(url);
    // A extensão é procurada **no caminho**, e não na URL inteira: `?x=.gif`
    // na consulta faria qualquer página parecer imagem.
    if (EXTENSAO_DE_IMAGEM.test(endereco.pathname)) return true;
    return deUmDominioDeGif(endereco.hostname);
  } catch {
    return false;
  }
}

/**
 * Pede a imagem deste endereço, uma vez, e redesenha quando ela chega.
 *
 * O Rust responde `SemConsentimento` quando o domínio não está liberado, e **não
 * faz requisição nenhuma nesse caso** — ver `previa_de_link`. O que se guarda
 * então é o domínio, que é o que o convite abaixo precisa nomear.
 */
function considerarAPrevia(url) {
  if (previasDeLink.has(url)) return;
  previasDeLink.set(url, null);
  invoke("previa_de_link", { url })
    .then((uri) => {
      previasDeLink.set(url, uri);
      desenharMensagens();
    })
    .catch((falha) => {
      // Guardado como «não deu» e não apagado: sem isto a conversa tentaria de
      // novo a cada desenho, e um endereço que não responde viraria uma batida
      // constante na porta de alguém.
      const dominioPendente = falha?.SemConsentimento?.dominio;
      // **Pixels demais é dito na conversa, com os números** (`PixelsDemais`,
      // do Rust e da página): a imagem cabe no teto de bytes e, aberta,
      // pediria memória demais a esta janela. Só a primeira linha da frase: o
      // «salve-a» da segunda é do anexo, e um link não tem o que salvar.
      const pixels = falha?.PixelsDemais;
      const recusada = pixels
        ? fraseDePrevia({
            refusal: { kind: "TooManyPixels", width: pixels.largura, height: pixels.altura, limit: pixels.teto },
          }).split("\n")[0]
        : "";
      const guardado = dominioPendente ? { dominio: dominioPendente } : false;
      previasDeLink.set(url, recusada ? { recusada } : guardado);
      if (!dominioPendente) console.warn("prévia de link:", falha);
      desenharMensagens();
    });
}

/**
 * O botão que ocupa o lugar de uma prévia ainda não consentida.
 *
 * # Por que um botão, e não a imagem
 *
 * Porque a requisição é a coisa que precisa de permissão, e não o pixel. Quem
 * controla o endereço aprende, só de ser buscado, o endereço de origem de quem
 * está lendo a conversa e a hora em que ele a leu. Um botão põe essa troca nas
 * mãos de quem lê, e o nome do domínio está nele justamente para que a escolha
 * seja sobre alguém, e não sobre «uma imagem».
 *
 * Consentir vale para o **domínio**, uma vez, e fica gravado — e a configuração
 * lista o que foi liberado, para poder desfazer.
 */
function convitePrevia(url, dominio, recolhida = false) {
  const convite = elemento("span", "previa-convite");
  // **A recolhida diz que foi recolhida** (`BolsoDePrevias`): a imagem estava
  // na conversa e saiu da memória para dar lugar a outras. Buscá-la de novo
  // custa o mesmo que da primeira vez, e por isso volta a ser um clique.
  convite.append(elemento(
    "span",
    "previa-convite-frase",
    recolhida ? `Imagem de ${dominio} (oculta para economizar espaço)` : `Imagem de ${dominio}`,
  ));
  const botao = elemento("button", "previa-convite-acao", "Mostrar imagem");
  botao.type = "button";
  botao.dataset.previa = url;
  botao.dataset.dominio = dominio;
  botao.title =
    `Ao mostrar a imagem, o site ${dominio} fica sabendo o endereço de internet deste computador e a hora.`;
  convite.append(botao);
  return convite;
}

/**
 * Libera o domínio e busca a imagem. Ouvinte único na lista, como os vizinhos.
 */
async function mostrarAPrevia(evento) {
  const botao = evento.target.closest?.("[data-previa]");
  if (!botao) return;
  evento.preventDefault();
  const { previa: url, dominio } = botao.dataset;
  try {
    await invoke("consentir_previa", { dominio });
  } catch (falha) {
    console.warn("consentir prévia:", falha);
    return;
  }
  // Esquecido antes de pedir de novo: `considerarAPrevia` não refaz o que já
  // está no mapa, e o que está lá é a recusa por falta de consentimento.
  previasDeLink.delete(url);
  considerarAPrevia(url);
}

/**
 * Abre o endereço de um link de mensagem, fora desta janela.
 *
 * Ouvinte único na lista, e não um por link: uma conversa longa tem centenas
 * de mensagens, e ouvintes por elemento seriam criados a cada desenho. E, com
 * a conversa reconciliada pelo id (lote R63), o link é reaproveitado entre os
 * desenhos: um ouvinte nele guardaria o endereço do desenho em que nasceu. Este
 * lê o `data-url` na hora do clique, e o `vestirComo` o reescreve.
 */
function abrirLinkDaMensagem(evento) {
  const link = evento.target.closest?.("[data-url]");
  if (!link) return;
  evento.preventDefault();
  invoke("abrir_no_navegador", { url: link.dataset.url }).catch((falha) => {
    // **Recusar tem de ser visível.** Um clique que não faz nada é lido como
    // «o app travou», e a pessoa clica de novo.
    console.warn("abrir link:", falha);
    link.setAttribute("title", `${link.dataset.url} — ${fraseDeErro(falha)}`);
    link.classList.add("link-recusado");
  });
}

$("lista-mensagens").addEventListener("click", agirNaPendente);
$("lista-mensagens").addEventListener("click", mostrarAPrevia);
$("lista-mensagens").addEventListener("click", abrirLinkDaMensagem);
$("lista-mensagens").addEventListener("keydown", (evento) => {
  if (evento.key !== "Enter" && evento.key !== " ") return;
  if (!evento.target.closest?.("[data-url]")) return;
  abrirLinkDaMensagem(evento);
});

// ------------------------------------------------------------------ pessoas

/**
 * A faixa da direita: quem está aqui, agrupado por sala.
 *
 * Ela era a sincronia — a média da sala em 52px e uma linha por pessoa da sala
 * ocupada. A avaliação de usabilidade chamou aquilo de o pior erro de alocação
 * da tela, e com razão: 328px permanentes de uma ferramenta de comunicação
 * gastos num dado de diagnóstico, com a lista de pessoas sem aparecer em tela
 * nenhuma fora da coluna de 268px. A média desceu para o rodapé, que é onde a
 * telemetria mora, e as pessoas subiram para a faixa.
 *
 * ---- o alcance desta lista, que é menor do que o nome dela ----
 *
 * `snapshot.voice_rooms` traz `people` para **todo** VoiceRoom e não só para o ocupado, e
 * é isso que esta lista percorre: todo mundo que está em alguma sala de voz.
 *
 * Quem está conectado no servidor **sem** estar numa sala não está aqui, e não
 * está porque o protocolo não o carrega: `Room.people` só cresce com o
 * `Session` desta conexão, com `PersonJoined` — que anuncia a entrada numa sala
 * e traz a sala de voz no próprio campo — e com o autor de uma mensagem. Não há
 * mensagem na fita que diga quem entrou no servidor e ficou fora das salas.
 * Enquanto não houver, a nota do cabeçalho diz de que a lista é, e esta função
 * não inventa o resto.
 *
 * ---- por que agrupado ----
 *
 * Sem grupo, uma dúzia de nomes seguidos não diz de onde nenhum deles fala, e a
 * informação nova que a faixa passou a carregar — que há gente noutras salas —
 * seria justamente a que se perderia. O cabeçalho do grupo é o nome da sala com
 * a ocupação ao lado, que é o mesmo par que a coluna de salas escreve.
 */
/**
 * Repinta a lista com o último snapshot, sem esperar o próximo.
 *
 * É o que `base.js` chama quando um MOD marca ou some. Sem isto, uma marca
 * apareceria no próximo retrato — o que é pouco, mas basta para parecer que
 * apertar o botão do MOD não fez nada.
 */
function redesenharAsPessoas() {
  if (desenhado) desenharPessoas(desenhado);
  // O cartão que deixou a lista não segue tocando. É também por aqui que
  // `escolherApresentacao` e o `aoMudar` do registro calam o som de quem saiu
  // da tela: ver `calarOsSonsQueSairamDaTela`.
  calarOsSonsQueSairamDaTela();
}

// ------------------------------------- a lista reconciliada pelo id da pessoa

/**
 * A chave de um nó da lista de pessoas: `pessoa:<id>` numa linha, `sala:<id>`
 * ou `grupo:<nome>` num grupo, `membro:<id>` numa linha do FORA DO AR; na coluna
 * de canais, `canal:<id>`. Num mapa, e não num atributo: ela é de quem
 * reconcilia, e não da página.
 */
let chaveNaLista = new WeakMap();

/** O nó de MOD que cada marcador guarda o lugar. Ver `noDeMod`. */
let modDoMarcador = new WeakMap();

/** Os nós de MOD que a reconciliação pôs na lista: ela não os desmonta. */
let nosDeModNaLista = new WeakSet();

/**
 * O `open` que a linha montada pediu, da última vez, a cada `<details>` da
 * lista: é por ele que `vestirComo` sabe se o pedido mudou ou se o que está
 * aberto foi a pessoa quem abriu.
 */
let abertoPedido = new WeakMap();

/**
 * **O lugar de um nó de MOD na linha que se monta**, e não o nó.
 *
 * Os cartões e as contribuições chegam montados, e são o mesmo nó entre um
 * retrato e o seguinte (`montarContribuicao`). Anexá-los à
 * linha nova os tiraria da lista para que a reconciliação os devolvesse: um nó
 * que sai do documento e volta é, para a árvore de acessibilidade, outro nó, e
 * o som e a imagem dele recomeçam. O marcador fica no lugar dele na linha
 * montada, e `reconciliarALista` o troca pelo nó, que só se move quando muda
 * de lugar.
 */
function noDeMod(no) {
  if (!no) return no;
  const marcador = document.createComment("");
  modDoMarcador.set(marcador, no);
  return marcador;
}

function nosDeMod(nos) {
  return nos.map(noDeMod);
}


/**
 * **A lista de pessoas reconciliada pelo id, e não repovoada** (pendência 63,
 * a parte (b); lote AX da F5).
 *
 * Cada pessoa manda um `PersonState` por segundo, e cada retrato refazia a
 * lista inteira: os nós trocados a cada quadro. Na árvore de acessibilidade
 * isso é a lista sumindo e voltando — com 50 pessoas, o tamanho do `specs/04`,
 * ela estava inteira em 18 de 38 consultas (`arvore-ax.py`, medido pela F3 em
 * 11/10), e o foco de quem navegava por ela caía a cada quadro.
 *
 * A linha continua montada como sempre, por `linhaDoRoster`, e esta função faz
 * a lista na tela ficar igual a ela mexendo só no que mudou:
 *
 * - **uma linha é a pessoa** (`chaveNaLista`): a que já existe fica com o mesmo
 *   nó, onde quer que esteja — a pessoa que entra numa sala leva o nó para o
 *   grupo dela —, a de quem saiu sai, e a de quem chegou entra;
 * - **um grupo é a sala**, pela mesma regra;
 * - **dentro deles, pela posição**: um filho sem chave casa com o próximo filho
 *   velho da mesma etiqueta e da mesma classe, e recebe os atributos, o texto e
 *   o valor do novo. O que está sob o dedo (`document.activeElement`) não tem o
 *   valor trocado, como em `pintarVolumesDoRoster`;
 * - **um nó de MOD é dele**: vem pelo marcador (`noDeMod`), vai para o lugar do
 *   marcador, e nada aqui entra nele.
 *
 * Um nó só se move quando a ordem muda, e um retrato igual ao anterior não mexe
 * em nada. A bancada `linhas-pelo-id.cjs` prende as duas coisas.
 *
 * **A coluna de salas passa por aqui também** (`desenharCanais`): ela lista
 * quem está em cada sala e tem o ENTRAR NA SALA, que, trocado a cada quadro,
 * saía da árvore com 100 pessoas. Lá a sala é a chave, e a pessoa dentro dela
 * também. A casca do celular veste cada sala na linha montada
 * (`CASCA.vestirASala`, no `desenharCanais`), antes de chegar aqui: o que ela
 * acrescenta é casado como o resto, e o ENTRAR e o ENTRAR MUDO dela atravessam
 * os quadros.
 *
 * **E a coluna de canais**, com o canal como chave: repovoada, ela tirava do
 * documento o botão com o foco do teclado a cada tique (pendência 64).
 *
 * **E as regiões de MOD** (`aplicarARegiao`; lote R63), onde a chave mora nos
 * botões de ação, filhos diretos do contêiner, e não em `li`: é o que
 * `comChave` diz — onde procurar os nós velhos com chave.
 */
function reconciliarALista(lista, filhos, comChave = "li") {
  const velhos = new Map();
  for (const no of lista.querySelectorAll(comChave)) {
    const chave = chaveNaLista.get(no);
    if (chave !== undefined && !velhos.has(chave)) velhos.set(chave, no);
  }
  const contexto = {
    velhos,
    // Um nó velho com chave pode ser querido num grupo que ainda não foi visto:
    // ele não sai até o fim.
    comChave: new Set(velhos.values()),
    usados: new Set(),
    pendentes: [],
  };
  reconciliarOsFilhos(lista, filhos, contexto);
  for (const no of contexto.pendentes) {
    if (!contexto.usados.has(no)) no.remove();
  }
}

/**
 * Os filhos de `alvo` ficam os de `novos`, reaproveitando os velhos.
 *
 * `alvo` é um nó da lista ou um nó novo que entra nela — e aí os filhos dele
 * são os próprios `novos`, que ainda podem trazer a linha velha de alguém (um
 * grupo novo, de uma sala que acabou de ganhar a primeira pessoa).
 */
function reconciliarOsFilhos(alvo, novos, contexto) {
  const antigos = Array.from(alvo.childNodes);
  const desejados = [];
  const pares = [];
  let daqui = 0;
  for (const novo of novos) {
    const mod = modDoMarcador.get(novo);
    if (mod) {
      if (contexto.usados.has(mod)) continue;
      contexto.usados.add(mod);
      nosDeModNaLista.add(mod);
      desejados.push(mod);
      continue;
    }
    let velho = null;
    const chave = chaveNaLista.get(novo);
    if (chave !== undefined) {
      const achado = contexto.velhos.get(chave);
      if (achado && !contexto.usados.has(achado)) velho = achado;
    } else {
      for (let i = daqui; i < antigos.length; i += 1) {
        if (contexto.usados.has(antigos[i]) || !mesmoFeitio(antigos[i], novo)) continue;
        velho = antigos[i];
        daqui = i + 1;
        break;
      }
    }
    const no = velho ?? novo;
    // Um nó novo que não tem par na tela vai entrar nela: é pintado antes.
    if (!velho) assentarOsFundosDe(novo);
    contexto.usados.add(no);
    desejados.push(no);
    pares.push([no, novo]);
  }

  // A ordem: fica no lugar a maior sequência de nós que já está na ordem certa
  // (a maior subsequência crescente das posições velhas), e só o resto se move,
  // cada um para antes do seguinte. Mandar uma linha para trás movia todas as
  // do meio, e o foco que estivesse numa delas caía (rodada 1, M1). O que não
  // é daqui fica onde está, e sai depois.
  const daquiMesmo = new Set(desejados);
  // **O caminho rápido** (rodada 2, N1): em quase todo quadro nada mudou de
  // lugar, e andar o cursor sobre os filhos confere isso sem alocar nada. A
  // subsequência — um `Map` das posições, os vetores dela e um `Set` em todo
  // elemento da lista, a todo quadro — deixava o redesenho de 251 pessoas uns
  // 20% mais caro. Ela só roda quando há o que inserir ou mover.
  let cursor = alvo.firstChild;
  let emOrdem = true;
  for (const no of desejados) {
    while (cursor && !daquiMesmo.has(cursor)) cursor = cursor.nextSibling;
    if (no !== cursor) {
      emOrdem = false;
      break;
    }
    cursor = cursor.nextSibling;
  }
  if (!emOrdem) {
    const posicao = new Map(Array.from(alvo.childNodes, (filho, i) => [filho, i]));
    const valores = desejados.map((no) => posicao.get(no) ?? -1);
    // **Quem tem o foco fica, e os outros se movem em volta dele** (lote ECO,
    // rodada 1, M1). Mover é tirar e pôr, e o nó tirado perde o foco e a
    // seleção, mesmo voltando. Numa troca, qualquer um dos dois pode ser o que
    // se move, e o desempate da subsequência escolhia sem olhar: a própria
    // mensagem gravada com um id de antes ia para antes da outra, e caíam o
    // foco no link e a seleção no corpo. Os nós fora de ordem em relação ao
    // que tem o foco saem da conta; o que sobra é compatível com ele, e a maior
    // sequência do que sobra passa por ele. Custa mover mais quando é ele
    // quem mudou de lugar. O que nenhuma ordem evita é o nó que muda de pai
    // (a pessoa que entra numa sala): esse vem de fora, e é posto.
    const preferido = indiceDoQueGuardaOFoco(desejados, valores);
    if (preferido >= 0) {
      const ali = valores[preferido];
      for (let i = 0; i < valores.length; i += 1) {
        if (i < preferido ? valores[i] > ali : valores[i] < ali) valores[i] = -1;
      }
    }
    const ficam = new Set(maiorSequenciaCrescente(valores).map((i) => desejados[i]));
    for (let i = desejados.length - 1; i >= 0; i -= 1) {
      if (!ficam.has(desejados[i])) alvo.insertBefore(desejados[i], desejados[i + 1] ?? null);
    }
  }
  for (const filho of Array.from(alvo.childNodes)) {
    if (daquiMesmo.has(filho)) continue;
    if (contexto.comChave.has(filho) || nosDeModNaLista.has(filho)) contexto.pendentes.push(filho);
    else filho.remove();
  }

  for (const [no, novo] of pares) {
    if (no !== novo) vestirComo(no, novo);
    else if (no.localName === "details") abertoPedido.set(no, no.open);
    if (novo.nodeType === Node.ELEMENT_NODE) reconciliarOsFilhos(no, Array.from(novo.childNodes), contexto);
  }
}

/**
 * O índice, em `desejados`, do nó que já está ali (`valores[i] >= 0`) e tem
 * dentro dele o foco do teclado; sem o foco em nenhum deles, o que tem o
 * começo da seleção. `-1` quando não há. Ver `reconciliarOsFilhos`.
 */
function indiceDoQueGuardaOFoco(desejados, valores) {
  const foco = document.activeElement;
  for (const dentro of [foco === document.body ? null : foco, document.getSelection()?.anchorNode]) {
    if (!dentro) continue;
    const i = desejados.findIndex((no, j) => valores[j] >= 0 && no.contains(dentro));
    if (i >= 0) return i;
  }
  return -1;
}

/**
 * Os índices da maior subsequência estritamente crescente de `valores`, em
 * ordem; os negativos (nós que ainda não estão ali) ficam de fora.
 */
function maiorSequenciaCrescente(valores) {
  const pontas = []; // pontas[k]: o índice que termina a melhor sequência de tamanho k + 1
  const anterior = new Array(valores.length).fill(-1);
  valores.forEach((valor, i) => {
    if (valor < 0) return;
    let baixo = 0;
    let alto = pontas.length;
    while (baixo < alto) {
      const meio = (baixo + alto) >> 1;
      if (valores[pontas[meio]] < valor) baixo = meio + 1;
      else alto = meio;
    }
    if (baixo > 0) anterior[i] = pontas[baixo - 1];
    pontas[baixo] = i;
  });
  const indices = [];
  for (let i = pontas.length ? pontas[pontas.length - 1] : -1; i >= 0; i = anterior[i]) indices.push(i);
  return indices.reverse();
}

/**
 * Se um filho velho sem chave pode virar o novo: a mesma etiqueta e o mesmo
 * feitio, que é a **primeira** classe. A classe inteira muda com o estado — o
 * detalhe nativo de quem começa a falar vira `pessoa falando`, o ENTRAR vira
 * `voice_room-entrar aqui` —, e comparada inteira refazia o nó com o que ele
 * tivesse dentro, um nó de MOD inclusive (rodada 1 do lote AX, M2). O resto da
 * classe chega pelo `vestirComo`.
 */
function mesmoFeitio(velho, novo) {
  if (velho.nodeType !== novo.nodeType) return false;
  if (chaveNaLista.has(velho) || nosDeModNaLista.has(velho) || modDoMarcador.has(velho)) return false;
  if (velho.nodeType === Node.TEXT_NODE) return true;
  if (velho.nodeType !== Node.ELEMENT_NODE) return false;
  return velho.localName === novo.localName && velho.classList[0] === novo.classList[0];
}

/**
 * O nó velho com os atributos, o texto e o valor do novo.
 *
 * **O `open` de um `<details>` é de quem o abriu** (rodada 1 do lote AX, I1).
 * A linha montada só pede aberto o que é «interessante» — o SINAL E ESTADO de
 * quem está muda, por exemplo —, e copiar o pedido a cada quadro fechava, no
 * tique seguinte, o «⋯» e o SINAL E ESTADO que a pessoa abriu, com o volume
 * de dentro. O pedido vale quando muda (`abertoPedido`); fora disso, fica o
 * que a pessoa escolheu.
 *
 * **Fora o `open`, todo atributo que a linha montada não tem sai.** A casca do
 * celular contava com isso (M4 da revisão): ela vestia o `li.voice_room` depois
 * do desenho, marcado com `data-celular`, e só o vestia de novo porque a marca
 * saía aqui. Desde o `CASCA.vestirASala` (16/10) ela veste a linha montada, e o
 * que acrescenta vem nos dois lados da comparação: nenhum atributo precisa sair
 * para ela.
 *
 * **O `style` passa pelo CSSOM, e não pelo atributo** (lote R63). A CSP do
 * produto é `style-src 'self'`, e ela recusa o `style` escrito por
 * `setAttribute`: medido no Chromium e no WebKit da bancada, o texto fica no
 * atributo e nada é aplicado. `style.cssText` é aceito. É o avatar da conversa,
 * que ganha o retrato (`aplicarAvatar`) num nó reaproveitado.
 */
function vestirComo(velho, novo) {
  if (velho.nodeType === Node.TEXT_NODE) {
    if (velho.nodeValue !== novo.nodeValue) velho.nodeValue = novo.nodeValue;
    return;
  }
  const detalhe = velho.localName === "details";
  // Um dos dois tem imagem de fundo: o `style` deles não se compara pelo
  // atributo (ver `vestirOEstiloComFundo`). O novo com a imagem já escrita (não
  // foi montado solto) segue o caminho de sempre.
  const { pintados, pedidos } = fundos();
  const comFundo = !pintados.has(novo) && (pedidos.has(novo) || pintados.has(velho));
  for (const nome of velho.getAttributeNames()) {
    if (detalhe && nome === "open") continue;
    if (comFundo && nome === "style") continue;
    if (!novo.hasAttribute(nome)) velho.removeAttribute(nome);
  }
  if (comFundo) vestirOEstiloComFundo(velho, novo);
  for (const nome of novo.getAttributeNames()) {
    if (detalhe && nome === "open") continue;
    // A marca do pedido é do elemento solto, e não vai para o que está na tela.
    if (nome === "data-fundo-pendente" || (comFundo && nome === "style")) continue;
    const valor = novo.getAttribute(nome);
    if (velho.getAttribute(nome) === valor) continue;
    if (nome === "style") velho.style.cssText = novo.style.cssText;
    else velho.setAttribute(nome, valor);
  }
  if (detalhe) {
    const pedido = novo.hasAttribute("open");
    if (abertoPedido.get(velho) !== pedido) velho.open = pedido;
    abertoPedido.set(velho, pedido);
  }
  // O valor de um deslizante é propriedade, e não atributo.
  if (velho.localName === "input" && velho.value !== novo.value && velho !== document.activeElement) {
    velho.value = novo.value;
  }
}

function desenharPessoas(snapshot) {
  const nossa = snapshot.voice_rooms.find((c) => c.occupied_by_us);
  // **`pessoas.lista`** (rascunho §3, tarefa 5): o que os MODs acrescentam,
  // acima da lista; e, substituída, a ordem e os grupos **dentro de cada
  // seção**. As seções — as salas, FORA DE SALA, NO SERVIDOR — são do produto:
  // quem está na sala de quem ouve você é verdade de confiança, e um MOD não a
  // reorganiza (decisão da orquestradora, 09/10).
  aplicarARegiao("pessoas.lista", $("roster-mods"));
  const arranjo = arranjoDe("pessoas.lista");
  // Contra todos, nas salas e fora delas: cada seção é ordenada à parte.
  identificadoresIgnorados.set("pessoas.lista", quantosIgnorados(arranjo, new Set([
    ...snapshot.presentes.map((pessoa) => pessoa.id),
    ...snapshot.voice_rooms.flatMap((sala) => sala.people.map((pessoa) => pessoa.id)),
  ])));
  const ordenar = (linhas, pessoas) => emGrupos(linhas, pessoas, arranjo, "Outras pessoas", "roster-subgrupo");
  // Refeito a cada quadro: a ficha aberta lê daqui quem a pessoa é agora.
  pessoasDaLista.clear();

  // **Os grupos do protótipo aprovado da 2.0**: «Na chamada · 2» e
  // «Disponíveis · 2». O app tem várias salas, e o protótipo uma só: com uma
  // sala ocupada o grupo dela se chama «Na chamada»; com mais de uma, cada
  // grupo leva o nome da sala. O número é quantas pessoas estão ali (o limite
  // fica na coluna das salas, na dica de cada uma).
  const ocupadas = snapshot.voice_rooms.filter((voice_room) => voice_room.people.length > 0);
  // Quem transmite, e **o quê**: a câmera não é «Compartilhando tela»
  // (relato do dono em 05/12/2026, com a própria câmera ligada). O tipo vem da
  // abertura do fluxo (`tipoDaTransmissao`, em `camera.js`); a própria câmera
  // a janela já sabe.
  const transmitindo = new Map(
    (Array.isArray(snapshot.transmissoes) ? snapshot.transmissoes : []).map((t) => [
      String(t.de),
      t.e_minha && typeof ehAMinhaCamera === "function" && ehAMinhaCamera(t.tela) ? "camera"
        : (typeof tipoDaTransmissao === "function" ? tipoDaTransmissao(t.tela) : null) ?? "ao-vivo",
    ]),
  );
  const grupos = ocupadas
    .map((voice_room) =>
      grupoDeSala(
        ocupadas.length === 1 ? "Na chamada" : voice_room.name,
        `${voice_room.people.length}`,
        voice_room.occupied_by_us,
        ordenar(voice_room.people.map((pessoa) =>
          linhaDoRoster(
            {
              // **O `id` vem junto.** Ele é o que liga a linha à pessoa real —
              // a contribuição que a apresenta, a ação que ela abre — e o nome
              // desenhado não serve para nada disso: um MOD pode tê-lo trocado.
              id: pessoa.id,
              nome: apelidoApresentado(pessoa.id, pessoa.nickname) + (pessoa.is_self ? " (você)" : ""),
              eu: Boolean(pessoa.is_self),
              // Esta ramificação é a de quem está **numa sala**: é dela que
              // sai a diferença entre «o microfone está aberto» e «a voz está
              // indo para alguém». Ver `estado` em `linhaNativaDoRoster`.
              emSala: true,
              ratio: pessoa.signal,
              faixa: pessoa.sync_band,
              falando: pessoa.speaking,
              atField: pessoa.muted,
              isolado: pessoa.total_isolation,
              // O deslizante é dos outros: baixar o próprio volume não faz
              // nada, porque a própria voz nunca entra na mistura
              // (`specs/03-audio.md`).
              volume: pessoa.is_self ? null : pessoa.nickname,
              nossaSala: voice_room.occupied_by_us,
              moderar: quemPodeSerModerado(pessoa, snapshot),
              // PONTE-NO-SERVIDOR: por qual ponte a pessoa entrou (ADR 0074).
              pelaPonte: pessoa.pela_ponte ?? null,
              compartilhando: transmitindo.get(String(pessoa.id)) ?? null,
            },
            snapshot.audio_available,
          ),
        ), voice_room.people),
        voice_room.id,
      ),
    );

  // Fora de sala, o próprio operador ganha um grupo com o nome do lugar onde
  // ele está. O sinal é a medida que `specs/06-clientes-gui.md` chama de
  // permanente, e sumir com ela porque ainda não se entrou em sala nenhuma
  // seria escondê-la justo enquanto se decide em qual entrar. O rótulo do grupo
  // é o mesmo `FORA DE SALA` que o rodapé escreve, e não um grupo sem nome:
  // um cartão solto no alto da lista pareceria pertencer à primeira sala.
  // **«Disponíveis»** (protótipo aprovado da 2.0): quem está no servidor e fora
  // das salas de voz, com você no fim quando também está fora. Eram dois
  // grupos para o mesmo lugar: «Fora das salas de voz», só com você (e a
  // telemetria que só a própria sessão mede, que continua na sua linha), e
  // «No servidor, fora das salas de voz», com os outros.
  //
  // Quem está conectado e fora de toda sala é uma subtração, e não uma terceira
  // lista: `presentes` é todo mundo, as salas dizem quem está sentado, e quem
  // sobra está no saguão (`PersonPresent` e `PersonGone` no protocolo).
  const sentados = new Set(
    snapshot.voice_rooms.flatMap((voice_room) => voice_room.people.map((pessoa) => pessoa.id)),
  );
  const noSaguao = snapshot.presentes.filter(
    (pessoa) => !sentados.has(pessoa.id) && !pessoa.is_self,
  );
  const disponiveis = noSaguao.map((pessoa) =>
    linhaDoRoster(
      {
        id: pessoa.id,
        nome: apelidoApresentado(pessoa.id, pessoa.nickname),
        emSala: false,
        ratio: null,
        faixa: null,
        falando: false,
        atField: pessoa.muted,
        isolado: pessoa.total_isolation,
        volume: null,
        moderar: quemPodeSerModerado(pessoa, snapshot),
        // PONTE-NO-SERVIDOR: por qual ponte a pessoa entrou (ADR 0074).
        pelaPonte: pessoa.pela_ponte ?? null,
      },
      snapshot.audio_available,
    ),
  );
  const dadosDisponiveis = [...noSaguao];
  if (!nossa) {
    disponiveis.push(
      linhaDoRoster(
        {
          id: snapshot.me,
          nome: `${apelidoApresentado(snapshot.me, snapshot.nickname)} (você)`,
          eu: true,
          emSala: false,
          ratio: snapshot.telemetry.signal,
          faixa: snapshot.telemetry.sync_band,
          falando: snapshot.speaking,
          atField: snapshot.muted,
          isolado: snapshot.total_isolation,
          volume: null,
        },
        snapshot.audio_available,
      ),
    );
    dadosDisponiveis.push({ id: snapshot.me });
  }
  if (disponiveis.length > 0) {
    grupos.push(grupoDeSala("Disponíveis", `${disponiveis.length}`, false, ordenar(disponiveis, dadosDisponiveis)));
  }

  // Na lista única também entram os perfis sem uma linha de presença.
  const desconectados = CASCA.modaisDoServidor?.desconectados(pessoasDaLista, foraDoAr) ?? foraDoAr;
  if (desconectados.length > 0) grupos.push(grupoForaDoAr(desconectados));

  // **Reconciliada pelo id, e não repovoada** (pendência 63, (b)): ver
  // `reconciliarALista`. A lista refeita a cada retrato sumia e voltava na
  // árvore de acessibilidade. O grupo FORA DO AR tem a chave do nome
  // (`grupoDeSala`), e cada linha dele a do membro (`grupoForaDoAr`).
  reconciliarALista($("lista-roster"), grupos);
  // Uma vez, e na lista: ver `ligarAcoesDeApresentacao` em `base.js`.
  ligarAcoesDeApresentacao($("lista-roster"));
  conferirAFichaAberta(snapshot);

  // Duas contagens, e a de fora existe porque a de dentro sozinha mentia por
  // omissão: `12 EM SALAS DE VOZ` ao lado de `PESSOAS` era lido como a
  // população do servidor, e não era.
  // «Convidar pessoas» sob a lista: o item do menu do servidor, com a regra
  // dele (num servidor comum, só quem hospeda tem o link do servidor; num
  // cego, quem pode convidar, com o convite que leva a chave). O retrato vai
  // ao menu antes da pergunta: o cabeçalho, que também o entrega, desenha
  // depois das pessoas, e a regra leria a permissão do quadro anterior.
  if (typeof rotularOMenuDoServidor === "function") rotularOMenuDoServidor(snapshot);
  const convidar = typeof ITENS_DO_MENU_DO_SERVIDOR === "undefined"
    ? null
    : ITENS_DO_MENU_DO_SERVIDOR.find((item) => item.id === "menu-servidor-convidar");
  porOEscondido($("pessoas-convidar"), !(convidar && convidar.mostra()));

  // «Membros 4», como no protótipo: quantas pessoas estão no servidor agora.
  const emSalas = snapshot.voice_rooms.reduce((soma, voice_room) => soma + voice_room.people.length, 0);
  const total = Math.max(snapshot.presentes.length, emSalas);
  medido($("pessoas-conta"), String(total));
  medido($("pessoas-total-lido"), total === 1 ? "1 pessoa no servidor" : `${total} pessoas no servidor`);
}

/**
 * Põe nos deslizantes do roster o que a última leitura de `volumes_locais`
 * disse.
 *
 * O que está sob o dedo fica: escrever nele no meio do arrasto tiraria o
 * polegar de quem o move, que é o mesmo cuidado de `desenharSomDoPalco`.
 */
function pintarVolumesDoRoster() {
  for (const deslizante of document.querySelectorAll("#lista-roster input.volume, #ficha-pessoa input.volume")) {
    if (deslizante === document.activeElement) continue;
    deslizante.value = String(volumesLidos.get(deslizante.dataset.pessoa) ?? 100);
  }
}

/**
 * O grupo FORA DO AR: os membros que não estão conectados, apagados e só com o
 * nome.
 *
 * **Só o nome**, e é a decisão D-fio-4: sem papéis e sem horário. O fio nem os
 * traz (`MembroForaDoAr` é id e apelido), e esta linha não os inventa — «visto
 * por último» seria dizer a todo membro quando cada outro sai.
 *
 * **Não é um `li.pessoa`.** Aquela é a linha de quem está aqui: um MOD a
 * apresenta (`pessoa.cartao`, `pessoa.identidade`), e ela carrega sinal e
 * volume. Nada disso cabe a quem está fora: nenhuma medida existe, e nenhum MOD
 * ganhou a lista de membros.
 *
 * **A linha abre a ficha do membro, e só isso** (1.0.1, aprovado pelo dono em
 * 13/11/2026). Ela era texto solto, e a ficha de quem está fora do ar só se
 * alcançava pela página de perfis. Agora o nome é um botão do produto
 * (`botaoDaFicha`, o mesmo `data-ficha-pessoa` das linhas de quem está aqui):
 * o clique, o Enter e o toque no celular abrem `abrirFichaDaPessoa`, pela
 * delegação da lista. A ficha de quem não está conectado diz FORA DO AR e não
 * tem volume, moderação nem ação ou seção de MOD (`pessoaQueNaoEstaConectada`,
 * `fichaDaPessoa`): a linha não ganhou nenhuma ação de MOD, nenhum estado e
 * nenhum horário — continua sendo o apelido.
 *
 * **Cada linha é o membro** (`membro:<id>`; lote FORA, pendência 63). Sem chave,
 * as linhas casavam pela posição em `reconciliarALista`, e quando alguém do
 * meio se conectava os nomes escorregavam pelos nós: o leitor de tela parado em
 * «Carla» passava a ler «Bruno» no mesmo nó, e quem saía do documento era o nó
 * do último, e não o de quem se conectou. O prefixo é um espaço só dele: a
 * mesma conta é `pessoa:<id>` quando está conectada, e por um instante é as duas
 * — o retrato chega antes de a lista de membros ser buscada —, sem uma tomar o
 * nó da outra. O `id` é a conta: fica na chave e no alvo da ficha, e o texto da
 * linha segue sendo só o apelido.
 */
function grupoForaDoAr(membros) {
  const linhas = membros.map((membro) => {
    // O nome exibido do perfil, quando há um, como a linha de quem está aqui
    // (`nomeNaLinha`); sem perfil, o apelido de membro.
    const nome = nomeNaLinha({ id: membro.id, nome: String(apelidoApresentado(membro.id, membro.nickname) ?? "") });
    const li = elemento("li", "membro-fora-do-ar");
    // O apelido é o texto do botão, e o nome acessível o repete («Abrir a
    // ficha de …»): quem ouve a tela sabe de quem é a ficha e o que o Enter faz.
    const abrir = botaoDaFicha({ id: membro.id, nome }, nome);
    abrir.classList.add("membro-fora-do-ar-abrir");
    // **A foto de quem está fora** (2.0.5, relato do dono: «os perfis das
    // pessoas devem ser possíveis de ver quando estão offline: os ícones delas,
    // porque só aparece o nome»). O servidor manda a imagem e o perfil de todo
    // membro no aperto de mão, e o core os guarda; era esta linha que só
    // desenhava o nome. O mesmo quadrado das linhas de quem está aqui, pela
    // mesma precedência (`vestirAvatar`), e decoração para o leitor de tela: o
    // nome está ao lado. A imagem nativa é pedida por
    // `idsQueTambemQueremRetrato`.
    const avatar = elemento("span", "pessoa-avatar membro-fora-do-ar-avatar", iniciaisDoApelido(nome));
    avatar.setAttribute("aria-hidden", "true");
    vestirAvatar(avatar, membro.id);
    abrir.replaceChildren(avatar, elemento("span", "membro-fora-do-ar-nome", nome));
    li.append(abrir);
    chaveNaLista.set(li, `membro:${membro.id}`);
    return li;
  });
  const grupo = grupoDeSala("Desconectados", `${membros.length}`, false, linhas);
  grupo.dataset.foraDoAr = "sim";
  return grupo;
}

/** Um grupo da faixa: o nome de uma sala e os cartões de quem está nela. */
function grupoDeSala(nome, ocupacao, nossa, cartoes, sala = null) {
  const grupo = elemento("li", "roster-grupo");
  // A chave do grupo é a sala; `FORA DE SALA` e o saguão, que não são salas,
  // pelo nome que esta tela lhes dá. Ver `reconciliarALista`.
  chaveNaLista.set(grupo, sala !== null ? `sala:${sala}` : `grupo:${nome}`);
  // O título de uma sala muda sem a sala mudar («Na chamada» com uma sala
  // ocupada, o nome dela com duas): o grupo diz de que sala é.
  if (sala !== null) grupo.dataset.sala = String(sala);
  if (nossa) grupo.dataset.nossa = "sim";

  const cabeca = elemento("h3", "roster-sala");
  cabeca.append(elemento("span", "roster-sala-nome", nome));
  if (ocupacao !== null) cabeca.append(elemento("span", "roster-sala-conta", ocupacao));
  // Que se está nesta sala, em palavra e não só na marca da borda: a borda é
  // cor, e `specs/06-clientes-gui.md` não aceita informação que só a cor carregue.
  if (nossa) cabeca.append(elemento("span", "roster-sala-aqui", "você está aqui"));

  // **`sala.acoes`** — ferramentas ligadas a uma sala de voz, no cabeçalho do
  // grupo dela. Só para salas de verdade: `FORA DE SALA` e o saguão são
  // agrupamentos que esta tela inventa, e não salas que alguém possa alcançar.
  if (sala !== null) {
    cabeca.append(...nosDeMod(conteudoDasContribuicoes("sala.acoes", String(sala))));
    const acoesDaSala = acoesDasContribuicoes("sala.acoes", String(sala), { canal: sala });
    if (acoesDaSala.length) {
      const caixa = elemento("span", "faixa-de-acoes-de-mod");
      caixa.append(...acoesDaSala);
      cabeca.append(caixa);
    }
  }

  const lista = elemento("ul", "roster-pessoas");
  lista.append(...cartoes);

  grupo.append(cabeca, lista);
  return grupo;
}

/**
 * A média de sinal da sala ocupada, no rodapé.
 *
 * Ela **não é calculada aqui**. Chega em `voice_room.sync` já com faixa e decidida
 * uma vez no core — `types.rs` argumenta que duas cascas com duas cópias de
 * "85 é nominal" são duas cascas que discordam no dia em que uma delas for
 * atualizada, e o comp faz exatamente essa cópia (`corSync(media)` na casca).
 * `null` quando a sala está vazia: uma sala sem ninguém não tem média, e zero
 * pintaria toda sala parada de vermelho.
 *
 * O travessão fica, e é a metade da regra de omissão do v3 que esta tela não
 * inverteu: aqui a ausência responde a uma pergunta que o rótulo ao lado acabou
 * de fazer, e o `title` diz o que falta para haver número.
 */
function desenharMedia(voice_room) {
  const celula = $("tel-sinal");
  const valor = $("tel-sinal-valor");
  const marca = $("tel-sinal-marca");

  if (!voice_room || !voice_room.sync) {
    // Sem sala, ou numa sala vazia. Não é uma média baixa: é a ausência de
    // qualquer coisa para tirar média de.
    delete celula.dataset.faixa;
    escreverOTexto(marca, "");
    naoMedido(valor, voice_room ? "Esta sala está vazia" : "Você não está em nenhuma sala");
    return;
  }

  const sync = voice_room.sync;
  // Só quando muda, como o texto (lote R63): ver `escreverOTexto`.
  if (celula.dataset.faixa !== sync.band) celula.dataset.faixa = sync.band;
  // A marca de bloco é a metade que sobrevive sem cor. Ela fica em face
  // monoespaçada ao lado do número porque a Saira Condensed, que desenha o
  // número, não tem `U+2588`.
  escreverOTexto(marca, marcaSync(sync.band));
  medido(valor, String(sync.ratio));
}

/**
 * O cartão de uma pessoa.
 *
 * Três faixas de informação, e todas as três têm acompanhante textual: o
 * número ao lado da marca de bloco, a barra de 20 blocos, e a pastilha de
 * estado em palavra. Nenhuma delas depende de enxergar a cor
 * (`specs/06-clientes-gui.md`), e é essa a propriedade que a mudança de coluna
 * tinha de preservar inteira — ela veio junto, sem uma linha de diferença.
 */
/**
 * A linha de uma pessoa na faixa — nativa, ou a que um MOD desenhou no lugar.
 *
 * # Por que a substituição existe
 *
 * U27 da auditoria de 20/09/2026: «Cartões na API são conteúdo adicional, sem
 * interação, sem composição de banner e sem substituição dos campos nativos.
 * Isso é inferior ao PERFIS anterior.» Um MOD de perfis podia escrever uma
 * linha **embaixo** do nome, e o nome continuava sendo o apelido do servidor.
 *
 * # O que a substituição não move
 *
 * Três coisas, e elas são o contrato inteiro:
 *
 * - **a identidade real.** O clique continua indo ao `id` da pessoa, e não ao
 *   texto que o MOD desenhou. §6 do plano: «o host liga as ações ao ID real,
 *   nunca ao texto desenhado»;
 * - **o diagnóstico nativo.** Sinal, barra e estado do microfone continuam
 *   alcançáveis: eles descem para um `<details>` do produto em vez de sumirem.
 *   U15 pediu hierarquia, e não apagamento;
 * - **a moderação.** Se esta sessão tem verbo sobre esta pessoa, o caminho
 *   até ele continua montado pelo produto, com o nome acessível do produto.
 *
 * Personalização estética pode substituir a faixa de sinal; não pode
 * falsificar autorização nem encobrir uma confirmação de confiança.
 */
function linhaDoRoster(pessoa, temAudio) {
  const substituicao = pessoa.id === undefined || pessoa.id === null
    ? null
    : contribuicoesDosMods.escolherSubstituicao(
      "pessoa.cartao",
      String(pessoa.id),
      preferidoDeApresentacao(),
    ).escolhida;
  // **Uma substituição sem conteúdo não substitui nada.**
  //
  // A validação nativa de 20/09/2026: o PERFIS registra a apresentação de
  // todo mundo assim que sobe, e devolve `null` para quem ainda não tem perfil
  // preenchido. A linha ficava com um alvo de clique vazio e um `DETALHES`
  // recolhido no lugar do nome — o produto apagando a identidade nativa em
  // troca de nada.
  //
  // O cartão é pedido **antes** de escolher o desenho, e não dentro dele:
  // «tem conteúdo» é a pergunta que decide. Montá-lo aqui não custa uma
  // segunda montagem — `montarContribuicao` guarda o nó por destino, e
  // `linhaSubstituida` recebe o mesmo.
  const cartao = substituicao ? cartaoDeContribuicao(substituicao, pessoa.id) : null;
  const item = cartao
    ? linhaSubstituida(pessoa, temAudio, substituicao, noDeMod(cartao))
    : linhaNativaDoRoster(pessoa, temAudio);
  // A chave da linha é a pessoa, e não o lugar dela na lista: ver
  // `reconciliarALista`. E o id escrito na linha, da mesma fonte da chave: a
  // folha da pessoa do celular o lê para pedir o `pessoa.detalhes` dela.
  if (pessoa.id !== undefined && pessoa.id !== null) {
    chaveNaLista.set(item, `pessoa:${pessoa.id}`);
    item.dataset.pessoaId = String(pessoa.id);
  }

  // **`pessoa.detalhes` na linha nativa** (achado do passo 7 da auditoria do
  // v6; decisão da orquestradora, 16/10): ele só tinha lugar na linha
  // apresentada por um MOD, e numa nativa a contribuição era aceita e não
  // aparecia.
  //
  // **0.19, pedido do dono: a linha não expande mais.** O `pessoa.detalhes`,
  // as ações de MOD, o volume e a moderação foram para a ficha da pessoa
  // (`abrirFichaDaPessoa`), que o toque na linha abre. Na linha nativa o alvo
  // é a linha inteira (`botaoDaFicha`, esticado sobre ela); na apresentada por
  // um MOD, um «⋯» do produto ao lado do cartão (`linhaSubstituida`).
  if (pessoa.id !== undefined && pessoa.id !== null) {
    pessoasDaLista.set(String(pessoa.id), { pessoa, temAudio });
    if (!cartao) item.append(botaoDaFicha(pessoa));
  }

  // PONTE-NO-SERVIDOR-INICIO — **«entrou pela ponte de Maria»** (desenho de
  // alcance, decisão 6; ADR 0074): quem hospeda aceita sem aprovar cada
  // entrada, e a marca é o que todo mundo lá dentro vê. Nas duas linhas, a
  // nativa e a apresentada por um MOD: é o produto dizendo por onde a pessoa
  // chegou, e não um cartão.
  if (pessoa.pelaPonte) item.append(marcaDaPonte(pessoa.pelaPonte));
  // PONTE-NO-SERVIDOR-FIM

  // **Mas o acesso ao MOD não some junto.** Quem não tem perfil é exatamente
  // quem precisa alcançar o editor. A ação principal do provedor vira um botão
  // do produto na linha nativa, com o nome da pessoa no rótulo acessível.
  if (cartao === null && substituicao?.acaoPrincipal) {
    item.append(aPortaDoProvedor(pessoa, substituicao, true));
  }

  // **`pessoa.cartao` no modo `adicionar`** — o MOD acrescenta um bloco à
  // linha sem tomar o desenho dela. Aqui e não dentro de cada ramo porque o
  // acréscimo vale nos dois: um MOD que substituiu a apresentação não é dono
  // do ponto, e um segundo MOD que só acrescenta continua tendo onde entrar.
  //
  // Por último, pelo mesmo motivo escrito em `linhaNativaDoRoster`: o que o
  // produto diz sobre a pessoa vem antes do que um terceiro acrescenta.
  if (pessoa.id !== undefined && pessoa.id !== null) {
    item.append(...nosDeMod(conteudoDasContribuicoes("pessoa.cartao", String(pessoa.id))));
  }
  return item;
}

// PONTE-NO-SERVIDOR-INICIO
/** A marca de quem entrou pela ponte de um amigo, na linha da pessoa. */
function marcaDaPonte(ponte) {
  const marca = document.createElement("span");
  marca.className = "pessoa-pela-ponte";
  marca.textContent = FRASES_DA_PONTE_NO_SERVIDOR.marca(ponte);
  return marca;
}
// PONTE-NO-SERVIDOR-FIM

/**
 * Quem o servidor escolheu para apresentar as pessoas, quando há disputa.
 *
 * Lido de `camada-mods.js`, que é onde a decisão pertence: a gestão mostra a
 * disputa e a pessoa que administra escolhe. Sem escolha, a prioridade decide
 * — determinística, e nunca «a última resposta assíncrona vence».
 */
function preferidoDeApresentacao() {
  return typeof modPreferidoPara === "function" ? modPreferidoPara("pessoa.cartao") : "";
}

/**
 * A linha desenhada por um MOD, com o que o produto mantém por cima dela.
 *
 * A raiz é do produto e o conteúdo é do MOD. Isso importa para a lista: `<li>`
 * dentro de `<ul>` é o que faz um leitor de tela anunciar «3 de 12», e um MOD
 * que devolvesse a raiz poderia devolver qualquer etiqueta.
 */
/**
 * O alvo de clique do produto que leva ao MOD, com o nome da pessoa.
 *
 * **O nome acessível identifica a pessoa, sempre.** Ele era
 * `nomeAcessivel || pessoa.nome`, e um provedor que declarasse algo genérico —
 * «abrir o perfil» — fazia vinte linhas terem o mesmo rótulo. Quem navega por
 * leitor de tela ouvia vinte vezes a mesma coisa e não sabia em quem estava.
 * O nome vem primeiro e é do produto; o que o MOD declarou entra depois dele.
 */
function aPortaDoProvedor(pessoa, contribuicao, comRotulo = false) {
  const porta = elemento("button", "pessoa-apresentada-porta");
  porta.type = "button";
  // **Um rótulo que se vê**, quando o botão não embrulha nada.
  //
  // O reteste de `c4fe3ea`: «existe botão acessível para abrir o PERFIS, mas
  // sem texto/ícone visível». `aria-label` serve a quem ouve a tela; quem
  // olha via um retângulo vazio ao lado do nome. Na linha apresentada o botão
  // embrulha o cartão do MOD e o cartão **é** o rótulo; na linha nativa de
  // quem não tem conteúdo não há cartão, e aí o rótulo precisa existir.
  if (comRotulo) {
    porta.classList.add("pessoa-apresentada-porta-vazia");
    porta.append(elemento("span", "pessoa-apresentada-porta-rotulo",
      contribuicao.rotulo || "Perfil"));
  }
  porta.dataset.acaoDeMod = contribuicao.acaoPrincipal;
  porta.dataset.modDaAcao = contribuicao.mod;
  porta.dataset.pessoaDaAcao = String(pessoa.id);
  const oQueEleFaz = contribuicao.nomeAcessivel || "abrir";
  porta.setAttribute("aria-label", `${pessoa.nome} — ${oQueEleFaz} em ${contribuicao.mod}`);
  return porta;
}

function linhaSubstituida(pessoa, temAudio, contribuicao, cartao) {
  const item = elemento("li", pessoa.falando ? "pessoa falando" : "pessoa");
  item.dataset.apresentadaPor = contribuicao.mod;
  item.classList.add("pessoa-apresentada");

  // O MOD apresenta a pessoa; nome verificável e moderação ficam nos detalhes nativos.
  // **O miolo é do MOD**, numa caixa fechada, separada dos detalhes nativos, com
  // o conteúdo dentro de um alvo de clique do produto quando há ação principal.
  const miolo = elemento("div", "pessoa-miolo");
  if (contribuicao.acaoPrincipal) {
    const porta = aPortaDoProvedor(pessoa, contribuicao);
    porta.append(cartao);
    miolo.append(porta);
  } else {
    miolo.append(cartao);
  }
  // A faixa contém a apresentação; os detalhes e acréscimos seguem abaixo.
  const faixa = elemento("div", "pessoa-apresentada-faixa");
  faixa.append(miolo);
  item.append(faixa);

  // **O diagnóstico nativo não some: ele recolhe.** U15 pediu que sinal e
  // detalhes fossem recolhíveis «mantendo acesso ao diagnóstico nativo», e
  // recolher é diferente de tirar.
  //
  // 0.19: ele não expande mais a linha. O «⋯» é um botão do produto que abre a
  // ficha da pessoa (`abrirFichaDaPessoa`): a identidade verificável, o
  // `pessoa.detalhes` do MOD, o volume e a moderação, num modal só — o mesmo
  // da linha nativa, e não um desenho que um terceiro escolhe.
  // O estado fica ao lado da pessoa também aqui: o cartão é do MOD, e
  // MUDO ou TRANSMITINDO é do produto.
  // E o apelido verificável, escrito pelo produto fora do cartão: o MOD pode
  // apresentar a pessoa como quiser, e não pode fazê-la passar por outra.
  const rodape = elemento("div", "pessoa-rodape pessoa-apresentada-estado");
  rodape.append(nomeDaPessoa(pessoa));
  // **`pessoa.identidade`** ao lado do apelido verificável, como na linha
  // nativa: pronome, distintivo, marca de papel.
  if (pessoa.id !== undefined && pessoa.id !== null) {
    rodape.append(...nosDeMod(conteudoDasContribuicoes("pessoa.identidade", String(pessoa.id))));
  }
  rodape.append(estadosDaPessoa(pessoa));
  item.append(rodape);
  const mais = botaoDaFicha(pessoa, "⋯");
  mais.classList.add("pessoa-nativo-resumo");
  item.append(mais);
  return item;
}

/**
 * O conteúdo que um MOD declarou para esta pessoa, já montado.
 *
 * **Um caminho só: o da contribuição.**
 *
 * O `conteudo` da própria contribuição é o contrato que o guia ensina: quem
 * registra `pessoa.cartao/substituir` com uma declaração espera que ela seja
 * desenhada, e nada mais. O caminho de antes, o `SeeleUI.cartoes` das APIs 3 a
 * 5, saiu com elas: este build só executa a 6.
 *
 * O destino atravessa porque a montagem é por destino: uma contribuição sem
 * `alvo` vale para todo mundo, e um nó só percorreria a lista movendo-se de
 * uma linha para a seguinte.
 */
function cartaoDeContribuicao(contribuicao, id) {
  return montarContribuicao(contribuicao, String(id));
}

/**
 * **O nome de uma pessoa no roster**, do produto: o apelido que o retrato dá
 * para a chave da linha. Vira botão quando esta sessão tem algum verbo sobre a
 * pessoa — nenhum elemento novo é desenhado: é o mesmo nome, que passa a
 * responder. O mesmo elemento na linha nativa e no núcleo de uma linha
 * apresentada por um MOD.
 */
function nomeDaPessoa(pessoa, nome = pessoa.nome) {
  // **Texto, e não mais a porta da moderação** (0.19): a linha inteira abre a
  // ficha da pessoa, e é nela que o MODERAR mora, nomeado. Um botão dentro do
  // alvo da linha seria dois gestos diferentes no mesmo nome.
  return elemento("span", "pessoa-nome", nome);
}

/**
 * **O nome que a linha nativa mostra** (0.19): o nome exibido do perfil
 * oficial, quando há um, com o «(você)» de quem usa; sem ele, o apelido de
 * sempre (`pessoa.nome`, que já traz o «(você)»).
 */
function nomeNaLinha(pessoa, oficial) {
  if (oficial === undefined) oficial = typeof perfilOficial === "function" ? perfilOficial(pessoa.id) : null;
  const exibido = oficial?.nome_exibido?.trim() ?? "";
  if (!exibido) return String(pessoa.nome ?? "");
  return pessoa.eu ? `${exibido} (você)` : exibido;
}

/**
 * **As pessoas da lista, pelo id**, com o que a ficha precisa delas: o objeto
 * que a linha desenhou no último quadro. Refeito a cada `desenharPessoas`.
 */
const pessoasDaLista = new Map();

/**
 * O alvo que abre a ficha de uma pessoa. Sem `rotulo`, ele é a linha inteira
 * (esticado por cima dela pela folha); com, um botão visível («⋯»).
 */
function botaoDaFicha(pessoa, rotulo = null, classe = "pessoa-abrir") {
  const botao = elemento("button", classe, rotulo ?? undefined);
  botao.type = "button";
  botao.dataset.fichaPessoa = String(pessoa.id);
  // O nome que a linha mostra, no rótulo: na nativa, o nome exibido
  // (`nomeNaLinha`); no «⋯» da apresentada por um MOD, o apelido verificável
  // que o produto escreve ao lado dele.
  const nome = rotulo === null ? nomeNaLinha(pessoa) : String(pessoa.nome ?? "");
  botao.setAttribute("aria-label", FRASES_DA_FICHA.abrir(nome));
  botao.title = FRASES_DA_FICHA.abrir(nome);
  botao.setAttribute("aria-haspopup", "dialog");
  return botao;
}

/**
 * As pastilhas de estado de uma pessoa — MUDO, TRANSMITINDO, EM ESCUTA, e o
 * ISOLAMENTO TOTAL junto quando for o caso. Uma montagem só, na linha nativa,
 * na apresentada por um MOD e na ficha: o estado é do produto, e fica ao lado
 * da pessoa em todo lugar em que ela aparece.
 */
function estadosDaPessoa(pessoa, classe = "pessoa-estados", tag = "span") {
  const estados = elemento(tag, classe);
  // **Quem não está conectado não está EM ESCUTA** (1.0.1): a ficha de um
  // membro fora do ar diz isso, e mais nada — nenhum estado dele foi medido.
  if (pessoa.fora) {
    const pastilha = elemento("span", "pastilha", FRASES_DA_FICHA.foraDoAr);
    pastilha.dataset.estado = "fora";
    estados.append(pastilha);
    return estados;
  }
  // **Fora da chamada, nada de microfone nem de som** (2.0.7, captura do
  // dono): no grupo «Disponíveis» a linha já diz «Disponível», e o selo
  // laranja «Microfone desligado» ao lado dizia de uma chamada em que a
  // pessoa não está. Na ficha, a palavra do lugar, para ela não ficar sem
  // estado. `emSala` só falta onde a linha não sabe (a apresentada por um
  // MOD de antes), e lá fica o de sempre.
  if (pessoa.emSala === false) {
    if (classe === "ficha-estados") {
      const pastilha = elemento("span", "pastilha", FRASES_DO_ESTADO_DA_PESSOA.disponivel);
      pastilha.dataset.estado = "disponivel";
      estados.append(pastilha);
    }
    return estados;
  }
  // **Capturar não é transmitir** — U15: `speaking` dentro de uma sala é voz
  // indo para quem está lá; fora de sala, só o microfone aberto.
  const estado = pessoa.atField
    ? "Microfone desligado"
    : pessoa.falando
      ? (pessoa.emSala ? "Falando" : "Microfone ligado")
      : "Ouvindo";
  const pastilha = elemento("span", "pastilha", estado);
  pastilha.dataset.estado = pessoa.atField ? "at" : pessoa.falando ? "fala" : "escuta";
  estados.append(pastilha);
  // Segunda pastilha, e não uma troca da primeira: estar surdo e estar
  // transmitindo são dois fatos ao mesmo tempo.
  if (pessoa.isolado) {
    const surdez = elemento("span", "pastilha", "Som desligado");
    surdez.dataset.estado = "surdo";
    estados.append(surdez);
  }
  return estados;
}

/** A ficha aberta: de quem, e o foco de antes, para devolvê-lo. */
let fichaAberta = { id: null, focoAntes: null, conectada: false };

/**
 * **O conteúdo da ficha de uma pessoa** — o mesmo no modal do desktop e na
 * folha do celular. O perfil oficial (capa, foto, nome exibido, apelido#tag,
 * pronomes, status, bio) quando o servidor tem perfis; sem eles, o quadrado de
 * iniciais e o apelido. Depois, o que antes ficava escondido na linha: o
 * volume (só de quem está na sua sala), o MODERAR (só com a permissão), as
 * ações e as seções que um MOD acrescenta à pessoa.
 *
 * O sinal não entra: a pessoa é quem ela é, e a medida da conexão é do
 * rodapé e do cartão da chamada.
 */
function fichaDaPessoa(id) {
  const registro = pessoasDaLista.get(String(id));
  const pessoa = registro?.pessoa ?? pessoaQueNaoEstaConectada(id);
  const temAudio = registro?.temAudio ?? false;
  const nos = [];
  const comPerfis = typeof perfisOficiaisDisponiveis === "function" && perfisOficiaisDisponiveis()
    && typeof conteudoDaFolhaDoPerfil === "function";
  if (!comPerfis) {
    const cabeca = elemento("div", "ficha-identidade");
    const avatar = elemento("span", "pessoa-avatar ficha-avatar", iniciaisDoApelido(String(pessoa.nome ?? "")));
    avatar.setAttribute("aria-hidden", "true");
    vestirAvatar(avatar, pessoa.id);
    // O nome já é o título do modal: ao lado das iniciais vai o estado, e não
    // o nome de novo (o dono viu «ana» duas vezes, uma embaixo da outra).
    cabeca.append(avatar, estadosDaPessoa(pessoa, "ficha-estados", "p"));
    nos.push(cabeca);
    // **A identidade verificável**, o apelido com a tag («teste#4F2A»): a
    // linha da lista mostra um nome só, e é aqui que a chave se confere.
    const verificavel = apelidoComTag(id);
    if (verificavel) nos.unshift(elemento("p", "ficha-apelido", verificavel));
  } else {
    nos.push(...conteudoDaFolhaDoPerfil(id));
    // O estado em palavra, como na linha.
    nos.push(estadosDaPessoa(pessoa, "ficha-estados", "p"));
  }

  // Volume por pessoa (`specs/03-audio.md`): só de quem está na sua sala, que
  // é de quem esta máquina recebe voz.
  if (pessoa.volume !== null && pessoa.volume !== undefined && pessoa.nossaSala && temAudio) {
    const campo = elemento("label", "ficha-volume");
    const valor = volumesLidos.get(pessoa.volume) ?? 100;
    const leitura = elemento("span", "ficha-volume-valor", `${valor}%`);
    const volume = document.createElement("input");
    volume.type = "range";
    volume.className = "volume";
    volume.min = "0";
    volume.max = "200";
    volume.step = "10";
    volume.value = String(valor);
    volume.dataset.pessoa = pessoa.volume;
    volume.setAttribute("aria-label", FRASES_DA_FICHA.volumeDe(String(pessoa.nome ?? "")));
    volume.addEventListener("input", () => { leitura.textContent = `${volume.value}%`; });
    campo.append(elemento("span", "ficha-volume-rotulo", FRASES_DA_FICHA.volume), volume, leitura);
    nos.push(campo);
  }

  // As ações e as seções dos MODs, com o dono escrito pelo produto. **Só de
  // quem está conectado**: nenhum MOD ganhou a lista de membros (D-fio-4), e a
  // ficha de quem está fora do ar não entrega o id dele a uma ação de MOD.
  if (pessoa.id !== undefined && pessoa.id !== null && !pessoa.fora) {
    const acoes = acoesDasContribuicoes("pessoa.acoes", String(pessoa.id), { pessoa: pessoa.id });
    // **Vazia, só no modo de desenvolvedor**: é onde o contorno mostra a quem
    // escreve um MOD que as ações entram aqui. Na linha de antes da 0.19 o
    // rodapé existia sempre; na ficha, sem o modo, uma caixa vazia só somaria
    // um vão ao corpo.
    const desenvolvedor = typeof modoDeDesenvolvedorLigado === "function" && modoDeDesenvolvedorLigado();
    if (acoes.length || desenvolvedor) {
      const caixa = elemento("div", "faixa-de-acoes-de-mod ficha-acoes-de-mod");
      caixa.append(...acoes);
      nos.push(caixa);
    }
    for (const no of conteudoDasContribuicoes("pessoa.detalhes", String(pessoa.id))) {
      // O nó em si, e não o marcador de `noDeMod`: a ficha não passa por
      // `reconciliarALista`, que é quem troca o marcador pelo nó.
      const caixa = elemento("div", "contribuicao-de-mod-caixa");
      caixa.append(no);
      nos.push(elemento("p", "contribuicao-de-mod-origem", no.dataset.mod ?? ""), caixa);
    }
  }

  // MODERAR, com a permissão (`quemPodeSerModerado`), nas duas cascas: o
  // celular modera como o computador (design-celular, 05/12).
  if (pessoa.moderar) {
    const moderar = elemento("button", "botao-fantasma ficha-moderar", FRASES_DA_FICHA.moderar);
    moderar.type = "button";
    moderar.dataset.moderarPessoa = pessoa.moderar;
    moderar.setAttribute("aria-label", FRASES_DA_FICHA.moderarDe(String(pessoa.nome ?? "")));
    moderar.title = `expulsar, banir ou mover ${pessoa.nome}`;
    nos.push(moderar);
  }
  return { pessoa, nos };
}

/**
 * **Quem não está conectado, para a ficha** (1.0.1): um membro FORA DO AR, ou
 * alguém de quem este servidor só guarda o perfil. O nome é o que a linha do
 * FORA DO AR mostra (`grupoForaDoAr`); sem ser membro, o da identidade
 * apresentada. E `fora`, que a ficha lê para dizer FORA DO AR no lugar de um
 * estado que ninguém mediu, e para não oferecer volume, MOD nem moderação.
 */
function pessoaQueNaoEstaConectada(id) {
  const membro = foraDoAr.find((outro) => String(outro.id) === String(id));
  if (membro) return { id: membro.id, nome: String(apelidoApresentado(membro.id, membro.nickname) ?? ""), fora: true };
  const nome = typeof apelidoETagDe === "function" ? apelidoETagDe(id).apelido : String(id);
  return { id, nome, fora: true };
}

/**
 * **Se a pessoa ainda existe neste servidor**: conectada (na lista), membro
 * FORA DO AR, ou com perfil conhecido. É o que mantém a ficha aberta.
 */
function aPessoaExisteAqui(id) {
  if (pessoasDaLista.has(String(id))) return true;
  if (foraDoAr.some((membro) => String(membro.id) === String(id))) return true;
  return typeof perfilOficial === "function" && perfilOficial(id) !== null;
}

/**
 * O apelido com a tag, como o servidor registra a pessoa («teste#4F2A»), ou
 * vazio quando o servidor não disse (um 0.18 sem `IdentidadeApresentada`).
 */
function apelidoComTag(id) {
  const par = identidadesApresentadas?.[String(id)];
  if (!Array.isArray(par) || !par[0]) return "";
  return par[1] ? `${par[0]}#${par[1]}` : String(par[0]);
}

/** Abre a ficha: um modal no desktop, a folha que sobe da borda no celular. */
function abrirFichaDaPessoa(id, origem = document.activeElement) {
  if (id === null || id === undefined) return;
  const { pessoa, nos } = fichaDaPessoa(id);
  const exibido = (typeof perfilOficial === "function" ? perfilOficial(id)?.nome_exibido : "") || String(pessoa.nome ?? "");
  const folha = globalThis.CELULAR?.ajudante?.("folhaDeConteudo") ?? null;
  if (folha) {
    folha({ id: "cel-folha-pessoa", titulo: exibido, conteudo: nos });
    const corpo = document.querySelector("#cel-folha-pessoa");
    if (corpo) {
      ligarAcoesDeApresentacao(corpo);
      // A folha do celular mora fora de `#ficha-pessoa`, e o ouvinte do
      // volume de lá não a ouvia: o deslizante andava e nada chegava ao
      // áudio (bancada do celular, `aba-pessoas`).
      corpo.addEventListener("input", mandarOVolumeDaFicha);
    }
    return;
  }
  const camada = $("ficha-pessoa");
  if (!camada) return;
  if (camada.hidden) fichaAberta.focoAntes = origem;
  fichaAberta.id = String(id);
  fichaAberta.conectada = pessoasDaLista.has(String(id));
  $("ficha-pessoa-titulo").textContent = exibido;
  $("ficha-pessoa-fechar").setAttribute("aria-label", FRASES_DA_FICHA.fecharDe(exibido));
  $("ficha-pessoa-corpo").replaceChildren(...nos);
  camada.hidden = false;
  $("ficha-pessoa-fechar").focus();
}

function fecharFichaDaPessoa({ devolverOFoco = true } = {}) {
  const camada = $("ficha-pessoa");
  if (!camada || camada.hidden) return;
  camada.hidden = true;
  $("ficha-pessoa-corpo").replaceChildren();
  fichaAberta.id = null;
  const antes = fichaAberta.focoAntes;
  fichaAberta.focoAntes = null;
  if (devolverOFoco && antes && document.contains(antes)) antes.focus();
}

/**
 * Quem saiu do servidor com a ficha aberta: ela fecha, em vez de seguir
 * mostrando uma pessoa que não está mais aqui.
 *
 * **«Não está mais aqui» não é «não está conectada»** (1.0.1, relato do dono:
 * a ficha abria e fechava sozinha). A conta era `pessoasDaLista.has`, e esse
 * mapa só tem quem está conectado: num servidor com uma pessoa no ar e catorze
 * membros fora, a ficha de qualquer um deles — aberta pela página de perfis —
 * fechava no redesenho seguinte da lista, meio segundo depois. A ficha fica
 * enquanto a pessoa existir neste servidor (`aPessoaExisteAqui`).
 *
 * **E não fecha com a lista de membros por buscar.** Quem cai some do retrato
 * num quadro, e só entra no FORA DO AR quando `sincronizarForaDoAr` volta: por
 * esse intervalo a pessoa não está em lugar nenhum. A busca que chega redesenha
 * as pessoas, e a conferência roda de novo com a lista de agora.
 *
 * Quem passa de conectado a fora do ar (ou volta) tem a ficha refeita: o
 * estado, o volume e a moderação são de quem está aqui.
 */
function conferirAFichaAberta(snapshot) {
  const id = fichaAberta.id;
  if (id === null) return;
  const conectada = pessoasDaLista.has(id);
  // Uma mensagem antiga ainda tem autor quando ele já não integra a lista.
  const doChat = fichaAberta.focoAntes?.matches?.(".mensagem-autor, .mensagem-avatar");
  if (!conectada && !aPessoaExisteAqui(id) && !doChat) {
    const membrosPorBuscar = buscandoForaDoAr || snapshot.fora_do_ar_revision !== revisaoDoForaDoAr;
    if (!membrosPorBuscar) fecharFichaDaPessoa({ devolverOFoco: false });
    return;
  }
  if (conectada === fichaAberta.conectada) return;
  fichaAberta.conectada = conectada;
  const corpo = $("ficha-pessoa-corpo");
  const focoNoCorpo = corpo.contains(document.activeElement);
  corpo.replaceChildren(...fichaDaPessoa(id).nos);
  if (focoNoCorpo) $("ficha-pessoa-fechar").focus();
}

function linhaNativaDoRoster(pessoa, temAudio, comoDetalhe = false) {
  // `ratio: null` é «ninguém mediu isto», e não zero.
  //
  // Quem está conectado e fora de toda sala não tem sinal medido: não há voz
  // atravessando para medir. Um zero aqui desenharia a barra vermelha do sinal
  // crítico para quem está perfeitamente bem — e o travessão é o que este
  // produto escreve onde não mediu, em toda outra tela.
  const medido = pessoa.ratio !== null && pessoa.ratio !== undefined;

  // `<div>` quando ela é o detalhe recolhido de uma apresentação de MOD: um
  // `<li>` dentro de um `<details>` dentro de outro `<li>` é uma lista que o
  // leitor de tela conta errado.
  const item = elemento(
    comoDetalhe ? "div" : "li",
    pessoa.falando ? "pessoa falando" : "pessoa",
  );
  if (medido) item.dataset.faixa = pessoa.faixa;
  else item.dataset.semMedida = "sim";

  const cabeca = elemento("span", "pessoa-cabeca");
  const identidade = elemento("span", "pessoa-identidade");
  const oficial = typeof perfilOficial === "function" ? perfilOficial(pessoa.id) : null;
  // O quadrado de iniciais do desenho 0.19, antes do nome. Decoração: o nome
  // inteiro está ao lado, e anunciar `AN` antes de `ana` seria ler duas vezes.
  // As iniciais são as do nome que a linha mostra (`nomeNaLinha`).
  if (pessoa.id !== undefined && pessoa.id !== null) {
    const avatar = elemento("span", "pessoa-avatar", iniciaisDoApelido(nomeNaLinha(pessoa, oficial)));
    avatar.setAttribute("aria-hidden", "true");
    vestirAvatar(avatar, pessoa.id);
    identidade.append(avatar);
  }
  // **Um nome só na linha** (0.19, pedido do dono: «dentro do server, tem que
  // tirar o nome teste de baixo»): o nome exibido do perfil oficial, ou o
  // apelido de quem não tem um, com o «(você)» junto. O nome e o apelido são
  // um só desde o editor (`salvarOPerfil`), e a identidade verificável — o
  // apelido com a tag — fica a um toque, no título da ficha da pessoa.
  // A linha que um MOD apresenta é outra regra, e continua: lá o apelido
  // verificável fica fora do cartão (`linhaSubstituida`).
  const nomeDaLinha = nomeDaPessoa(pessoa, nomeNaLinha(pessoa, oficial));
  // O selo do perfil (2.0.2), dentro do nome e logo depois dele: só o glifo,
  // com o nome («Premium», «Premium · Beta tester») no `aria-label` e no
  // `title`. Dentro, e não ao lado: as grades da linha (`fidelidade-2.css`,
  // `celular-sessao.css`) dão lugar a cada filho da identidade, e um filho a
  // mais cairia na coluna do glifo da tela. A palavra inteira fica no cartão.
  const selo = typeof seloDe === "function" ? marcaDoSelo(seloDe(pessoa.id), "icone") : null;
  if (selo) nomeDaLinha.append(selo);
  identidade.append(nomeDaLinha);
  // A situação embaixo do nome, como no protótipo aprovado da 2.0: na chamada,
  // compartilhando a tela, disponível (à vista só no computador,
  // `fidelidade-2.css`). Nunca «falando»: quem fala ganha o contorno da linha,
  // a pedido do dono (0.19).
  if (!comoDetalhe && !pessoa.fora) {
    identidade.append(elemento(
      "span",
      "pessoa-situacao",
      pessoa.compartilhando === "camera" ? "Câmera ligada"
        : pessoa.compartilhando === "monitor" || pessoa.compartilhando === "window" ? "Compartilhando tela"
        : pessoa.compartilhando ? "Ao vivo"
        : pessoa.emSala ? "Na chamada" : "Disponível",
    ));
    if (pessoa.compartilhando && pessoa.compartilhando !== "camera") {
      const tela = glifo("tela");
      tela.classList.add("pessoa-situacao-tela");
      identidade.append(tela);
    }
  }
  // «pronomes · status» também fora do recolhido: o celular desenha a linha em
  // grade e mostra este; o desktop o esconde e mostra o de dentro do recolhido
  // (`perfis.css`), junto do «Ver perfil».
  const linhaDoOficial = linhaDoPerfil(oficial);
  if (linhaDoOficial && !comoDetalhe) identidade.append(elemento("span", "pessoa-perfil-linha-solta", linhaDoOficial));

  // `PERMISSIONS·01`, o subsistema por pessoa, não entra. O protocolo não diz qual
  // atende quem, e um travessão explicado em toda linha do roster é o ruído que
  // o v3 veio tirar desta tela.

  // **O sinal saiu da linha** (0.19, pedido do dono): o número e a barra de
  // cada pessoa eram a medida da conexão dela, desenhada como se fosse quem
  // ela é. A medida fica no rodapé (a nossa) e no cartão da chamada.

  // O cabeçalho fica com a identidade, que é o que U15 pediu como hierarquia.
  // **`pessoa.identidade`** — o MOD acrescenta ou decora a identidade sem
  // assumir o cartão inteiro. Ao lado do nome, dentro do mesmo nó, porque é
  // disso que o ponto fala: pronome, distintivo, cor, marca de papel.
  if (pessoa.id !== undefined && pessoa.id !== null) {
    identidade.append(...nosDeMod(conteudoDasContribuicoes("pessoa.identidade", String(pessoa.id))));
  }
  cabeca.append(identidade);

  // O `ATRASO` por pessoa do comp não entra. `Telemetry` é a **nossa** conexão:
  // `rtt_ms` é um número só, e latência por par não atravessa a fronteira nem é
  // derivável de nada que atravesse (inventário v3 §1.3). O rodapé fica com o
  // que existe.
  const rodape = elemento("span", "pessoa-rodape");
  // A pastilha do comp: MUDO, TRANSMITINDO ou EM ESCUTA, e o ISOLAMENTO TOTAL
  // ao lado (`estadosDaPessoa`). `PLUG EJETADO` não aparece: quem sai some de
  // `voice_room.people`, e a lápide seria estado derivado nesta casca.
  rodape.append(estadosDaPessoa(pessoa));

  // **A linha não expande** (0.19, pedido do dono). O `<details>` do
  // diagnóstico saiu: o sinal não é mais desenhado por pessoa, e o que ele
  // guardava de alcançável — o perfil, o volume, o MODERAR e o que um MOD
  // acrescenta à pessoa (`pessoa.acoes`, `pessoa.detalhes`) — está na ficha
  // da pessoa, que o toque na linha abre (`fichaDaPessoa`).
  item.append(cabeca, rodape);

  // **A capa parada ao fundo da linha** (0.19, §5.3): recortada na área dela, e
  // sempre o quadro parado — numa lista de 250, nenhuma linha anima; o teto de
  // capas animadas fica para a chamada e o operador. Só quem tem capa ganha a
  // camada: as outras linhas não entram na escolha de cada quadro.
  // Sem capa, quem tem perfil ganha a cor dele no mesmo lugar (`aplicarCapa`).
  if (!comoDetalhe && pessoa.id !== undefined && pessoa.id !== null
    && (capaDaPessoa(String(pessoa.id)) || corDoPerfilDe(String(pessoa.id)))) {
    item.dataset.capaSempreParada = "sim";
    // Já nasce com a resposta de `escolherCapasAnimadas` (2.0.9): sem ela, cada
    // desenho tirava o atributo e a escolha o punha de volta.
    item.dataset.capaAnimada = "nao";
    vestirCapa(item, pessoa.id);
  }

  return item;
}

// ------------------------------------------------- a navegação dos MODs

/**
 * As entradas que os MODs registraram, na coluna de navegação.
 *
 * # O achado que ela responde
 *
 * U03: «Não há caminho de MOD para abrir uma experiência ampla, modal próprio
 * ou painel ajustável. Os MODs aparecem todos ao conectar, sem escolha da
 * atividade.»
 *
 * As duas metades importam. A primeira é a superfície, que
 * `mods-superficies.js` resolve. A segunda é esta: antes, os três MODs
 * desenhavam ao conectar porque **não havia o gesto de abrir um**. Uma faixa
 * com três regiões é o produto decidindo, por omissão, que as três atividades
 * estão acontecendo o tempo todo.
 *
 * Uma entrada não ocupa altura nenhuma enquanto ninguém a abre, e é isso que
 * devolve o centro da janela à conversa.
 *
 * # Por que ela é redesenhada inteira
 *
 * Porque ela é pequena — poucas entradas, sem foco preservado dentro delas
 * além do botão — e porque `avisar` já coalesce as mudanças numa por quadro.
 * A reconciliação incremental existe onde há foco e cursor para perder.
 */
function redesenharAsEntradasDeMod() {
  const lista = $("lista-mods-navegacao");
  const cabeca = $("cabeca-mods-navegacao");
  if (!lista || !cabeca) return;

  // Só os acréscimos: uma substituição da navegação é a ordem das listas, e
  // não uma entrada «DOS MODS».
  const inscritas = regiaoAusente("servidor.navegacao") ? [] : contribuicoesDosMods.para("servidor.navegacao")
    .filter(entrada => entrada.modo === "adicionar" && entrada.listarNaBarra !== false);
  const entradas = CASCA.modaisDoServidor?.separarConfiguracoes(inscritas) ?? inscritas;
  const vazia = entradas.length === 0;
  lista.hidden = vazia;
  cabeca.hidden = vazia;
  if (vazia) {
    lista.replaceChildren();
    return;
  }

  repovoar(lista, entradas.map((contribuicao) => {
    const item = elemento("li", null);
    // A mesma classe `linha` dos canais: uma entrada de MOD é navegação, e
    // navegação neste produto se parece com navegação. Um desenho próprio a
    // faria parecer outra coisa — e «outra coisa» é o que ninguém sabe apertar.
    const botao = elemento("button", "linha entrada-de-mod");
    botao.type = "button";
    botao.dataset.acaoDeMod = contribuicao.acaoPrincipal || "abrir";
    botao.dataset.modDaAcao = contribuicao.mod;
    // **O rótulo é do MOD; a origem é do produto.** Uma entrada que diga
    // «Configurações» sem dizer de quem ela é seria indistinguível das do
    // SEELE, e é aí que uma tela de confiança vira falsificável.
    // A peça do canvas `Main` antes do rótulo, como o `#` antes de um canal:
    // decoração, sem nome acessível (o nome é o `aria-label` abaixo).
    const icone = elemento("span", "entrada-de-mod-icone");
    icone.setAttribute("aria-hidden", "true");
    icone.append(glifo("peca"));
    botao.append(
      icone,
      elemento("span", "linha-rotulo", contribuicao.rotulo || contribuicao.mod),
      elemento("span", "entrada-de-mod-origem", contribuicao.mod),
    );
    botao.setAttribute(
      "aria-label",
      `${contribuicao.rotulo || contribuicao.mod} · do mod ${contribuicao.mod}`,
    );
    item.append(botao);
    return item;
  }));
  ligarAcoesDeApresentacao(lista);
}

// ---------------------------------------------------------------- telemetria

/**
 * A célula VÍDEO do rodapé: qual codificador produz a transmissão desta pessoa.
 *
 * O nome vem do motor (`TelaEmCurso::codificador`): «VideoToolbox», o do Media
 * Foundation com o fabricante, ou «OpenH264 (software)», que é a queda. Escrito
 * como texto, nunca como HTML: no Windows é o sistema quem dá o nome.
 *
 * Sem transmissão própria, ou sem nome (a câmera, que a janela codifica; o
 * navegador; antes de o primeiro fluxo abrir), a célula some. E só muta
 * quando muda: o retrato chega duas vezes por segundo.
 */
function desenharOCodificadorDeVideo(minha) {
  const celula = $("tel-video-celula");
  if (!celula) return;
  const nome = typeof minha?.codificador === "string" && minha.codificador.trim() !== "" ? minha.codificador : null;
  if (celula.hidden !== (nome === null)) celula.hidden = nome === null;
  if (nome !== null && $("tel-video").textContent !== nome) medido($("tel-video"), nome);
}

function desenharTelemetria(snapshot) {
  // **Sem o rodapé** (o celular o tira desde a 0.18, `celular-voz.js`), o que
  // não é medida continua: a faixa da queda (`desenharEnlace`) e o aviso ao
  // MOD que contribui para o `status.barra`, que a casca não tem. Antes, o
  // `return` daqui calava os dois no celular: a conexão caía sem a faixa, e o
  // MOD nunca ouvia `regiao-ausente` (bancada do celular, `queda` e
  // `regioes-do-celular`).
  if (!$("tel-rtt")) {
    regiaoAusente("status.barra");
    desenharEnlace(snapshot.link);
    return;
  }
  aplicarARegiao("status.barra", $("telemetria-mods"));
  const tel = snapshot.telemetry;

  medido($("tel-rtt"), `${Math.round(tel.rtt_ms)}ms`);
  medido($("tel-jit"), `${Math.round(tel.jitter_ms)}ms`);
  medido($("tel-loss"), `${(tel.loss_fraction * 100).toFixed(1)}%`);

  // `snapshot.audio_available`, e não `tel.audio_available`: o campo é do
  // `Snapshot` e nunca existiu no `Telemetry`. A comparação antiga lia
  // `undefined === false`, que é sempre falso — a sessão sem áudio imprimia
  // `0k` como se fosse uma medida.
  //
  // **Sem voz, a palavra sai do estado da abertura** (pendência 52): fora de
  // sala o áudio não abre e não falta nada, e o rodapé fica no travessão em
  // vez de acusar a falta que não há. Ver `ABERTURA_DO_AUDIO`.
  medido(
    $("tel-codec"),
    snapshot.audio_available
      ? `${Math.round(tel.bitrate_bps / 1000)}k`
      : (ABERTURA_DO_AUDIO[snapshot.abertura_do_audio]?.rodape ?? SEM_MEDIDA),
  );

  desenharOCodificadorDeVideo(snapshot.minha_transmissao);

  medido($("tel-uptime"), duracao(comecoDaSessao));

  const voice_room = snapshot.voice_rooms.find((c) => c.occupied_by_us);
  medido($("tel-voice_room"), voice_room ? voice_room.name : "Fora das salas de voz");
  // A pílula do começo da barra: em que pé a sessão está. Só reescrita quando
  // muda, como o caminho abaixo.
  const estadoDaBarra = $("tel-estado");
  if (estadoDaBarra) {
    const estado = snapshot.link_state === "Offline" ? "Sem conexão" : voice_room ? "Na sala" : "Conectado";
    if (estadoDaBarra.textContent !== estado) {
      estadoDaBarra.textContent = estado;
      estadoDaBarra.dataset.estado = voice_room ? "sala" : "normal";
    }
  }

  // A média da sala é vizinha do nome dela, e as duas saem do mesmo achado: a
  // sala em que se está e como ela vai são a mesma pergunta em duas metades.
  desenharMedia(voice_room);

  // Escrito uma vez e calado depois. O caminho não muda dentro de uma sessão —
  // a reconexão do núcleo volta ao mesmo endereço —, e reescrever o mesmo texto
  // duas vezes por segundo seria movimento sem informação, que é o que
  // `specs/07-estetica.md` chama de falha de design.
  //
  // Sem nome, nada é escrito e o travessão fica: é a métrica dizendo que não
  // sabe, e não a tela inventando um «DIRETO» que apagaria a distinção que
  // importa.
  const caminho = fraseDeCaminho(snapshot.caminho);
  if (caminho !== null && $("tel-caminho").textContent !== caminho) {
    medido($("tel-caminho"), caminho);
  }

  // O `hidden` também só quando muda: escrito igual, ele é uma mutação no
  // rodapé a cada tique (lote R63).
  const falhaLocal = $("tel-local");
  if (falhaLocal.hidden !== !tel.local_fault) falhaLocal.hidden = !tel.local_fault;
  desenharAparelho(snapshot);

  desenharEnlace(snapshot.link);
}

/** Quantas trocas de aparelho esta tela já anunciou. */
let trocasDeAparelhoVistas = null;
/** Até quando a frase «o áudio mudou de aparelho» fica na tela. */
let ateQuandoAnunciarOAparelho = 0;

/**
 * O que aconteceu com o microfone e o fone desta máquina.
 *
 * Três frases e nenhuma delas inventada pela tela: o núcleo diz em que pé está
 * o aparelho, e aqui isso vira palavra.
 *
 * - `trocando`: o aparelho caiu ou o sistema o trocou, e a voz está sendo
 *   reaberta. Dura o instante da reabertura, e é justamente o instante em que
 *   antes não havia som e não havia explicação.
 * - `perdido`: nenhuma tentativa deu certo e não há áudio agora — e isso está
 *   escrito, em vez de ser silêncio. O núcleo continua olhando devagar, então
 *   um fone religado tira a frase da tela sozinho; escolher um aparelho aqui
 *   é o atalho, não a única saída.
 * - uma troca **que deu certo**: o contador do núcleo anda, e a tela diz por
 *   onde o som está saindo agora. Some sozinha depois de alguns segundos
 *   porque é notícia, não estado.
 *
 * O contador começa valendo o que o primeiro instantâneo trouxer: entrar numa
 * sessão que já reabriu duas vezes não é uma troca que aconteceu agora.
 */
function desenharAparelho(snapshot) {
  const alvo = $("tel-aparelho");
  const trocas = snapshot.trocas_de_aparelho ?? 0;
  if (trocasDeAparelhoVistas === null) trocasDeAparelhoVistas = trocas;
  // O contador é da **voz**, e uma voz nova começa do zero: sair de uma sessão
  // que trocou de aparelho duas vezes e entrar noutra deixaria a conta desta
  // tela acima da do núcleo, e a próxima troca de verdade nunca seria contada.
  if (trocas < trocasDeAparelhoVistas) trocasDeAparelhoVistas = trocas;
  if (trocas > trocasDeAparelhoVistas) {
    trocasDeAparelhoVistas = trocas;
    ateQuandoAnunciarOAparelho = Date.now() + 8000;
  }

  if (snapshot.aparelho === "trocando") {
    alvo.hidden = false;
    escreverOTexto(alvo, "Trocando o dispositivo de áudio…");
    return;
  }
  if (snapshot.aparelho === "perdido") {
    alvo.hidden = false;
    escreverOTexto(alvo, "Nenhum dispositivo de áudio encontrado");
    return;
  }
  if (Date.now() < ateQuandoAnunciarOAparelho) {
    const nome = snapshot.playback?.name ?? snapshot.capture?.name;
    alvo.hidden = false;
    escreverOTexto(alvo, nome ? `O som agora sai em ${nome}` : "O dispositivo de áudio mudou");
    return;
  }
  if (!alvo.hidden) alvo.hidden = true;
}

/** `HH:MM:SS` desde um instante local, ou o travessão antes de haver um. */
function duracao(desde) {
  if (desde === null) return SEM_MEDIDA;
  const total = Math.max(0, Math.floor((Date.now() - desde) / 1000));
  const horas = String(Math.floor(total / 3600)).padStart(2, "0");
  const minutos = String(Math.floor((total % 3600) / 60)).padStart(2, "0");
  const segundos = String(total % 60).padStart(2, "0");
  return `${horas}:${minutos}:${segundos}`;
}

function desenharAviso(snapshot) {
  const banner = $("banner");
  // O segundo botão da caixa, antes de qualquer coisa: ele nasce desabilitado
  // na marcação porque antes do primeiro quadro esta janela não sabe que
  // permissões tem, e é aqui que o snapshot o liga ou o deixa apagado com o
  // motivo no `title`. Fora do `if` de propósito — o estado dele tem que estar
  // certo no instante em que a caixa aparecer, e não no quadro seguinte.
  atualizarPortaDoAlerta(snapshot);
  // **Ser chamado não abre a caixa de ALERTA.** A caixa é modal, cobre a
  // conversa com um véu e oferece MODERAR UMA PESSOA: é de um problema, e uma
  // menção não é um. Quem foi chamado já é avisado de três jeitos que dizem
  // onde: o som de mensagem, a mensagem destacada com «chamou você», e o
  // «@ N» ao lado do canal (`marcaDeNaoLidas`). A caixa só dizia «VOCÊ FOI
  // CHAMADO», sem o canal, e pedia um clique para sair da frente.
  if (!snapshot.notice || snapshot.notice.reason === "Mentioned") {
    porOEscondido(banner, true);
    return;
  }
  const aviso = snapshot.notice;
  banner.hidden = false;
  banner.dataset.severidade = aviso.severity;
  // **O motivo pode chegar como objeto**, quando ele carrega números: a regra
  // dos motivos enumerados é que a frase é daqui e os valores são do fio (ADR
  // 0012), e é este `nomeDoAviso` que separa as duas coisas.
  $("banner-texto").textContent = fraseDoAvisoDaTroca(aviso, snapshot);
}

/**
 * A frase de um aviso, com os números que ele carrega.
 *
 * Um motivo enumerado pode ser um texto — `"PermissionDenied"` — ou um objeto de
 * uma chave, quando ele leva valores: `{ RetencaoApagouHistorico: { apagadas } }`.
 * Esta função é a fronteira entre as duas formas, e ela existe porque a linha que
 * a chamava fazia `AVISOS[aviso.reason]` direto — o que dá `undefined` para todo
 * motivo com campo, e a tela escrevia «AVISO» sem dizer nada.
 */
function fraseDoAviso(motivo) {
  if (typeof motivo === "string") return AVISOS[motivo] ?? null;
  if (!motivo || typeof motivo !== "object") return null;
  const [nome] = Object.keys(motivo);
  const frase = AVISOS[nome];
  if (!frase) return null;
  // A retenção diz quantas. O número vem do fio; a frase é daqui.
  if (nome === "RetencaoApagouHistorico") {
    const quantas = Number(motivo[nome]?.apagadas ?? 0);
    return `${frase} — ${quantas} ${quantas === 1 ? "mensagem" : "mensagens"}`;
  }
  // A sala além da subida de quem hospeda diz os dois números (ADR 0038):
  // «a sala está grande» não é acionável, e «pede 6.480 kbps, e a internet do
  // servidor envia cerca de 4.000 kbps» é. «Cerca de» porque a subida é uma
  // estimativa do servidor. Os números vêm do fio; a frase, o risco e a saída
  // são daqui. Sem eles, a frase vai sozinha, e não com um buraco no meio.
  if (nome === "VoiceRoomOverHostUplink") {
    // Os dois lado a lado nunca saem iguais quando não são (M-6): ver
    // `doisEmKbps`.
    const [precisa, medido] = doisEmKbps(motivo[nome]?.precisa_bps, motivo[nome]?.medido_bps);
    const numeros =
      precisa && medido
        ? ` Com todos falando juntos, ela pede ${precisa}, e a internet do servidor ` +
          `envia cerca de ${medido}.`
        : "";
    return (
      `${frase}.${numeros} Ninguém foi barrado, mas a voz pode falhar para todos: ` +
      "com menos gente falando junto, ou numa internet mais rápida, ela melhora."
    );
  }
  // O que se pediu, por que não deu e o que fazer: ver `fraseDoPedidoRecusado`.
  if (nome === "PedidoRecusado") {
    return fraseDoPedidoRecusado(motivo[nome]?.pedido, motivo[nome]?.causa);
  }
  return frase;
}

/**
 * A faixa da queda, desenhada sobre a sessão.
 *
 * `specs/07-estetica.md` proíbe fechar ou trocar de tela quando a conexão cai:
 * esmaece, conta, e deixa o histórico legível. Por isso isto só acende uma faixa
 * e uma classe no corpo — nada some.
 *
 * Os identificadores dizem `bateria` porque o estado se chama
 * `Link::InternalBattery` no fio, e o nome de classe seguindo o do protocolo é o
 * que permite achar um a partir do outro. O que a pessoa lê é outra coisa, e a
 * razão está no `index.html`.
 */
function desenharEnlace(link) {
  const faixa = $("bateria");
  if (!link || link === "Online") {
    porOEscondido(faixa, true);
    porAClasse(document.body, "na-bateria", false);
    return;
  }

  const bateria = link.InternalBattery;
  if (!bateria) return;

  const restam = Math.max(0, bateria.remaining_seconds);
  const minutos = String(Math.floor(restam / 60)).padStart(2, "0");
  const segundos = String(restam % 60).padStart(2, "0");
  // Visível primeiro, escrita depois — a mesma ordem da faixa de veredito, e
  // pela mesma razão: um `role="status"` escondido no instante em que o texto
  // muda não anuncia nada.
  faixa.hidden = false;
  $("bateria-conta").textContent = `${minutos}:${segundos}`;
  // As tentativas listadas, que a spec pede por nome. Zero ainda é informação:
  // quer dizer que a primeira está em curso.
  $("bateria-tentativas").textContent =
    bateria.attempts === 0 ? "Reconectando…" : `${bateria.attempts} tentativas`;
  document.body.classList.add("na-bateria");
}

// --------------------------------------------------------------------- ações

/**
 * O rascunho de cada canal, por id.
 *
 * # Por que ele existe
 *
 * Porque trocar de canal apagava o que estava escrito, e porque a falha de um
 * envio anterior **sobrescrevia** o rascunho novo: o caminho antigo devolvia o
 * corpo ao campo com `campo.value = corpo`, então escrever algo enquanto o
 * primeiro envio ainda esperava e ver o primeiro falhar trocava o novo pelo
 * velho. Reproduzido na revisão da v15 (R05).
 *
 * Só em memória, por sessão. Persistir rascunho é uma decisão sobre onde gravar
 * o que alguém escreveu e ainda não mandou, e ela não foi tomada.
 *
 * **Por sessão quer dizer que ele acaba com ela** (F1-vazamento). A chave é o
 * número do canal, que o servidor dá, e o canal 1 de um servidor não é o de
 * outro: sem esquecer, o rascunho de um servidor aparecia no campo do seguinte.
 * `esquecerOEstadoDaSessao` o esvazia nas duas saídas — inclusive no RECONECTAR
 * da tela de fim, que abre uma sessão nova. A reconexão automática da bateria
 * interna é a mesma sessão, e não perde nada.
 */
const rascunhos = new Map();

/** Guarda o que está escrito no campo, para o canal aberto. */
function guardarRascunho() {
  if (linhaAberta === null) return;
  // Editando, o campo traz o corpo de uma mensagem que já existe, e não o
  // rascunho do canal: o rascunho é o que estava escrito antes (`modoDeCompor`),
  // e é ele que volta quando a edição acaba.
  if (modoDeCompor?.tipo === "editar") return;
  const campo = $("campo-mensagem");
  if (campo.value === "") rascunhos.delete(linhaAberta);
  else rascunhos.set(linhaAberta, campo.value);
}

/** Põe no campo o rascunho do canal aberto, ou o esvazia. */
function restaurarRascunho() {
  const campo = $("campo-mensagem");
  campo.value = linhaAberta === null ? "" : (rascunhos.get(linhaAberta) ?? "");
  cresceOCampo();
  medirOCorpo();
}

/**
 * O teto do corpo em **bytes**, vindo do Rust. `null` até chegar.
 *
 * O campo tinha `maxlength="4000"`, que conta unidades de texto, e o contrato
 * limita 4.096 **bytes**: 3.000 letras `á` cabiam no campo e ocupavam 6.000
 * bytes. O que acontecia então não era uma recusa — o quadro falhava ao ser
 * codificado e a **sessão inteira caía**, sem uma palavra na tela.
 */
let limiteDaMensagem = null;

invoke("limite_da_mensagem")
  .then((limite) => {
    limiteDaMensagem = limite;
    medirOCorpo();
  })
  .catch((falha) => console.warn("limite da mensagem:", falha));

/**
 * Acende o aviso de tamanho **antes** de a pessoa tentar mandar.
 *
 * Contado em bytes, que é a unidade do contrato. Enquanto o limite não chegou do
 * Rust nada é dito: avisar a partir de um palpite seria pior que não avisar.
 */
function medirOCorpo() {
  const campo = $("campo-mensagem");
  const aviso = $("campo-mensagem-tamanho");
  if (!aviso) return;
  if (limiteDaMensagem === null) {
    aviso.hidden = true;
    return;
  }
  const bytes = bytesDe(campo.value.trim());
  const passou = bytes > limiteDaMensagem;
  aviso.hidden = !passou;
  if (passou) {
    // Sem o número (0.19, pedido do dono: «não exiba limite»). O aviso só
    // aparece quando o texto passou, porque sem ele a recusa viria sem razão.
    aviso.textContent = "Mensagem longa demais. Corte o texto para enviar.";
  }
  // O botão continua clicável de propósito: a recusa aparece junto da mensagem,
  // com o número, em vez de um botão morto que não diz por que não funciona.
  campo.dataset.grande = passou ? "sim" : "nao";
}

async function enviar(evento) {
  evento.preventDefault();
  const campo = $("campo-mensagem");
  const corpo = campo.value.trim();
  if (linhaAberta === null) return;

  // **Editando, o ENVIAR salva a edição** (a mesa de texto da 1.0), e nada
  // novo é publicado. Antes do anexo e antes do «vazio não manda»: um corpo
  // vazio aqui é uma edição que o core recusa com frase (`MensagemVazia`), e
  // não um Enter que não faz nada.
  if (modoDeCompor?.tipo === "editar") {
    await salvarAEdicao(corpo);
    return;
  }
  // A mensagem a que esta responde, lida antes de qualquer espera: o modo sai
  // junto com o texto, e a resposta é desta mensagem, e não da seguinte.
  const citada = modoDeCompor?.tipo === "responder" ? modoDeCompor.id : null;

  // Com arquivo escolhido, o caminho é outro: o corpo viaja **junto** com o
  // arquivo, num fluxo só deles, e a mensagem só aparece na Linha quando os
  // bytes chegam inteiros. Um `send_message` separado publicaria o texto
  // primeiro e deixaria a foto aparecendo minutos depois, sem nada dizendo que
  // as duas coisas eram uma.
  if (anexoPendente) {
    campo.value = "";
    rascunhos.delete(linhaAberta);
    cresceOCampo();
    medirOCorpo();
    // O fluxo do arquivo ainda não leva a citação: a faixa do modo já disse
    // isso enquanto os dois estavam à vista (`desenharOModoDeCompor`).
    largarOModoDeCompor();
    await subirAnexo(corpo);
    return;
  }
  if (!corpo) return;

  // **O campo esvazia porque a mensagem passou a existir noutro lugar.**
  //
  // Ele esvaziava antes de qualquer resposta, e a mensagem não existia em lugar
  // nenhum: o `invoke` confirmava apenas o enfileiramento local, e uma queda
  // entre o clique e o commit fazia o texto desaparecer. Agora o Rust anota a
  // mensagem como pendente **antes** de ela sair, com uma chave própria, e a
  // conversa a desenha como «enviando» — então esvaziar o campo não perde nada,
  // e o campo continua esvaziando na hora, que é o que uma rede ruim precisa.
  campo.value = "";
  rascunhos.delete(linhaAberta);
  cresceOCampo();
  medirOCorpo();
  largarOModoDeCompor();
  fecharAsMencoes();
  try {
    // `repliesTo` só quando há a quem responder: sem a chave, é a mensagem de
    // sempre, nas duas pontes. Dois `invoke` com o objeto escrito em cada um,
    // e não um objeto montado antes: é pelo literal que o guarda dos
    // argumentos (`todo_argumento_que_o_frontend_manda_existe_no_comando`)
    // confere que `repliesTo` é o nome que o comando procura.
    if (citada === null) await invoke("send_message", { channel: linhaAberta, body: corpo });
    else await invoke("send_message", { channel: linhaAberta, body: corpo, repliesTo: citada });
  } catch (falha) {
    // **O rascunho não é sobrescrito.** Este `catch` devolvia `campo.value =
    // corpo`, e era ele que trocava o que a pessoa estava escrevendo agora pelo
    // texto de um envio anterior que falhou. A mensagem já está na conversa como
    // pendente; a recusa aparece nela, ao lado dela, com o botão de tentar de
    // novo — e é lá que se decide o que fazer com ela.
    console.warn("send_message:", falha);
  }
  // A pendente acabou de nascer: redesenhar agora é o que a põe na tela sem
  // esperar o próximo tique.
  await atualizar();
}

/**
 * Tenta de novo, ou desiste, de uma mensagem que não foi gravada.
 *
 * Ouvinte único na lista, como o dos links: a conversa é redesenhada inteira
 * quando muda, e um ouvinte por botão seria um ouvinte jogado fora a cada
 * desenho.
 */
async function agirNaPendente(evento) {
  const botao = evento.target.closest?.("[data-pendente]");
  if (!botao) return;
  evento.preventDefault();
  const chave = botao.dataset.pendente;
  try {
    if (botao.dataset.acao === "descartar") {
      // O texto volta ao compositor: desistir de mandar não pode querer dizer
      // perder o que se escreveu.
      const corpo = await invoke("descartar_mensagem", { clientMessageId: chave });
      if (typeof corpo === "string" && corpo !== "") {
        const campo = $("campo-mensagem");
        campo.value = campo.value === "" ? corpo : `${campo.value}\n${corpo}`;
        guardarRascunho();
        cresceOCampo();
        medirOCorpo();
        campo.focus();
      }
    } else {
      await invoke("reenviar_mensagem", { clientMessageId: chave });
    }
  } catch (falha) {
    console.warn("pendente:", falha);
  }
  await atualizar();
}

// ------------------------------------------- responder e editar (a 1.0)
//
// O compositor tem dois modos além de escrever uma mensagem nova, e os dois
// moram numa faixa acima do campo (`#compor-modo`): **respondendo** a uma
// mensagem, e **editando** uma mensagem própria. A faixa diz qual, a quem, e
// como sair — o botão dela e o Esc.
//
// Um modo por vez, e ele é do canal aberto: trocar de canal, sair do servidor
// ou trocar de sessão o larga (`largarOModoDeCompor`), e uma edição largada
// devolve ao campo o rascunho que estava nele antes.

/**
 * O que o compositor está fazendo além de escrever uma mensagem nova, ou
 * `null`: `{ tipo: "responder" | "editar", id, quem, resumo, antes }`.
 *
 * `id` é o da mensagem respondida ou editada; `antes` é o rascunho que estava
 * no campo quando a edição começou, para voltar a ele.
 */
let modoDeCompor = null;

/** O nome acessível do ENVIAR fora da edição, lido da marcação uma vez. */
const ROTULO_DO_ENVIAR = $("botao-enviar").getAttribute("aria-label") ?? "";

/**
 * Desenha a faixa do modo, ou a esconde. `erro` é a frase de uma edição que
 * não saiu, e fica na faixa até a pessoa tentar de novo ou cancelar.
 */
function desenharOModoDeCompor(erro = null) {
  const faixa = $("compor-modo");
  const aviso = $("compor-modo-erro");
  aviso.hidden = !erro;
  aviso.textContent = erro ?? "";
  const enviar = $("botao-enviar");
  if (!modoDeCompor) {
    faixa.hidden = true;
    delete faixa.dataset.modo;
    enviar.setAttribute("aria-label", ROTULO_DO_ENVIAR);
    return;
  }
  const editando = modoDeCompor.tipo === "editar";
  faixa.hidden = false;
  faixa.dataset.modo = modoDeCompor.tipo;
  $("compor-modo-frase").textContent = editando
    ? FRASES_DA_CONVERSA.editando
    : FRASES_DA_CONVERSA.respondendoA(modoDeCompor.quem);
  // O começo do que a mensagem dizia, para a pessoa conferir que é aquela. Com
  // um arquivo escolhido numa resposta, o lugar diz o que o envio não leva.
  $("compor-modo-citacao").textContent =
    !editando && anexoPendente ? FRASES_DA_CONVERSA.arquivoSemCitacao : modoDeCompor.resumo;
  const cancelar = $("compor-modo-cancelar");
  cancelar.textContent = FRASES_DA_CONVERSA.cancelar;
  cancelar.title = editando ? FRASES_DA_CONVERSA.cancelarEdicao : FRASES_DA_CONVERSA.cancelarResposta;
  cancelar.setAttribute("aria-label", cancelar.title);
  enviar.setAttribute("aria-label", editando ? FRASES_DA_CONVERSA.salvarEdicao : ROTULO_DO_ENVIAR);
}

/**
 * Sai do modo, sem anunciar nada: é o caminho de quem troca de canal, de
 * sessão ou de servidor, e de quem acabou de enviar. Uma edição devolve ao
 * campo o rascunho que estava nele.
 */
function largarOModoDeCompor() {
  if (!modoDeCompor) return;
  const era = modoDeCompor;
  modoDeCompor = null;
  if (era.tipo === "editar") {
    const campo = $("campo-mensagem");
    campo.value = era.antes ?? "";
    cresceOCampo();
    medirOCorpo();
  }
  desenharOModoDeCompor();
}

/** Cancela o modo a pedido da pessoa (o botão da faixa, ou o Esc), e diz. */
function cancelarOModoDeCompor() {
  if (!modoDeCompor) return;
  const editando = modoDeCompor.tipo === "editar";
  largarOModoDeCompor();
  anunciar(editando ? FRASES_DA_CONVERSA.edicaoCancelada : FRASES_DA_CONVERSA.respostaCancelada);
  $("campo-mensagem").focus();
}

/** Passa a responder a esta mensagem. O que estava escrito fica no campo. */
function responderA(mensagem) {
  if (!mensagemGravada(mensagem) || linhaAberta === null) return;
  largarOModoDeCompor();
  const quem = apelidoApresentado(mensagem.author, mensagem.author_nickname);
  modoDeCompor = { tipo: "responder", id: mensagem.id, quem, resumo: resumoDoCorpo(mensagem), antes: null };
  desenharOModoDeCompor();
  anunciar(FRASES_DA_CONVERSA.anuncioDeResposta(quem));
  $("campo-mensagem").focus();
}

/**
 * Passa a editar esta mensagem: o corpo dela vai para o campo, e o que estava
 * escrito ali fica guardado para voltar.
 */
function editarA(mensagem) {
  if (!podeEditarMensagem(mensagem) || linhaAberta === null) return;
  largarOModoDeCompor();
  const campo = $("campo-mensagem");
  modoDeCompor = {
    tipo: "editar",
    id: mensagem.id,
    quem: null,
    resumo: resumoDoCorpo(mensagem),
    antes: campo.value,
  };
  campo.value = mensagem.body ?? "";
  cresceOCampo();
  medirOCorpo();
  fecharAsMencoes();
  desenharOModoDeCompor();
  anunciar(FRASES_DA_CONVERSA.anuncioDeEdicao);
  campo.focus();
  campo.setSelectionRange(campo.value.length, campo.value.length);
}

/** A mensagem carregada com este `id`, ou `undefined`. */
function mensagemDeId(id) {
  return mensagens.find((mensagem) => mensagem.id === Number(id));
}

/**
 * Edita a última mensagem própria do canal aberto (a seta para cima no campo
 * vazio). Devolve se havia o que editar.
 */
function editarAUltimaPropria() {
  const ultima = mensagens.findLast((mensagem) => podeEditarMensagem(mensagem));
  if (!ultima) return false;
  editarA(ultima);
  return true;
}

/**
 * Manda a edição. **A falha fica à vista, com o texto no campo**: o core
 * recusa o corpo vazio e o grande demais antes de qualquer coisa sair, e um
 * servidor antigo não conhece o verbo — cada um com a frase dele, na faixa.
 * Quando sai, a confirmação é a mensagem mudar na conversa, com «editada».
 */
async function salvarAEdicao(corpo) {
  const modo = modoDeCompor;
  if (!modo || modo.tipo !== "editar") return;
  // Nada mudou: não há o que pedir ao servidor, e a mensagem não ganha a
  // marca de editada por um Enter.
  if (corpo !== "" && corpo === String(mensagemDeId(modo.id)?.body ?? "").trim()) {
    cancelarOModoDeCompor();
    return;
  }
  try {
    await invoke("editar_mensagem", { message: modo.id, body: corpo });
  } catch (falha) {
    // Outra coisa pode ter tirado o modo durante a espera (a troca de canal).
    if (modoDeCompor !== modo) return;
    const frase = FRASES_DA_CONVERSA.edicaoNaoSaiu(fraseDeErro(falha));
    desenharOModoDeCompor(frase);
    $("campo-mensagem").focus();
    return;
  }
  if (modoDeCompor === modo) largarOModoDeCompor();
  $("campo-mensagem").focus();
  await atualizar();
}

/**
 * Confere o modo contra a conversa que acabou de ser lida: a mensagem que se
 * editava, ou a que se respondia, pode ter saído dela (removida por quem
 * modera, ou pela retenção). Calar seria deixar a pessoa escrevendo uma
 * edição sem alvo, ou uma resposta que o servidor recusaria sem dizer por quê.
 */
function conferirOModoDeCompor() {
  if (!modoDeCompor || mensagemDeId(modoDeCompor.id)) return;
  const editando = modoDeCompor.tipo === "editar";
  largarOModoDeCompor();
  anunciar(editando ? FRASES_DA_CONVERSA.editadaSumiu : FRASES_DA_CONVERSA.citadaSumiu);
  const aviso = $("compor-modo-erro");
  $("compor-modo").hidden = false;
  $("compor-modo").dataset.modo = "aviso";
  $("compor-modo-frase").textContent = "";
  $("compor-modo-citacao").textContent = "";
  $("compor-modo-cancelar").textContent = FRASES_DA_CONVERSA.entendi;
  $("compor-modo-cancelar").removeAttribute("title");
  $("compor-modo-cancelar").removeAttribute("aria-label");
  aviso.hidden = false;
  aviso.textContent = editando ? FRASES_DA_CONVERSA.editadaSumiu : FRASES_DA_CONVERSA.citadaSumiu;
}

// ------------------------------------------------- chamar alguém com `@`
//
// Ao digitar `@`, a lista das pessoas deste servidor aparece acima do campo,
// filtrada pelo que se escreve depois dele. O que ela insere é `@apelido`, e
// `@apelido#MARCA` quando há duas pessoas com o mesmo apelido — a regra de
// quem é chamado por quê está em `seele-sessao/src/mencao.rs`, e é o core que
// a aplica do outro lado (`mentions_me`); aqui só se escreve o texto.

/** Quantas pessoas a lista mostra de uma vez. */
const TETO_DE_MENCOES = 8;

/**
 * A lista aberta, ou `null`: `{ arroba, pessoas, escolhida }`. `arroba` é a
 * posição do `@` no campo; `escolhida` é o índice da opção acesa.
 */
let mencoesAbertas = null;

/** A posição do `@` cuja lista a pessoa fechou com Esc, para não reabrir nele. */
let mencaoDispensada = null;

/**
 * O apelido pelo qual uma pessoa é chamada, e a marca dela: a base da
 * identidade apresentada, que é o nome que a tela mostra. Sem ela (um servidor
 * de antes do 11), o apelido interno, partido em `base#MARCA` quando tem essa
 * forma — a mesma leitura de `Room::apelido_mencionavel`.
 */
function nomeParaChamar(id, legado) {
  const par = identidadesApresentadas?.[String(id)];
  if (Array.isArray(par) && par[0]) return { base: String(par[0]), marca: par[1] ? String(par[1]) : "" };
  const texto = String(legado ?? "");
  const corte = texto.lastIndexOf("#");
  if (corte > 0 && /^[0-9A-Z]{4}$/.test(texto.slice(corte + 1))) {
    return { base: texto.slice(0, corte), marca: texto.slice(corte + 1) };
  }
  return { base: texto, marca: "" };
}

/**
 * As pessoas deste servidor que casam com `termo`, como a lista as mostra.
 *
 * Quem está aqui primeiro, depois o FORA DO AR; dentro de cada grupo, quem
 * começa pelo termo antes de quem só o contém. `texto` é o que entra no campo:
 * a base, e a marca junto quando outra pessoa do servidor tem a mesma base
 * (sem diferenciar maiúsculas, como a regra compara). Nunca a própria pessoa:
 * escrever o próprio nome não chama ninguém.
 */
function pessoasParaChamar(termo) {
  const todas = [];
  const vistas = new Set();
  const juntar = (id, legado, fora) => {
    if (vistas.has(id)) return;
    vistas.add(id);
    const { base, marca } = nomeParaChamar(id, legado);
    if (base.trim()) todas.push({ id, base, marca, fora });
  };
  for (const pessoa of desenhado?.presentes ?? []) {
    if (!pessoa.is_self) juntar(pessoa.id, pessoa.nickname, false);
  }
  for (const membro of foraDoAr) {
    if (membro.id !== desenhado?.me) juntar(membro.id, membro.nickname, true);
  }
  const quantasCom = new Map();
  for (const pessoa of todas) {
    const chave = pessoa.base.toLocaleLowerCase();
    quantasCom.set(chave, (quantasCom.get(chave) ?? 0) + 1);
  }
  const procurado = termo.toLocaleLowerCase();
  const posto = (pessoa) => {
    const onde = pessoa.base.toLocaleLowerCase().indexOf(procurado);
    return onde < 0 ? -1 : (pessoa.fora ? 2 : 0) + (onde === 0 ? 0 : 1);
  };
  return todas
    .map((pessoa) => ({ pessoa, posto: posto(pessoa) }))
    .filter((par) => par.posto >= 0)
    .sort((a, b) => a.posto - b.posto || a.pessoa.base.localeCompare(b.pessoa.base))
    .slice(0, TETO_DE_MENCOES)
    .map(({ pessoa }) => ({
      ...pessoa,
      texto: pessoa.marca && quantasCom.get(pessoa.base.toLocaleLowerCase()) > 1
        ? `${pessoa.base}#${pessoa.marca}`
        : pessoa.base,
    }));
}

/**
 * O `@` que a pessoa está escrevendo agora, ou `null`: `{ arroba, termo }`.
 *
 * O `@` vale no começo do texto ou depois de algo que não é letra, número nem
 * `_` (a regra 1 de `mencao.rs`: em `x@ana.com` não é menção), e o termo vai
 * dele até o cursor, numa fileira só. Um apelido pode ter espaço, então o
 * espaço não fecha o termo: quem fecha é não haver ninguém que case.
 */
function mencaoEmCurso(campo) {
  const cursor = campo.selectionStart;
  if (cursor !== campo.selectionEnd) return null;
  const antes = campo.value.slice(0, cursor);
  const arroba = antes.lastIndexOf("@");
  if (arroba < 0) return null;
  const anterior = [...antes.slice(0, arroba)].at(-1);
  if (anterior !== undefined && /[\p{L}\p{N}_]/u.test(anterior)) return null;
  const termo = antes.slice(arroba + 1);
  if (termo.length > 32 || termo.includes("\n")) return null;
  return { arroba, termo };
}

/** Fecha a lista, se estava aberta. */
function fecharAsMencoes() {
  mencoesAbertas = null;
  const lista = $("mencoes-lista");
  lista.hidden = true;
  lista.replaceChildren();
  $("campo-mensagem").removeAttribute("aria-activedescendant");
}

/** Abre, atualiza ou fecha a lista conforme o que está escrito até o cursor. */
function atualizarAsMencoes() {
  const campo = $("campo-mensagem");
  const curso = mencaoEmCurso(campo);
  if (!curso) {
    mencaoDispensada = null;
    fecharAsMencoes();
    return;
  }
  if (mencaoDispensada === curso.arroba) return;
  mencaoDispensada = null;
  const pessoas = pessoasParaChamar(curso.termo);
  // Ninguém casa. Com um termo de uma palavra só, a lista diz isso; com
  // espaço, a pessoa já está escrevendo a frase, e a lista sai da frente.
  if (pessoas.length === 0 && (curso.termo === "" || /\s/.test(curso.termo))) {
    fecharAsMencoes();
    return;
  }
  const antes = mencoesAbertas;
  const mesma = antes && antes.arroba === curso.arroba ? antes.pessoas[antes.escolhida]?.id : undefined;
  const escolhida = Math.max(0, pessoas.findIndex((pessoa) => pessoa.id === mesma));
  mencoesAbertas = { arroba: curso.arroba, pessoas, escolhida };
  desenharAsMencoes();
}

/** Escreve a lista: uma opção por pessoa, ou a frase de que ninguém casa. */
function desenharAsMencoes() {
  const lista = $("mencoes-lista");
  const campo = $("campo-mensagem");
  const { pessoas, escolhida } = mencoesAbertas;
  lista.setAttribute("aria-label", FRASES_DA_CONVERSA.pessoasParaChamar);
  if (pessoas.length === 0) {
    const vazio = elemento("li", "mencoes-vazio", FRASES_DA_CONVERSA.ninguemComEsseNome);
    vazio.setAttribute("role", "option");
    vazio.setAttribute("aria-disabled", "true");
    vazio.setAttribute("aria-selected", "false");
    lista.replaceChildren(vazio);
    lista.hidden = false;
    campo.removeAttribute("aria-activedescendant");
    return;
  }
  lista.replaceChildren(...pessoas.map((pessoa, indice) => {
    const opcao = elemento("li", indice === escolhida ? "mencoes-opcao escolhida" : "mencoes-opcao");
    opcao.id = `mencao-${indice}`;
    opcao.setAttribute("role", "option");
    opcao.setAttribute("aria-selected", indice === escolhida ? "true" : "false");
    opcao.dataset.mencao = String(indice);
    opcao.append(elemento("span", "mencoes-nome", `@${pessoa.texto}`));
    // O nome exibido do perfil, quando é outro: é por ele que a pessoa é
    // reconhecida na lista ao lado, e é pelo apelido que ela é chamada.
    const exibido = typeof perfilOficial === "function" ? perfilOficial(pessoa.id)?.nome_exibido?.trim() : "";
    if (exibido && exibido !== pessoa.base) opcao.append(elemento("span", "mencoes-exibido", exibido));
    if (pessoa.fora) opcao.append(elemento("span", "mencoes-fora", FRASES_DA_CONVERSA.foraDoAr));
    return opcao;
  }));
  lista.hidden = false;
  campo.setAttribute("aria-activedescendant", `mencao-${escolhida}`);
  lista.children[escolhida]?.scrollIntoView({ block: "nearest" });
}

/** Põe no campo a pessoa escolhida, no lugar do que se escrevia desde o `@`. */
function escolherAMencao(indice) {
  const aberta = mencoesAbertas;
  const pessoa = aberta?.pessoas[indice];
  if (!pessoa) return;
  const campo = $("campo-mensagem");
  // Um espaço depois: é o que fecha o apelido para a regra, e é o que a
  // pessoa digitaria a seguir.
  campo.setRangeText(`@${pessoa.texto} `, aberta.arroba, campo.selectionStart, "end");
  fecharAsMencoes();
  cresceOCampo();
  guardarRascunho();
  medirOCorpo();
  campo.focus();
}

/**
 * As teclas da lista, com ela aberta. Devolve se a tecla era dela — e aí o
 * Enter não envia, e o Esc não fecha mais nada.
 */
function teclaNasMencoes(evento) {
  const aberta = mencoesAbertas;
  if (!aberta || evento.isComposing) return false;
  if (evento.key === "Escape") {
    mencaoDispensada = aberta.arroba;
    fecharAsMencoes();
    return true;
  }
  if (aberta.pessoas.length === 0) return false;
  if (evento.key === "ArrowDown" || evento.key === "ArrowUp") {
    const passo = evento.key === "ArrowDown" ? 1 : -1;
    aberta.escolhida = (aberta.escolhida + passo + aberta.pessoas.length) % aberta.pessoas.length;
    desenharAsMencoes();
    return true;
  }
  if ((evento.key === "Enter" && !evento.shiftKey) || evento.key === "Tab") {
    escolherAMencao(aberta.escolhida);
    return true;
  }
  return false;
}

// ------------------------------------------------------------------ anexos
//
// ADR 0027. Três coisas moram aqui e nenhuma quarta: escolher um arquivo,
// vê-lo subir, e salvar um que chegou. **Não há abrir.** Nenhum cliente do
// SEELE abre arquivo, e é o único ponto deste desenho em que dá para ser
// estrito — então ele é estrito.

/** O arquivo escolhido e ainda não mandado, ou `null`. */
let anexoPendente = null;

/** A chave da mensagem cuja subida está em andamento, ou `null`. */
let subindo = null;

/** Onde os arquivos salvos vão, escrito por extenso antes de qualquer botão. */
let pastaDeDestino = "";

/**
 * O limite e os tipos que valem uma prévia, vindos do Rust. `null` até chegar.
 *
 * Enquanto for `null` nenhum botão de prévia é oferecido, e isso é o certo:
 * oferecer antes de saber o limite seria oferecer a partir de um palpite.
 */
let regrasDePrevia = null;

/**
 * As prévias já buscadas, por identificador de anexo.
 *
 * Existe porque a lista de mensagens é reconstruída inteira a cada
 * atualização. Sem o mapa, rolar a conversa apagaria toda figura já desenhada —
 * e redesenhá-la custaria o download de novo, do disco de quem hospeda.
 *
 * Recusa também entra aqui. Um arquivo cujos bytes discordaram do nome não
 * discorda menos na segunda tentativa.
 *
 * **Com teto** (`BolsoDePrevias`, `TETO_DAS_PREVIAS`): só crescia até o fim da
 * sessão. A prévia despejada volta a ser o botão PRÉVIA, que diz que ela foi
 * recolhida (`previasRecolhidas`); apertar baixa de novo.
 */
const previas = new BolsoDePrevias(
  (previa) => previa?.image,
  (anexo) => {
    previasRecolhidas.add(anexo);
    previasFechadas.delete(anexo);
  },
);

/**
 * Quais prévias saíram da memória para dar lugar a outras, por id de anexo.
 * É o que o botão PRÉVIA lê para dizer que reabrir **custa o arquivo de
 * novo** — o contrário do que ele diz de uma prévia só fechada.
 */
const previasRecolhidas = new Set();

/**
 * Quais prévias a pessoa **fechou**, por id de anexo.
 *
 * Um conjunto à parte, e não um `delete` no `previas`, e a diferença é banda:
 * o mapa é o cache do que já foi baixado, e o comentário do `verPrevia` diz
 * que «ver é baixar» — apagar dali faria reabrir custar o arquivo inteiro de
 * novo, ao dono do servidor.
 *
 * Antes disto **não havia como fechar**: `verPrevia` trocava o botão pela
 * figura com `replaceWith`, destruindo o próprio botão que a abriu. Uma vez
 * aberta, a imagem ficava na Linha para sempre.
 */
const previasFechadas = new Set();

/**
 * Guarda um arquivo para ir junto da próxima mensagem.
 *
 * O tamanho vem junto porque é ele que faz a barra ser barra: o total aqui é
 * **sempre** conhecido — quem escolheu o arquivo sabe o tamanho dele —, então
 * esta tela nunca mostra um travessão no lugar de um andamento. É a metade da
 * regra do ADR 0026 que este caminho nunca precisa da outra.
 */
async function escolherAnexo(caminho) {
  let arquivo;
  try {
    arquivo = await invoke("descrever_arquivo", { caminho });
  } catch (falha) {
    console.warn("descrever_arquivo:", falha);
    recusarAnexo("Não deu para abrir esse arquivo");
    return;
  }
  guardarAnexo(arquivo);
}

/**
 * Abre o seletor de arquivos do sistema.
 *
 * O botão ARQUIVO chama isto, e antes ele não chamava nada: o ADR 0027 tinha
 * decidido que escolher era arrastar, e o botão só dizia a instrução em voz
 * alta. A emenda do ADR conta o que aconteceu com essa decisão na primeira
 * pessoa que a usou.
 *
 * Desistir do seletor devolve `null` e não escreve nada em lugar nenhum: fechar
 * um seletor é o caso mais comum de abrir um seletor, e não é falha de coisa
 * nenhuma.
 */
async function abrirSeletorDeArquivo() {
  // Sem Linha aberta não há para onde mandar, e `enviar` desiste calado. Um
  // seletor que abre, escolhe, e deixa o arquivo parado sem explicação é o
  // mesmo silêncio que trouxe este arquivo aqui — então a recusa vem antes do
  // diálogo, e vem onde dá para ver.
  if (linhaAberta === null) {
    recusarAnexo("Abra um canal de texto antes de enviar arquivos");
    return;
  }
  let arquivo;
  try {
    arquivo = await invoke("escolher_arquivo");
  } catch (falha) {
    console.warn("escolher_arquivo:", falha);
    recusarAnexo("Não deu para abrir esse arquivo");
    return;
  }
  if (arquivo) guardarAnexo(arquivo);
}

/**
 * Uma imagem colada com Ctrl+V vira o anexo pendente.
 *
 * # Por que ela precisa de um caminho próprio
 *
 * Todo anexo deste produto viaja por **caminho de arquivo**, e uma imagem
 * colada não tem um: o que existe é um `Blob` que nunca esteve no disco. O
 * `guardar_colado` inventa o caminho — grava um temporário e devolve o mesmo
 * `ArquivoEscolhido` que o seletor devolveria. Daqui em diante o fluxo é o que
 * já existia, e é por isso que este arquivo não ganhou barra de progresso nova
 * nem tela nova.
 *
 * # O que **não** se cola
 *
 * Texto. Colar texto num campo de texto é colar texto, e sequestrar isso para
 * anexar seria estragar o gesto mais comum que existe nesta barra. Só o que a
 * área de transferência entrega como arquivo de imagem entra por aqui.
 *
 * # A ordem das recusas
 *
 * Sem Linha aberta, a recusa vem **antes** de ler os bytes: ler megabytes para
 * depois dizer que não havia para onde mandar é trabalho jogado fora, e a
 * pessoa esperaria por nada.
 */
async function colarImagem(evento) {
  const itens = evento.clipboardData?.items;
  if (!itens) return;
  let arquivo = null;
  for (const item of itens) {
    if (item.kind === "file" && item.type.startsWith("image/")) {
      arquivo = item.getAsFile();
      break;
    }
  }
  // Sem imagem, este ouvinte não existe: colar texto continua colando texto.
  if (!arquivo) return;
  evento.preventDefault();

  if (linhaAberta === null) {
    recusarAnexo("Abra um canal de texto antes de colar imagens");
    return;
  }

  let base64;
  try {
    base64 = await new Promise((pronto, falhou) => {
      const leitor = new FileReader();
      // `readAsDataURL` e não `readAsArrayBuffer`: o resultado já vem em
      // base64, que é a forma em que a ponte carrega bytes. Converter um
      // `ArrayBuffer` à mão em JavaScript seria escrever de novo, mais devagar,
      // o que o navegador faz nativamente aqui.
      leitor.onload = () => pronto(String(leitor.result));
      leitor.onerror = () => falhou(leitor.error);
      leitor.readAsDataURL(arquivo);
    });
  } catch (falha) {
    console.warn("ler a imagem colada:", falha);
    recusarAnexo("Não deu para usar a imagem colada");
    return;
  }

  // `data:image/png;base64,AAAA…` — o que interessa é o que vem depois da
  // vírgula. O tipo vai à parte porque é ele que decide a extensão.
  const virgula = base64.indexOf(",");
  const conteudo = virgula === -1 ? "" : base64.slice(virgula + 1);

  let guardado;
  try {
    guardado = await invoke("guardar_colado", {
      tipo: arquivo.type,
      base64: conteudo,
    });
  } catch (falha) {
    console.warn("guardar_colado:", falha);
    recusarAnexo(fraseDeColagem(falha));
    return;
  }
  guardarAnexo(guardado);
}

/** O que dizer quando uma imagem colada não entra. */
function fraseDeColagem(falha) {
  const nome = typeof falha === "string" ? falha : falha?.kind ?? falha;
  if (nome === "GrandeDemais") return "Imagem grande demais para colar. Envie como arquivo.";
  if (nome === "NaoGravei") return "Não deu para salvar a imagem neste computador";
  return "O que você colou não é uma imagem";
}

/** Põe na tela o arquivo que vai junto da próxima mensagem. */
function guardarAnexo(arquivo) {
  anexoPendente = arquivo;
  $("anexo-nome").textContent = arquivo.nome;
  // «pronto para enviar com Enter», como a comp da 0.9.0 escreve. Sem o botão
  // ENVIAR, quem anexou precisa saber que a tecla manda os dois juntos — o
  // arquivo e o que estiver escrito —, e o tamanho sozinho não diz isso.
  $("anexo-tamanho").textContent = `${emBytes(arquivo.tamanho)} · pronto para enviar com Enter`;
  $("anexo-barra").hidden = true;
  $("anexo-estado").textContent = "";
  $("anexo-pendente").hidden = false;
  // Numa resposta, a faixa do modo passa a dizer que o arquivo vai sem a citação.
  if (modoDeCompor) desenharOModoDeCompor();
  $("campo-mensagem").focus();
}

/**
 * Diz, **onde dá para ver**, que o arquivo não entrou.
 *
 * `anunciar()` sozinho não servia aqui, e isto foi descoberto do pior jeito: a
 * `.anuncio` é uma região de um pixel recortada fora da tela, para leitor de
 * tela, e quem enxerga não vê nada. Uma falha anunciada só ali é uma falha que,
 * para quem estava olhando, não aconteceu — que é exatamente a frase do relato
 * que trouxe este arquivo.
 *
 * A caixa do anexo já é `aria-live`, então escrever nela diz as duas coisas de
 * uma vez, e um segundo `anunciar()` leria a frase duas vezes.
 */
function recusarAnexo(frase) {
  anexoPendente = null;
  $("anexo-nome").textContent = "";
  $("anexo-tamanho").textContent = "";
  $("anexo-barra").hidden = true;
  $("anexo-estado").textContent = frase;
  $("anexo-pendente").hidden = false;
}

/** Desiste do arquivo escolhido. Nada foi mandado, então nada é desfeito. */
function tirarAnexo() {
  anexoPendente = null;
  subindo = null;
  $("anexo-pendente").hidden = true;
  $("anexo-barra").hidden = true;
  $("anexo-estado").textContent = "";
  if (modoDeCompor) desenharOModoDeCompor();
}

/**
 * Manda o arquivo escolhido, com o que estiver escrito no campo.
 *
 * A chave de idempotência volta na hora e é guardada aqui: é por ela que o
 * andamento que chega encontra esta subida, e é ela que torna uma retentativa
 * segura em vez de uma segunda mensagem.
 */
async function subirAnexo(corpo) {
  const arquivo = anexoPendente;
  if (!arquivo) return;
  $("anexo-barra").hidden = false;
  $("anexo-barra").value = 0;
  $("anexo-estado").textContent = "Enviando…";
  try {
    subindo = await invoke("enviar_anexo", {
      channel: linhaAberta,
      body: corpo,
      caminho: arquivo.caminho,
      nome: arquivo.nome,
      tipo: arquivo.tipo,
    });
  } catch (falha) {
    console.warn("enviar_anexo:", falha);
    $("anexo-estado").textContent = TRANSFERENCIAS.Fell;
  }
}

/**
 * Redesenha o andamento de uma transferência.
 *
 * **A queda tem frase própria e ela diz que recomeça do zero.** O ADR 0027 não
 * tem retomada, e uma barra que simplesmente voltasse ao começo deixaria isso
 * para a pessoa descobrir — que é a diferença entre um produto que avisa e um
 * que surpreende.
 */
function transferenciaAndou(transfer) {
  if (!transfer || typeof transfer !== "object") return;
  const tipo = transfer.kind;

  if (tipo === "Sending") {
    if (transfer.client_message_id !== subindo) return;
    $("anexo-barra").hidden = false;
    $("anexo-barra").max = transfer.total || 1;
    $("anexo-barra").value = transfer.done;
    const porcento = transfer.total
      ? Math.floor((transfer.done * 100) / transfer.total)
      : 0;
    $("anexo-estado").textContent = `Enviando ${porcento}%`;
    return;
  }

  if (tipo === "Sent") {
    if (transfer.client_message_id !== subindo) return;
    // O arquivo saiu inteiro. A mensagem aparece na Linha em seguida, pelo
    // caminho de sempre — o servidor publica quando os bytes chegam, e é o
    // `MessagesChanged` que a desenha.
    tirarAnexo();
    anunciar(TRANSFERENCIAS.Sent);
    return;
  }

  if (tipo === "Refused" || tipo === "Fell") {
    if (transfer.client_message_id !== subindo) return;
    $("anexo-barra").hidden = true;
    // `Refused` deixa a frase para o aviso que vem pelo controle, que é o que
    // sabe **por que**; `Fell` não tem aviso nenhum a caminho, então a frase é
    // aqui ou em lugar nenhum.
    $("anexo-estado").textContent =
      tipo === "Fell" ? TRANSFERENCIAS.Fell : TRANSFERENCIAS.Refused;
    anunciar($("anexo-estado").textContent);
    subindo = null;
    return;
  }

  // A razão, que veio pelo controle. Chega depois do `Refused` acima, e é essa
  // ordem que faz a tela dizer «recusado» na hora e **por que** um instante
  // depois, em vez de ficar calada até a segunda metade chegar.
  if (tipo === "RefusedBecause") {
    if (transfer.client_message_id !== subindo) return;
    $("anexo-barra").hidden = true;
    $("anexo-estado").textContent = fraseDeAnexo(transfer.reason);
    anunciar($("anexo-estado").textContent);
    subindo = null;
    return;
  }

  // Um arquivo pedido que não vem. O motivo esperado é `Expired`, e é assim que
  // «este arquivo expirou» chega a uma tela que já estava desenhada quando os
  // bytes saíram do servidor.
  if (tipo === "Unavailable") {
    const alvo = document.querySelector(
      `[data-anexo-estado="${transfer.attachment}"]`,
    );
    const frase = fraseDeAnexo(transfer.reason);
    if (alvo) alvo.textContent = frase;
    anunciar(frase);
    return;
  }

  if (tipo === "Receiving") {
    const alvo = document.querySelector(
      `[data-anexo-estado="${transfer.attachment}"]`,
    );
    if (!alvo) return;
    const porcento = transfer.total
      ? Math.floor((transfer.done * 100) / transfer.total)
      : 0;
    alvo.textContent = `Salvando ${porcento}%`;
    return;
  }

  if (tipo === "Saved" || tipo === "NotSaved") {
    const alvo = document.querySelector(
      `[data-anexo-estado="${transfer.attachment}"]`,
    );
    // O caminho do salvo é o real, que o Rust devolveu: «foto (2).png», se foi
    // ao lado que o arquivo ficou. O não salvo vem com o motivo, e cada motivo
    // manda a pessoa fazer uma coisa diferente.
    const frase =
      tipo === "Saved"
        ? `${TRANSFERENCIAS.Saved} — ${transfer.path}`
        : fraseDeNaoSalvo(transfer.reason);
    if (alvo) alvo.textContent = frase;
    anunciar(frase);
  }
}

/**
 * O bloco que uma mensagem com arquivo ganha embaixo do corpo.
 *
 * Nome, tamanho, e o que dá para fazer com ele. A prévia entra por um botão e
 * **nunca por rolar**: o arquivo mora no servidor, então ver é baixar, e uma Linha
 * que buscasse toda imagem enquanto a conversa rola transformaria o teto de
 * disco de quem hospeda em banda de todo mundo — um giga de saída cada vez que
 * alguém abrisse a Linha. Quem quer ver pede; quem só está lendo não paga.
 *
 * O botão só é oferecido quando o tipo alegado é um dos que esta janela
 * desenha e o arquivo cabe no limite da prévia. Isso é conveniência e não é a
 * regra: a regra é aplicada onde os bytes estão, e um pedido que passasse
 * daqui receberia uma recusa em vez de uma figura. Quem decide o que desenhar
 * são os primeiros bytes, e o tipo alegado é texto que a outra pessoa escolheu.
 *
 * Uma prévia já buscada é redesenhada do mapa e não é buscada de novo: esta
 * lista é reconstruída inteira a cada atualização, e sem o mapa rolar a
 * conversa custaria o download outra vez.
 *
 * E **não há botão de abrir**, em nenhum ramo, e prever não é abrir: o arquivo
 * não toca o disco, não ganha caminho, e nada fora desta janela é acionado.
 * Salvar continua sendo o único verbo com destino, e o que a pessoa faz com o
 * arquivo depois é com ela e com o sistema dela.
 */
function blocoDeAnexo(anexo) {
  const bloco = elemento("span", "anexo");
  const nome = elemento("span", "anexo-arquivo", anexo.file_name);
  bloco.append(glifo("anexo", ""), nome);
  bloco.append(elemento("span", "anexo-tamanho", emBytes(anexo.byte_size)));

  const estado = elemento("span", "anexo-estado");
  estado.dataset.anexoEstado = String(anexo.id);
  if (anexo.expired) {
    // O ADR guarda a linha depois de apagar os bytes exatamente para esta
    // frase existir. Sem ela, uma mensagem que teve foto viraria uma mensagem
    // com nada, e ninguém saberia que houve uma.
    estado.textContent = "Este arquivo não está mais disponível";
    bloco.classList.add("anexo-expirado");
  } else {
    const salvar = elemento("button", "anexo-salvar", "Salvar");
    salvar.type = "button";
    salvar.dataset.anexoSalvar = String(anexo.id);
    salvar.title = pastaDeDestino
      ? `Salvar em ${pastaDeDestino}`
      : "Salvar no computador";
    bloco.append(salvar);

    const buscada = previas.get(anexo.id);
    if (buscada && !previasFechadas.has(anexo.id)) {
      // **A figura em cima, o nome e as ações embaixo** (2.0.5, relato do dono
      // no Windows: «ficou muito feio»). O OCULTAR saiu de cima da imagem —
      // ele flutuava no canto do quadro da figura, que é mais largo que uma
      // imagem em pé, e caía no vazio ao lado dela — e foi para a fileira do
      // SALVAR, como um par dele. A figura é um botão: abre o visualizador.
      bloco.classList.add(buscada.image ? "anexo-com-figura" : "anexo-com-recusa");
      if (buscada.image) bloco.append(fecharDaPrevia(anexo.id));
      bloco.append(desenhoDaPrevia(buscada, anexo.file_name, anexo.id));
    } else if (buscada || podeOferecerPrevia(anexo)) {
      const ver = elemento("button", "anexo-previa", FRASES_DO_VISUALIZADOR.verImagem);
      ver.type = "button";
      ver.dataset.anexoPrevia = String(anexo.id);
      // Já baixada, o botão volta e **não custa nada**: o que ele reabre está
      // no `previas`. O aviso só vale para a primeira vez.
      ver.title = buscada
        ? "Mostrar de novo"
        : previasRecolhidas.has(anexo.id)
          ? "Prévia oculta para economizar espaço. Clicar baixa o arquivo de novo."
          : "Baixar e mostrar a prévia, se for imagem";
      if (!buscada && previasRecolhidas.has(anexo.id)) ver.dataset.recolhida = "sim";
      bloco.append(ver);
    }
  }
  bloco.append(estado);
  return bloco;
}

/**
 * Se vale oferecer o botão para este anexo.
 *
 * As duas metades vêm do Rust, por `regras_de_previa`, e não estão escritas
 * aqui: uma segunda cópia da lista de tipos discordaria da primeira algum dia,
 * e discordaria oferecendo desenhar o que a busca depois recusa.
 *
 * O tipo alegado decide apenas se **há oferta**. Ele nunca decide o que
 * desenhar — isso é dos bytes, e é do outro lado da ponte.
 */
function podeOferecerPrevia(anexo) {
  if (anexo.expired || regrasDePrevia === null) return false;
  const alegado = String(anexo.declared_type || "").trim().toLowerCase();
  return (
    regrasDePrevia.types.includes(alegado) && anexo.byte_size <= regrasDePrevia.limit
  );
}

/**
 * A figura, ou a frase que explica por que não há figura.
 *
 * `previa.image` é um `data:` inteiro montado no Rust, tipo de mídia incluído,
 * a partir do que foi achado nos bytes. A página não junta tipo com bytes, e é
 * de propósito: uma página que juntasse poderia juntar com a alegação de quem
 * mandou, que é justamente o que todo este caminho recusa.
 *
 * `data:` e não URL porque a política de segurança de conteúdo desta janela é
 * `default-src 'self'` e **não afrouxa**. Ela já permite `data:` em imagem, e
 * nenhuma figura vale uma entrada nova nela.
 */
function desenhoDaPrevia(previa, nomeDoArquivo, anexo) {
  if (previa.image) {
    // Um botão, e não um `span` com clique: o Enter e o leitor de tela abrem a
    // imagem inteira como o mouse abre (`visualizador.js`).
    const figura = elemento("button", "anexo-desenho");
    figura.type = "button";
    figura.dataset.anexoAmpliar = String(anexo);
    figura.setAttribute("aria-label", FRASES_DO_VISUALIZADOR.ampliar(nomeDoArquivo));
    figura.title = FRASES_DO_VISUALIZADOR.ampliar(nomeDoArquivo);
    const imagem = document.createElement("img");
    imagem.src = previa.image;
    // O nome do arquivo é a única descrição honesta que existe aqui: ninguém
    // deste lado sabe o que a figura mostra, e inventar uma legenda seria pior
    // do que repetir o nome que já está doze pixels abaixo.
    imagem.alt = nomeDoArquivo;
    imagem.draggable = false;
    figura.append(imagem);
    return figura;
  }
  // A recusa também fecha: ela ocupa uma linha da conversa e dizia a mesma
  // frase para sempre, sem nada que a dispensasse.
  const recusa = elemento("span", "anexo-recusa", fraseDePrevia(previa));
  if (anexo !== undefined) recusa.append(fecharDaPrevia(anexo));
  return recusa;
}

/**
 * O botão que recolhe uma prévia aberta: OCULTAR, e não FECHAR — ele não fecha
 * nada que tenha sido aberto em outro lugar, só tira a figura da conversa (e
 * mostrar de novo é de graça, pelo `previas`). Existe porque uma imagem aberta
 * ocupa a conversa, e antes dele não havia como tirá-la.
 */
function fecharDaPrevia(anexo) {
  const fechar = elemento("button", "anexo-previa-fechar", FRASES_DO_VISUALIZADOR.ocultar);
  fechar.type = "button";
  fechar.dataset.anexoFechar = String(anexo);
  fechar.title = FRASES_DO_VISUALIZADOR.ocultarRotulo;
  return fechar;
}

/**
 * Busca os bytes de um anexo e desenha o que eles disserem que ele é.
 *
 * Uma vez por anexo e por pressão de botão. O que volta é guardado no mapa,
 * inclusive quando é recusa: repetir a busca de um arquivo cujos bytes já
 * discordaram do nome gastaria a banda de quem hospeda para chegar à mesma
 * conclusão.
 *
 * A frase da recusa é escrita **no bloco**, que está na tela, e não só no
 * anúncio para leitor de tela: o ADR 0027 já pagou uma vez por uma falha
 * contada só numa caixa de um pixel, que para quem está olhando é o mesmo que
 * coisa nenhuma acontecer.
 */
async function verPrevia(anexo) {
  // Reabrir o que já se tem é de graça, e é o caso normal depois de FECHAR.
  if (previas.has(anexo)) {
    previasFechadas.delete(anexo);
    desenharMensagens();
    return;
  }
  const botao = document.querySelector(`button[data-anexo-previa="${anexo}"]`);
  if (botao) {
    botao.disabled = true;
    botao.textContent = "Baixando…";
  }
  let previa;
  try {
    previa = await invoke("prever_anexo", { anexo });
  } catch (falha) {
    console.warn("prever_anexo:", falha);
    previa = { attachment: anexo, image: null, claimed: "", found: null,
               refusal: { kind: "DidNotArrive" } };
  }
  previasRecolhidas.delete(anexo);
  const antes = previasRecolhidas.size;
  previas.set(anexo, previa);
  // O cartão inteiro é redesenhado, e não só o botão trocado pela figura: com
  // a figura aberta o cartão muda de forma (a imagem em cima, o OCULTAR ao
  // lado do SALVAR), e isso é do `blocoDeAnexo`.
  const tinhaOFoco = botao !== null && document.activeElement === botao;
  desenharMensagens();
  // Quem apertou VER IMAGEM com o teclado segue no mesmo cartão: o foco vai
  // para a figura que tomou o lugar do botão.
  if (tinhaOFoco) document.querySelector(`[data-anexo-ampliar="${anexo}"]`)?.focus();
  if (!previa.image) anunciar(fraseDePrevia(previa));
  // **Guardar esta despejou outra**: a conversa é redesenhada agora, para a
  // figura recolhida virar o botão que diz isso (e soltar a memória dela), e o
  // leitor de tela ouve que uma saiu. Sem o redesenho ela ficaria na tela até
  // a próxima mensagem, e sumiria então sem motivo à vista.
  if (previasRecolhidas.size > antes) {
    if (previa.image) anunciar("Uma prévia antiga ficou oculta para economizar espaço e dar lugar a esta.");
  }
}

/**
 * Salva um anexo, com a consequência dita antes do ato.
 *
 * A frase de consequência é onde esta janela cumpre a parte do ADR 0027 que
 * ninguém pode descobrir depois: **quem hospeda o servidor pôde ler este
 * arquivo**, e o SEELE não varre vírus. As duas coisas são verdade e as duas
 * têm de estar escritas antes de a pessoa apertar, não numa página de ajuda.
 *
 * ---- por que `abrirConfirmacao` e não `armarAto` ----
 *
 * Porque `armarAto` **não abre a caixa**. Ele escreve a frase dentro de
 * `#moderar`, troca o corpo dela pela confirmação e põe o foco no CANCELAR — e
 * mais nada. Quem revela `#moderar` são as três portas de `camada-moderar.js`
 * (`abrirModeracao`, `abrirConfirmacao`, `abrirRecusa`), e esta função chamava o
 * miolo direto, por fora das três.
 *
 * O resultado era o defeito relatado: apertar SALVAR não fazia absolutamente
 * nada. Nenhum erro no console, nenhuma linha vermelha, nenhum quadro piscando
 * — a caixa continuava com `hidden`, o `focus()` num elemento escondido não faz
 * nada e não avisa, e o ato ficava armado numa caixa que ninguém veria. O botão
 * ficou assim desde que existe.
 *
 * Chamar a porta e não o miolo também é o que devolve o resto do acordo:
 * `focoAntesDeModerar` guarda quem apertou SALVAR, e `caixaComEscolha = false`
 * é o que faz CANCELAR fechar a caixa em vez de voltar para uma lista de
 * pessoas que este caminho nunca mostrou.
 *
 * ---- quem decide onde grava é o Rust ----
 *
 * Esta janela não monta caminho nenhum, e não manda nome nenhum. Ela montava:
 * `${pasta}/${nome}`, com o nome que o remetente escolheu, e um anexo chamado
 * `../.zshrc` gravava em `~/.zshrc`. Agora ela pergunta a `destino_do_anexo`,
 * e o Rust lê o nome do histórico local, confere em
 * `seele_core::anexo_no_disco`, escolhe a pasta de downloads e responde — só
 * para a frase. Na hora de gravar, `salvar_anexo` recebe o número do anexo e
 * mais nada, e o Rust deriva tudo de novo.
 *
 * Uma recusa — o nome que veio não é só um nome, ou não há pasta onde gravar —
 * é dita em voz alta antes de qualquer botão de gravar, e nada é gravado.
 */
async function salvarAnexo(anexo) {
  let onde;
  try {
    onde = await invoke("destino_do_anexo", { anexo });
  } catch (recusa) {
    abrirRecusa("Salvar no computador", fraseDeNaoSalvo(recusa));
    return;
  }
  abrirConfirmacao(
    "Salvar no computador",
    fraseDeSalvar(onde),
    "Salvar no computador",
    () => invoke("salvar_anexo", { anexo }),
  );
}

/**
 * A troca de chamada entre servidores em curso: de onde a voz saiu, para o
 * aviso de recusa que o servidor daqui mandar depois. `null` fora dela.
 */
let trocaDeChamada = null;

/**
 * O que impede, antes de qualquer pedido, de trazer a chamada de outro
 * servidor para `sala` (do retrato `retrato`, o da vista), ou `null`. Só o que
 * se sabe daqui: a sala cheia (o servidor recusa com `pessoas >= teto`,
 * `sentar_se_couber`) e este servidor sem conexão.
 */
function impedimentoDaTroca(sala, retrato, daVoz) {
  const la = { sala: daVoz.na_sala_de_voz, servidor: nomeDaSessao(daVoz) };
  if (Boolean(retrato?.link) && retrato.link !== "Online") {
    return FRASES_DAS_SESSOES.trocaSemConexao(retrato.server || "", la);
  }
  if (sala.people.length >= sala.limit) return FRASES_DAS_SESSOES.trocaSalaCheia(sala.name, la);
  return null;
}

/**
 * A frase do aviso do servidor, com a de onde a voz saiu quando a recusa é da
 * entrada que a trouxe de outro servidor. A troca acaba quando a pessoa está
 * numa sala daqui, ou noutra vista.
 */
function fraseDoAvisoDaTroca(aviso, snapshot) {
  const frase = aviso.operator_text ?? fraseDoAviso(aviso.reason) ?? "Aviso";
  const troca = trocaDeChamada;
  if (!troca || troca.sessao !== vistaDaJanela.sessao) return frase;
  if (snapshot.voice_rooms?.some((s) => s.occupied_by_us)) {
    trocaDeChamada = null;
    return frase;
  }
  const motivo = typeof aviso.reason === "string" ? aviso.reason : Object.keys(aviso.reason ?? {})[0];
  if (!["VoiceRoomEntryRefused", "VoiceRoomFull"].includes(motivo)) return frase;
  return `${frase} ${FRASES_DAS_SESSOES.saiuDaChamadaLa(troca)}`;
}

/**
 * Entrar num VoiceRoom, sair dele, ou abrir uma Linha.
 *
 * O alvo é um `<button>` com `data-voice_room` ou `data-linha`, e não mais a linha
 * inteira: no v2 o ouvinte estava no `<ul>` e o que se apertava era um `<li>`,
 * que nenhum teclado alcança e nenhum leitor de tela anuncia como apertável.
 */
async function alternarCanal(evento) {
  const item = evento.target.closest("button[data-voice_room], button[data-linha]");
  if (!item) return;
  // Um canal escolhido é o centro de volta à conversa: o diretório «Perfis» sai.
  if (item.dataset.linha && typeof fecharDiretorioDosPerfis === "function") fecharDiretorioDosPerfis();
  let mostrarChamada = false;
  try {
    if (item.dataset.voice_room) {
      const voice_room = Number(item.dataset.voice_room);
      if (item.dataset.dentro === "sim") {
        // Já se está dentro: isto é navegação, e não saída. O `leave_voice_room` que
        // morava aqui foi para o `SAIR DA SALA` do operador — ver o comentário
        // na fileira, em `desenharVoiceRooms`.
        mostrarChamada = true;
      } else {
        // `voiceRoom` e não `voice_room`: o Tauri converte o nome do
        // argumento para camelCase antes de procurá-lo no que o JS mandou
        // (`ArgumentCase::Camel` é o padrão do `#[tauri::command]`). Enquanto
        // o argumento se chamou `cage`, uma palavra só, as duas formas eram a
        // mesma string e isso não aparecia.
        //
        // Sala com senha pede a senha antes de mandar o pedido: o servidor
        // não confirma a entrada (`admissao::voice_room_liberado`), então uma
        // senha errada só se descobre pela recusa que chega depois, em
        // `desenharAviso`.
        //
        // A pergunta é da casca (P7, `CASCA` em `base.js`): no desktop, o mesmo
        // `window.prompt`; no celular, uma folha com o nome da sala. E desistir
        // da senha desiste de entrar. Antes, o «cancelar» do `prompt` ainda
        // mandava o pedido sem senha, e a resposta ao cancelar era a recusa do
        // servidor (achado da F8, 09/10).
        const pedeSenha = item.dataset.senha_necessaria === "sim";
        const destino = desenhado?.voice_rooms.find((s) => s.id === voice_room) ?? null;
        // **A chamada noutro servidor troca de lugar com um clique** (2.0,
        // como o Discord): entrar aqui tira a voz da sala de lá e a põe nesta,
        // sem tela no meio — o núcleo faz a troca em ordem, no mesmo pedido
        // (`entrar_na_sala_em`; na web, `enter_voice_room` da ponte). O que dá
        // para saber antes de largar a de lá é conferido aqui: a sala cheia e
        // este servidor sem conexão deixam a pessoa onde estava, e dizem por quê.
        const daVoz = typeof chamadaEmOutraSessao === "function" ? chamadaEmOutraSessao() : null;
        if (daVoz && destino) {
          const impedimento = impedimentoDaTroca(destino, desenhado, daVoz);
          if (impedimento) {
            abrirRecusa(FRASES_DAS_SESSOES.entrarNaSala, impedimento);
            return;
          }
        }
        // **Um lugar na chamada** (protocolo 20, como o Discord): com a mesma
        // conta na chamada noutro aparelho, entrar aqui o tira dela, e a
        // pessoa decide antes (`camada-outro-aparelho.js`). O servidor faz a
        // troca; cancelar deixa tudo onde estava.
        if (
          typeof perguntarAntesDeTomarAChamada === "function" &&
          !(await perguntarAntesDeTomarAChamada(desenhado, voice_room))
        ) {
          return;
        }
        const senha = pedeSenha ? await CASCA.pedirSenhaDaSala(destino?.name ?? "") : null;
        if (pedeSenha && senha === null) return;
        // A senha errada e a falta de permissão só o servidor daqui diz, e
        // depois de a voz já ter saído de lá: o aviso dele ganha a frase de
        // onde a pessoa saiu (`fraseDoAvisoDaTroca`).
        trocaDeChamada = daVoz
          ? { sessao: vistaDaJanela.sessao, sala: daVoz.na_sala_de_voz, servidor: nomeDaSessao(daVoz) }
          : null;
        await invoke("enter_voice_room", { voiceRoom: voice_room, senha });
        // Sem espaço para dois painéis, a conversa fica aberta até a pessoa
        // escolher «Ver sala» ou «Voltar à chamada».
        mostrarChamada = $("tela-sessao")?.dataset?.ramalChamadaAoLado !== "nao";
      }
    } else if (item.dataset.linha) {
      // O que está escrito fica **com o canal em que foi escrito**, e o do canal
      // novo volta ao campo. Sem isto, escolher outro canal apagava o texto.
      // O modo é do canal: uma edição em andamento devolve o rascunho ao
      // campo antes de ele ser guardado, e a resposta não segue para o outro.
      largarOModoDeCompor();
      fecharAsMencoes();
      guardarRascunho();
      linhaAberta = Number(item.dataset.linha);
      restaurarRascunho();
      await invoke("open_channel", { channel: linhaAberta });
      // **Escolher um canal é pedir para lê-lo.** Com o alternador
      // `CONVERSA`/`CHAMADA` fora do rodapé, este é o caminho de volta da grade
      // para a conversa — e era o que faltava: abrir um canal estando na grade
      // trocava o canal por baixo e deixava na tela a grade de sempre, então o
      // clique não fazia nada visível.
      fecharChamada();
    }
    // Escolhido o destino, a gaveta fecha: ela é navegação, e a conversa que
    // se acabou de abrir está atrás dela. Em janela larga não há gaveta e isto
    // não faz nada.
    alternarCanais(false);
    // Soltos **antes** do redesenho, não depois: ver `soltarCasamentos`.
    soltarCasamentos();
    await atualizar();
    // A lista de mensagens acabou de ser trocada inteira. Ver `refazerBusca`.
    await refazerBusca();
    if (mostrarChamada) await abrirChamada();
  } catch (falha) {
    console.warn("canal:", falha);
  }
}

/**
 * Push-to-talk.
 *
 * A janela relata teclas soltas de verdade, então aqui é segurar de fato — sem
 * a trava que o ADR 0016 precisou inventar para terminais que não relatam.
 */
/**
 * O código da tecla que abre o microfone.
 *
 * `Space` é o padrão, e é o mesmo que o `data-tecla` da lista de atalhos traz
 * escrito no HTML — os dois têm de dizer a mesma coisa, e o
 * `o_padrao_da_tecla_de_falar_e_o_mesmo_nos_dois_lugares` conferere isso.
 *
 * Um `code` e não um `key`: `code` nomeia a **posição física**, então uma
 * escolha feita num teclado ABNT continua na mesma tecla num americano. `key`
 * daria a letra impressa, que muda com o layout.
 */
let teclaDeFalar = "Space";

/**
 * Relê do disco qual tecla abre o microfone.
 *
 * Chamada ao carregar e de novo sempre que a tela de configuração troca a
 * escolha — o valor mora aqui porque é aqui que ele é usado, e quem o muda
 * avisa em vez de este arquivo perguntar a cada tecla digitada.
 *
 * Uma leitura que falha deixa o padrão de pé. Ficar sem tecla de falar seria
 * pior que ficar com a errada.
 */
async function recarregarTeclaDeFalar() {
  try {
    const gravada = await invoke("tecla_de_falar");
    teclaDeFalar = gravada || "Space";
  } catch (falha) {
    console.warn("não consegui ler a tecla de falar:", falha);
    teclaDeFalar = "Space";
  }
  return teclaDeFalar;
}

recarregarTeclaDeFalar();

// ------------------------------------------ a tecla de falar fora da janela
//
// Quem pede a tecla ao sistema, e decide quando, é o Rust (`tecla_global.rs`):
// só com a opção ligada, numa sala de voz, no modo tecla e com esta janela
// atrás de outra. Aqui só se lê o que ele conta e se diz por extenso — em
// CONFIGURAÇÕES · ATALHOS (`tela-server.js`), na linha do operador, e em voz
// alta quando o sistema recusa a tecla.

/**
 * O que o Rust disse por último da tecla fora da janela.
 *
 * `null` é «não há o que dizer»: no navegador, onde a ponte responde `null`, e
 * antes da primeira resposta. Com `null` a opção não aparece e a linha do
 * operador não ganha nada.
 */
let teclaGlobal = null;

/** Os estados em que a tecla está ligada e não vale fora da janela. */
const FALHAS_DA_TECLA_GLOBAL = Object.freeze(["Indisponivel", "SemAtalho", "Recusada"]);

/** A frase de um retrato da tecla fora da janela. Um estado sem frase é dito, e não calado. */
function fraseDaTeclaGlobal(retrato) {
  const frase = FRASES_DA_TECLA_GLOBAL.estado[retrato.estado];
  return frase ? frase(nomeDaTecla(retrato.tecla)) : FRASES_DA_TECLA_GLOBAL.desconhecido;
}

/**
 * O pedaço da linha do operador que fala da tecla fora da janela, ou `null`.
 *
 * Só as duas coisas que mudam o que a tecla faz **agora**: ela vale com esta
 * janela atrás (a janela pode estar à vista noutro monitor), ou está ligada e
 * não vale. Desligada, ou esperando sala, a linha fica como sempre foi.
 */
function teclaGlobalNaLinha() {
  if (!teclaGlobal) return null;
  if (teclaGlobal.estado === "Valendo") return FRASES_DA_TECLA_GLOBAL.linhaValendo;
  if (FALHAS_DA_TECLA_GLOBAL.includes(teclaGlobal.estado)) return FRASES_DA_TECLA_GLOBAL.linhaFalhou;
  return null;
}

/**
 * Guarda o retrato novo, e diz a falha quando ela chega.
 *
 * A recusa do sistema acontece com esta janela atrás de outra — é só então que
 * a tecla é pedida —, e quem volta precisa ficar sabendo sem ter de abrir a
 * configuração: a frase inteira vai ao anúncio, uma vez por falha, e a linha do
 * operador a mantém à vista.
 */
function anotarTeclaGlobal(retrato) {
  const antes = teclaGlobal?.estado ?? null;
  teclaGlobal = retrato;
  if (retrato && retrato.estado !== antes && FALHAS_DA_TECLA_GLOBAL.includes(retrato.estado)) {
    anunciar(fraseDaTeclaGlobal(retrato));
  }
}

/** Pergunta ao Rust como está a tecla fora da janela. No navegador a ponte responde `null`. */
async function recarregarTeclaGlobal() {
  try {
    anotarTeclaGlobal(await invoke("estado_da_tecla_global"));
  } catch {
    teclaGlobal = null;
  }
  return teclaGlobal;
}

recarregarTeclaGlobal();
listen("seele://tecla-global", (evento) => anotarTeclaGlobal(evento.payload));

/**
 * Qual tecla abriu o microfone, ou `null` se ele não está segurado.
 *
 * Existe porque a soltura tinha de casar com a pressão, e não com a preferência
 * lida do disco — ver o `keyup` no fim deste arquivo.
 */
let teclaQueAbriuAFala = null;

function segurarFala(segurando) {
  if (falando === segurando) return;
  falando = segurando;
  invoke("set_talking", { talking: segurando }).catch(() => {});
}

/**
 * O nome do servidor em que se está, para uma frase que o cite.
 *
 * O nome anunciado primeiro, o endereço discado depois. Nunca `—`: um travessão
 * dentro de uma frase de consequência é a frase deixando de dizer de quem ela
 * fala, e é justamente a metade que faz a pessoa lê-la.
 */
function nomeDesteServidor() {
  return desenhado?.server || alvoDoServer || "este servidor";
}

/**
 * Se a sessão desta janela está no servidor que esta janela hospeda.
 *
 * Pergunta ao `onde_estou`, a única resposta a «estou no meu servidor?» (Plano
 * 2), que reconhece o servidor pela chave, e não pelo endereço (lote X da F5).
 * Era o `estado_da_porta().hospedando`, que diz se **há** servidor no ar, e não
 * se a sessão está nele: desde a tarefa 19 da F7 sair não derruba nada, e quem
 * hospeda pode estar visitando outro servidor.
 *
 * Falha vira `false`, e isso não é otimismo: o `false` só **omite** uma frase
 * da consequência — a de que o servidor continua no ar —, e nenhuma frase daqui
 * afirma o contrário. No navegador, que não hospeda, a ponte recusa, e é isso.
 */
async function estouNoMeuServidor() {
  try {
    return (await invoke("onde_estou")) === "Guardado";
  } catch (falha) {
    console.warn("onde_estou:", falha);
    return false;
  }
}

/**
 * A frase de quem sai do próprio servidor: ele **continua** no ar (tarefa 19 da
 * F7). Sair derrubava o servidor junto, e a frase avisava isso; agora quem
 * derruba é o PARAR DE HOSPEDAR, e a frase diz como voltar.
 */
function oMeuServidorContinua(daqui) {
  return (
    `${daqui} continua no ar neste computador, com quem estiver nele. Para voltar, use ` +
    "«Voltar ao meu servidor», na tela inicial."
  );
}

/**
 * O que trocar de servidor custa, com os dois nomes dentro.
 *
 * A forma é a das frases da moderação, e pela mesma razão: «tem certeza?» não
 * acrescenta nada a quem já apertou uma vez, e dizer o que vai acontecer sim.
 *
 * A terceira frase só aparece para quem está no próprio servidor, e diz que ele
 * **continua** no ar (tarefa 19 da F7): sair não fecha mais a conversa de todo
 * mundo, e quem sai precisa saber por onde volta. Ela não pode ser um `title`
 * nem uma nota — é a consequência, e vai onde as outras vão.
 */
function consequenciaDeTrocar(daqui, ate, noMeuServidor) {
  const comum =
    `Você vai sair de ${daqui} e entrar em ${ate}.`;
  if (!noMeuServidor) return comum;
  return `${comum}\n${oMeuServidorContinua(daqui)}`;
}

/**
 * O que ligar para alguém custa, de dentro de uma sessão (tarefa 30 da F7; spec
 * de 23/09, «Do lado de quem liga», 2): «ligar sai de Y». O servidor que esta
 * janela hospeda continua no ar, como na troca.
 */
function consequenciaDeLigar(daqui, para, noMeuServidor) {
  const comum =
    `Para ligar para ${para}, você vai sair de ${daqui}.\n` +
    "A ligação é só entre você e quem atender.";
  if (!noMeuServidor) return comum;
  return `${comum}\n${oMeuServidorContinua(daqui)}`;
}

/** O que ir à entrada custa. Mesma forma, e um destino que não é servidor nenhum. */
function consequenciaDeIrParaAEntrada(daqui, noMeuServidor) {
  const comum =
    `Você vai sair de ${daqui} e voltar à tela ` +
    "inicial.";
  if (!noMeuServidor) return comum;
  return `${comum}\n${oMeuServidorContinua(daqui)}`;
}

/**
 * Pergunta antes de trocar de servidor, e a pergunta diz o preço.
 *
 * **Por que perguntar aqui e não no `DESCONECTAR`**, que derruba a mesma
 * sessão: o `DESCONECTAR` é o que ele diz, e uma caixa repetindo o rótulo do
 * botão é a caixa que treina a apertar duas vezes sem ler. Estes dois controles
 * dizem outra coisa — «vá para aquele servidor», «conecte a um novo» —, e a
 * parte que não está no rótulo deles é o que a caixa existe para escrever: você
 * sai deste, e, se ele é o seu, ele continua no ar sem você.
 *
 * A caixa é a de `camada-moderar.js`, e não uma nova. Ela não é da moderação —
 * salvar um anexo já entra por ela —, é a superfície de confirmação deste
 * produto: a que escreve a consequência com o nome dentro e põe o foco no
 * CANCELAR. Uma segunda seria uma segunda forma de esquecer de escrever a frase.
 */
/**
 * `entrarDepois`, quando vem, é como entrar depois de sair deste: a prévia do
 * `+` com a ponte de uma sessão só (`entrarPelaPrevia`, em
 * `camada-servidores.js`) entra pelo caminho do link colado da tela inicial,
 * que é o que leva o convite de uso único — e esta caixa só decide o sair.
 */
async function pedirTrocaDeServidor(alvo, apelido, nome, ligar = false, entrarDepois = null) {
  const daqui = nomeDesteServidor();
  const noMeuServidor = await estouNoMeuServidor();
  // **O nome, e o endereço só quando não há nome.**
  //
  // A caixa dizia `ENTRAR EM 192.168.0.39:8383` — um endereço IP no meio de uma
  // pergunta que a pessoa precisa entender para responder. Ela sabe que aquele
  // lugar se chama «Casa»; foi assim que ela o viu na coluna da esquerda, na
  // lista de conhecidos e na barra da janela, e é o único nome dele que ela tem.
  //
  // O endereço fica de fora e não some: ele está escrito na lista de onde se
  // clicou, e quem precisa dele já sabe onde procurá-lo. O que não pode é ser a
  // única coisa escrita — «mostra o IP de conexão, algo que é pouco usual para o
  // usuário comum».
  //
  // Sem nome guardado, o endereço volta a ser o nome: um servidor onde nunca se
  // esteve não tem outro, e uma caixa que dissesse `ENTRAR EM` e mais nada seria
  // pior que um endereço.
  const chamado = (nome ?? "").trim() || alvo;
  if (ligar) {
    abrirConfirmacao(
      "Ligar",
      consequenciaDeLigar(daqui, chamado, noMeuServidor),
      `Ligar para ${chamado}`,
      () => trocarDeServidor(alvo, apelido, { nome: chamado }),
    );
    return;
  }
  abrirConfirmacao(
    "Trocar de servidor",
    consequenciaDeTrocar(daqui, chamado, noMeuServidor),
    `Entrar em ${chamado}`,
    typeof entrarDepois === "function"
      ? async () => {
        await ejetar();
        await entrarDepois();
      }
      : () => trocarDeServidor(alvo, apelido),
  );
}

/**
 * O mesmo, para o `+`: a entrada, sem destino escolhido.
 *
 * Desde a Interface 2.0 quem chama é o «Criar um servidor» da janela do `+`
 * com a ponte de uma sessão só (`criarUmServidor`, em `camada-servidores.js`):
 * criar é hospedar, e hospedar daqui é sair deste. `depois` é o que vem com a
 * pessoa já na entrada (a tela de hospedar).
 */
async function pedirAEntrada(depois = null) {
  const daqui = nomeDesteServidor();
  const noMeuServidor = await estouNoMeuServidor();
  abrirConfirmacao(
    "Entrar em outro servidor",
    consequenciaDeIrParaAEntrada(daqui, noMeuServidor),
    `Sair de ${daqui}`,
    async () => {
      await sairDoServidorParaAEntrada();
      if (typeof depois === "function") depois();
    },
  );
}

/**
 * Troca de servidor: sai deste e entra naquele.
 *
 * Desconectar-e-conectar, nesta ordem, porque é o que o produto tem: `Session`
 * guarda **um** `Connection` e `connect` devolve `AlreadyConnected` enquanto houver
 * um. Não há troca atômica a inventar aqui — a troca *é* isto.
 *
 * E ela passa pela tela de entrada de propósito, em vez de conectar por baixo
 * com a sessão ainda na frente. O caminho da entrada já sabe fazer tudo o que
 * pode dar errado: a etapa da chegada aparece enquanto ela acontece, uma batida
 * que fica pendente na portaria tem tela própria, e a recusa vira a linha
 * vermelha de `#boot-erro`. Conectando por trás da sessão, cada uma dessas
 * coisas seria escrita numa tela escondida — e quem apertasse um servidor que
 * não responde ficaria olhando o servidor anterior, que já caiu.
 *
 * O apelido é o do histórico, e não o desta sessão: é com aquele nome que esta
 * pessoa entrou naquele servidor da última vez.
 */
async function trocarDeServidor(alvo, apelido, ligacao = null) {
  await ejetar();
  // **O convite do servidor anterior fica para trás**, e sem esta linha a troca
  // simplesmente não funcionava.
  //
  // `limparConvite` já existia, e o comentário dela já descrevia este defeito
  // com todas as letras: «o token vale para o servidor daquele link; deixá-lo
  // para trás numa troca de endereço manda a credencial de um servidor para
  // outro, que a recusa». Ela só era chamada quando alguém esvaziava o campo à
  // mão — e quem entra por link nunca esvazia.
  //
  // O sintoma é cruel de depurar porque a recusa fala da coisa errada:
  // «credencial recusada» num servidor que não pediu credencial nenhuma.
  // Os valores vão por argumento desde a 0.9.0: a entrada não tem mais campos
  // para carregá-los. Ver `conectar` em `tela-boot.js`. Numa ligação, o nome de
  // quem é chamado vai junto (tarefa 28 da F7).
  await conectar(alvo, apelido, undefined, null, ligacao);
}

/**
 * Sai para a entrada com o campo do endereço vazio.
 *
 * A diferença entre o `+` e o `DESCONECTAR` era do formulário: quem desconecta
 * costuma voltar ao mesmo lugar e o endereço continuava no campo; quem apertou
 * «conectar a outro servidor» já disse que não é aquele.
 *
 * **A entrada da 0.9.0 não tem campo**, e a distinção mudou de forma: os dois
 * caminhos voltam à mesma tela, e quem quer outro servidor abre o diálogo de
 * conhecidos — onde escolher outro é apertar uma linha, e não apagar um
 * endereço que alguém deixou ali.
 *
 * **O nome era `sairParaAEntrada`, e `tela-fim.js` tem uma função homônima.**
 * Os catorze scripts desta janela dividem um escopo global só, e duas
 * `function` de mesmo nome em arquivos diferentes não são erro nenhum para o
 * navegador: a que carrega depois vence, calada. `tela-fim.js` carrega depois,
 * então esta aqui estava **morta**, e quem rodava no lugar dela era a de fechar
 * o cartão de sessão encerrada — que não esconde `#tela-sessao` nem passa por
 * `ejetar`. Quem apertasse o `+` numa sessão viva saía sem sair.
 */
async function sairDoServidorParaAEntrada() {
  await ejetar();
  // **Quase nada a limpar.** O token do convite não sobrevive a lugar nenhum
  // desde a 0.9.0: ele viaja como argumento de `conectar`, dentro da mesma
  // chamada em que é lido, e não há campo nem variável que o guarde entre uma
  // conexão e a seguinte. Havia um `limparConvite()` aqui, e ele não existia
  // mais. O que sobra é o **texto** ainda não usado da janela do `+` (o
  // rascunho que fechar a janela guarda, Interface 2.0): ele era desta visita,
  // e sai junto com ela.
  if (typeof esquecerORascunhoDoConvite === "function") esquecerORascunhoDoConvite();
}

/**
 * Esquece o que a sessão que acabou deixou nesta janela. F1-vazamento.
 *
 * O estado de topo deste arquivo é da sessão, e as chaves dele são números que
 * o servidor dá: o canal 1 de um servidor não é o canal 1 de outro, nem o anexo
 * 11. Nada o esvaziava ao sair, e o rascunho escrito no canal 1 de um servidor
 * aparecia no campo do canal 1 do seguinte — com uma prévia de imagem de lá
 * junto. A revisão da rodada 1 achou mais: o arquivo escolhido em A ia junto da
 * primeira mensagem de B, a conversa de A aparecia em B, e o UPTIME de B
 * contava desde A.
 *
 * **É o único lugar que esquece.** Chamada pelas duas saídas — `ejetar` (SAIR
 * DO SERVIDOR) e `limparSessaoEncerrada`, em `tela-fim.js`, que o RECONECTAR e a
 * volta à entrada atravessam —, e nenhuma delas zera nada por conta própria:
 * um estado zerado solto numa saída e não na outra foi o M-1 e o M-2. A
 * reconexão automática da bateria interna não passa por aqui: ela é a mesma
 * sessão, e não perde nada.
 *
 * O guarda `todo_estado_de_topo_da_sessao_e_esquecido_ao_sair` lê todo `let` e
 * todo `const` que guarda coisas no topo deste arquivo, e cobra cada um aqui. Um
 * novo entra nesta função, ou entra no guarda como exceção com o motivo
 * escrito.
 */
function esquecerOEstadoDaSessao() {
  // O exemplo do campo («Escrever em #geral») é do canal deste servidor: volta
  // ao de fábrica, a não ser que um MOD tenha escrito o dele.
  const campoDoExemplo = $("campo-mensagem");
  if (campoDoExemplo && exemploEscrito !== null && campoDoExemplo.placeholder === exemploEscrito) {
    campoDoExemplo.placeholder = EXEMPLO_DE_FABRICA;
  }
  exemploEscrito = null;
  // Os detalhes técnicos fecham com o servidor, e o foco não volta a um botão
  // dele.
  $("telemetria")?.removeAttribute("data-aberta");
  quemAbriuOsDetalhes = null;
  // Se o servidor é desta máquina é pergunta de um servidor: o próximo pergunta de novo.
  hospedagemDaCabeca = { chave: null, guardado: null, codigo: null };
  retratoDaCabeca = null;
  iconeAnimadoDaCabeca = { hash: null, uri: null };
  // Quem falou por último é de um servidor (a escolha das capas animadas); a
  // marca do quadro agendado volta junto.
  falouPorUltimo.clear();
  capasAgendadas = false;
  // A troca de chamada que trouxe a voz para este servidor: o aviso de recusa
  // que a completa é deste servidor, e o seguinte não a herda.
  trocaDeChamada = null;
  // A ficha de uma pessoa é deste servidor: fecha, e quem estava na lista sai.
  fecharFichaDaPessoa({ devolverOFoco: false });
  pessoasDaLista.clear();
  fichaAberta = { id: null, focoAntes: null, conectada: false };
  // O `atualizar()` que um evento deixou para o próximo quadro: ele pediria o
  // retrato depois da saída. O quadro pendente também é recurso.
  if (quadroDaAtualizacao) cancelAnimationFrame(quadroDaAtualizacao);
  quadroDaAtualizacao = 0;
  // As chaves da lista reconciliada (`reconciliarALista`): a pessoa 3 de um
  // servidor não é a do seguinte, e a primeira lista da sessão nasce com nós
  // novos, sem herdar linha nem cartão de MOD da que acabou.
  chaveNaLista = new WeakMap();
  identidadesApresentadas = Object.create(null);
  modDoMarcador = new WeakMap();
  nosDeModNaLista = new WeakSet();
  abertoPedido = new WeakMap();
  // A resposta ou a edição em andamento é de uma mensagem do servidor que
  // ficou para trás, e a lista do `@` é das pessoas dele.
  modoDeCompor = null;
  desenharOModoDeCompor();
  fecharAsMencoes();
  mencaoDispensada = null;
  mensagemApontada = null;
  mesaDeTextoNoServidor = false;
  rascunhos.clear();
  previas.clear();
  previasFechadas.clear();
  previasRecolhidas.clear();
  previasDeLink.clear();
  // Os volumes lidos, e a leitura deles que ainda estiver em voo (M-3).
  esquecerVolumes();
  // O que se desenhou e a Linha em que se estava.
  desenhado = null;
  idDoRetratoLocal = null;
  linhaAberta = null;
  // E o que estava escrito no campo (rodada 2 do lote I-b). A Linha da sessão
  // seguinte vem do retrato (`desenharCanais`), sem restaurar nada, e o texto
  // que ficou no campo em A ia no primeiro Enter em B — ou virava, no primeiro
  // clique noutra Linha, rascunho de B. Com nenhuma Linha aberta, restaurar é
  // esvaziar, e é ele que acerta também a altura do campo e a conta de bytes.
  restaurarRascunho();
  // O termo da busca. As duas saídas já o zeram por `encerrarBusca`, que avisa
  // também o Rust; aqui ele vale por si, como todo o resto desta função.
  $("campo-busca").value = "";
  // A conversa e a revisão dela (M-1 da rodada 1). A revisão do próximo
  // servidor começa do zero, e guardar a do anterior fazia a primeira
  // sincronização concluir que nada mudou quando as duas coincidiam: a tela
  // abria com a conversa de outro servidor. Antes de `limparBusca`, que redesenha.
  mensagens = [];
  revisaoDesenhada = null;
  // O FORA DO AR, pelo mesmo motivo: os membros são de um servidor, e a revisão
  // do seguinte começa do zero.
  foraDoAr = [];
  revisaoDoForaDoAr = null;
  // O que cada retrato recalcula, e que até o primeiro dele seria do anterior:
  // a permissão de tirar mensagem, os lugares de uma sala nova (copiados de uma
  // sala daquele servidor), a trilha desenhada e o anúncio de troca de
  // aparelho, cuja conta é da voz que acabou.
  podeRemoverMensagem = false;
  lugaresDeUmaSalaNova = null;
  trilhaDesenhada = null;
  // O VOLTAR AO MEU SERVIDOR da trilha diz onde **esta** sessão está (noutro
  // servidor); a seguinte o relê com o histórico (`recarregarTrilha`).
  meuServidorNaTrilha = null;
  trocasDeAparelhoVistas = null;
  ateQuandoAnunciarOAparelho = 0;
  // Os dois que se esquecem com o que anda junto: o retrato e a revisão dele,
  // e os casamentos da busca com o cursor e o contador.
  esquecerRetratos();
  // E os perfis oficiais da sessão que acabou (`perfis.js`): a próxima relê.
  if (typeof esquecerOsPerfis === "function") esquecerOsPerfis();
  limparBusca();
  // O arquivo escolhido e a subida dele (I-1 da rodada 1). Sem isto, o arquivo
  // escolhido para um servidor ficava na caixa, e o primeiro Enter no seguinte
  // o mandava junto com o que se escrevesse lá.
  tirarAnexo();
  // O relógio e o endereço (M-2 da rodada 1): um uptime que sobrevive à sessão
  // conta o tempo passado noutro servidor — e, sem o zero, o primeiro quadro da
  // seguinte não relê a trilha —, e um endereço que sobrevive põe no cabeçalho
  // do próximo a porta do anterior. O RECONECTAR não perde o dele: `mostrarFim`
  // o copiou para `alvoDoFim` antes.
  comecoDaSessao = null;
  alvoDoServer = null;
  // E a conversa desenhada, por último (M-1 da rodada 1): com a tela escondida,
  // `limparBusca` acima não redesenha, e a lista de A ficava à vista no
  // instante em que B aparecia. Sem lista, também não há desenho pendente.
  $("lista-mensagens").replaceChildren();
  mensagensPorDesenhar = false;
  // O palco (`palco-imagem.js`): a imagem, o decodificador e a escolha de
  // transmissão eram desta sessão. Sem isto, a sessão seguinte herdava a
  // escolha, e o VER da mesma transmissão não pedia nada (a tela que some
  // depois de reconectar o servidor inteiro).
  if (typeof esquecerOPalco === "function") esquecerOPalco();
  // A linha «ficou para trás» é da sessão que saiu: com a vista vazia, some.
  if (typeof desenharALinhaDaQueda === "function") desenharALinhaDaQueda();
}

/**
 * Ejeta e volta para a tela de entrada, sem fechar o programa.
 *
 * **Desmonta só a sessão desta janela** (tarefa 19 da F7): as hospedagens ficam
 * de pé, e o servidor que esta janela hospeda continua no ar com quem estiver
 * nele. Quem quer derrubá-lo aperta PARAR DE HOSPEDAR (`camada-hospedagem.js`).
 * Por isso o link da porta também fica: ele continua levando a algum lugar.
 */
async function ejetar() {
  // **Encerrar vem primeiro, e o `disconnect` depois** — etapa E2, §5 do
  // contrato de API própria: «revogar a geração: a partir desse ponto, nenhum
  // novo efeito daquela instância é admitido, mesmo que mensagens já estejam na
  // fila».
  //
  // A ordem estava invertida, e o custo era uma janela aberta. `disconnect` é
  // um `await` sobre a ponte (ele derrubava a hospedagem e esperava a porta
  // voltar, antes da tarefa 19 da F7), e leva o tempo que levar. Durante ele a sessão ainda era a de pé para esta
  // janela — então uma mensagem de worker que chegasse ali desenhava, pedia ao
  // servidor e escrevia tema, tudo depois de a pessoa ter apertado sair.
  //
  // Encerrando antes, a janela para de admitir efeito no instante do gesto, e o
  // `disconnect` passa a ser só a metade nativa da mesma saída.
  //
  // **`disconnect` continua sendo esperado**, e não disparado e esquecido: a
  // entrada que aparece depois dele pergunta pelas hospedagens, e tem de ouvir
  // a resposta de depois da saída.
  encerrarOAmbienteDosMods();
  await invoke("disconnect");
  $("tela-sessao").hidden = true;
  $("tela-fim").hidden = true;
  $("tela-boot").hidden = false;
  esvaziarBarraDoServidor();
  esquecerOEstadoDaSessao();
  $("bateria").hidden = true;
  // A moderação pela mesma razão que a bateria: aberta, ela voltaria por cima
  // da próxima sessão com um ato armado sobre alguém do servidor anterior.
  abandonarModeracao();
  // O veredito era sobre a chave daquela sessão. Deixá-lo aceso sobre a
  // próxima seria dizer de um servidor o que se apurou de outro.
  mostrarVeredito(null);
  // A faixa de fone pela mesma razão: não dispensada, ela reaparecia sobre o
  // servidor seguinte. A marca fica — o aviso é desta execução —, então ela não
  // volta a acender na próxima sala.
  $("aviso-fone").hidden = true;
  // A do áudio que não abriu também: ela é da sala daquela sessão, e o primeiro
  // quadro da próxima a redesenha do estado dela.
  $("aviso-audio").hidden = true;
  // E a do microfone por voz, pela mesma razão: ela é da sala em que se estava.
  $("aviso-microfone").hidden = true;
  // E a da chamada tirada por outro aparelho, com a pergunta, se aberta.
  if (typeof esquecerAChamadaTirada === "function") esquecerAChamadaTirada();
  document.body.classList.remove("na-bateria");
  // A gaveta pela mesma razão que a moderação: aberta, ela voltaria por cima
  // da próxima sessão com a lista de salas da anterior ainda desenhada.
  alternarCanais(false);
  // O snapshot desenhado, a Linha aberta, a conversa, o relógio e o endereço
  // saíram daqui para `esquecerOEstadoDaSessao`, que as duas saídas chamam:
  // zerados só aqui, eles passavam pela outra (M-1 e M-2 da rodada 1).
  //
  // Fecha a barra, e não só zera o termo: aberta, ela abriria a próxima sessão
  // já com o cursor num campo de busca sobre uma conversa que não existe.
  await alternarBusca(false);
  // **Nada a limpar.** O token do convite não sobrevive a lugar nenhum desde a
  // 0.9.0: ele viaja como argumento de `conectar`, dentro da mesma chamada em
  // que é lido, e não há campo nem variável que o guarde entre uma conexão e a
  // seguinte. Havia um `limparConvite()` aqui, e ele não existia mais.
  // **Nada a apagar.** Os três blocos do boot eram do formulário da entrada
  // antiga, que os acendia conforme a conexão subia; a entrada da 0.9.0 tem uma
  // leitura fixa, que é o que o produto é e não o que ele está fazendo. Havia um
  // `subsistemas("", "·")` aqui, e ele não existia mais.
  // **Nada a redesenhar.** A lista de visitados virou o diálogo `ONDE VOCÊ JÁ
  // ESTEVE`, que a desenha quando abre — então ela já nasce em dia, e não há
  // como ficar velha enquanto está fechada. Havia um `desenharVisitados()`
  // aqui, e ele não existia mais.
  // E o teclado sai junto. Sem isto o foco fica no `<body>`: quem apertou
  // DESCONECTAR com a tecla volta para a entrada tendo de tabular a tela toda
  // até o campo de endereço, que é a única coisa que se faz nela.
  abrirTela("tela-boot");
}

/** Zera o campo, o cursor no Rust e o realce. */
async function encerrarBusca() {
  $("campo-busca").value = "";
  await invoke("busca_limpar");
  limparBusca();
}

/**
 * Abre ou fecha a barra de busca.
 *
 * Ela ficava aberta o tempo todo, gastando 40px da coluna em toda sessão para
 * uma coisa que se faz uma vez por hora. O v3 põe um `BUSCAR` rotulado no
 * cabeçalho da Linha, e a tecla `/` continua valendo — as duas portas levam
 * aqui.
 *
 * Fechar encerra a busca de verdade, e não só esconde: um realce aceso atrás de
 * uma barra fechada é a tela afirmando um termo que ninguém consegue mais ler
 * nem mudar.
 */
async function alternarBusca(abrir) {
  const barra = $("form-busca");
  const querAbrir = abrir ?? barra.hidden;
  const devolver = !barra.hidden && !querAbrir && CASCA.modaisDoServidor;
  barra.hidden = !querAbrir;
  $("botao-buscar").setAttribute("aria-expanded", querAbrir ? "true" : "false");
  if (querAbrir) {
    $("campo-busca").focus();
    return;
  }
  if (devolver && focavel($("botao-buscar"))) $("botao-buscar").focus({ preventScroll: true });
  await encerrarBusca();
}

// --------------------------------------------------------------------- busca

/**
 * Reagrupa os casamentos por mensagem, que é como o desenho os alcança.
 *
 * O cursor — qual das ocorrências está selecionada, e a regra de dar a volta nas
 * pontas — vive no Rust. Aqui não há decisão nenhuma sobre busca.
 */
function guardarCasamentos(estado) {
  casamentosPorMensagem = new Map();
  for (const casamento of estado.casamentos) {
    const lista = casamentosPorMensagem.get(casamento.message) ?? [];
    lista.push(casamento);
    casamentosPorMensagem.set(casamento.message, lista);
  }
  ocorrenciaAtual =
    estado.atual && estado.ordinal !== null && estado.ordinal !== undefined
      ? { indice: estado.atual.message, ordinal: estado.ordinal }
      : null;
}

function desenharBusca(estado) {
  // `[0/0]` e não vazio: "não achei" é informação, e um contador que some
  // parece uma busca que não rodou.
  $("busca-contador").textContent = `[${estado.posicao}/${estado.total}]`;
  guardarCasamentos(estado);
  desenharMensagens();
  if (estado.atual) {
    // A ocorrência, e não a mensagem. Rolar até a mensagem punha na tela a
    // linha certa e nada dentro dela: numa mensagem que casa três vezes,
    // avançar duas vezes rolava para o mesmo lugar e mexia só no algarismo.
    //
    // O recurso é pelo `data-mensagem` e não mais pelo lugar entre os filhos:
    // a lista ganhou divisores de dia, e cada divisor empurraria essa conta em
    // um — caladamente, e só para as mensagens depois dele.
    const alvo =
      $("lista-mensagens").querySelector(".realce-atual") ??
      $("lista-mensagens").querySelector(`[data-mensagem="${estado.atual.message}"]`);
    alvo?.scrollIntoView({ block: "center" });
  }
}

function limparBusca() {
  casamentosPorMensagem = new Map();
  ocorrenciaAtual = null;
  $("busca-contador").textContent = "";
  desenharMensagens();
}

/** Há uma busca de pé? */
function buscaAtiva() {
  return $("campo-busca").value.trim() !== "";
}

/**
 * Solta os casamentos antes de um redesenho que troca a lista.
 *
 * `atualizar()` repinta com o que estiver no mapa, e só uma volta de IPC depois
 * é que `refazerBusca` conserta — mas o quadro do meio chega a aparecer,
 * acendendo trechos das mensagens erradas. Soltar antes troca um realce errado
 * visível por nenhum realce durante um quadro.
 */
function soltarCasamentos() {
  casamentosPorMensagem = new Map();
  ocorrenciaAtual = null;
}

/**
 * Refaz a busca sobre o histórico que está na tela agora.
 *
 * Obrigatório sempre que a lista desenhada mudar de forma — abrir outra Linha,
 * entrar ou sair de uma sala de voz, uma mensagem editada ou apagada. Ao contrário do
 * `connection`, que recalcula o realce a partir do termo a cada desenho
 * (`seele-tui::ui`) e só guarda o cursor, esta janela guarda os deslocamentos
 * que vieram do Rust; sem um ponto de invalidação eles passariam a acender
 * trechos de mensagens que não são mais aquelas, com `[n/m]` contando uma
 * conversa que saiu da tela.
 *
 * O termo continua. O que se recalcula é todo o resto.
 */
async function refazerBusca() {
  const termo = $("campo-busca").value;
  if (termo.trim() === "") {
    await invoke("busca_limpar");
    limparBusca();
    return;
  }
  try {
    desenharBusca(await invoke("buscar", { termo }));
  } catch (falha) {
    // Sem sessão não há histórico para buscar. Não é erro de ninguém.
    if (falha !== "NotConnected") console.warn("buscar:", falha);
  }
}

// ------------------------------------------------ a janela estreita, e a ordem
//
// Quando a janela não cabe nas quatro colunas, alguma delas tem de sair — e a
// ordem em que saem é a decisão, não o fato de saírem.
//
// 1. A faixa de pessoas recolhe primeiro. Não é onde se trabalha, e o que ela
//    mostra não sai da tela com ela: a coluna ao lado — que só cede no ponto
//    seguinte — lista quem está em cada sala, e a tela de chamada tem a sala
//    ocupada em cartões, a um botão do cabeçalho.
// 2. A coluna de salas e canais vira gaveta depois. Ela é navegação — algo que
//    se usa para chegar a um canal e não enquanto se lê o que está nele.
// 3. A conversa nunca é a primeira a apertar. Ela é o painel em que se passam
//    horas, e o único desta tela em que a largura muda o que cabe numa linha.
//
// A folha faz (1) e (2) sozinha; o que mora aqui é a porta da gaveta, porque
// uma sobreposição que se abre sem controle nenhum é uma coluna que sumiu.

/**
 * O botão que abre a gaveta de salas e canais.
 *
 * Escrito aqui e não na marcação porque ele só existe por causa do que a folha
 * faz com a largura, e as duas metades têm de morrer juntas no dia em que a
 * gaveta sair. Ele mora na navegação da sessão, que continua acessível no chat
 * e na chamada. A folha o esconde quando a coluna já está visível.
 */
const botaoDeCanais = elemento("button", "linha-canais", "Canais");
botaoDeCanais.type = "button";
botaoDeCanais.setAttribute("aria-expanded", "false");
botaoDeCanais.title = "as salas de voz e os canais de texto";
const navegacaoCompacta = elemento("nav", "sessao-navegacao");
navegacaoCompacta.setAttribute("aria-label", "Painéis do servidor");
$("tela-sessao").querySelector(".paineis")?.before(navegacaoCompacta);
navegacaoCompacta.append(botaoDeCanais);
botaoDeCanais.textContent = "Salas e canais";
document.querySelector(".painel-canais").id = "painel-canais";
botaoDeCanais.setAttribute("aria-controls", "painel-canais");

/**
 * Abre ou fecha a gaveta.
 *
 * Fechada, a coluna sai com `display: none` e não deslocada para fora da tela:
 * fora da tela ela continua no caminho do teclado, e tabular por trinta botões
 * invisíveis para chegar ao campo de mensagem é pior do que não ter a coluna.
 *
 * O foco acompanha, nos dois sentidos. Abrir uma sobreposição e deixar o foco
 * atrás dela é abrir para quem enxerga e para mais ninguém; fechá-la sem
 * devolver o foco larga quem usa o teclado no começo da tela.
 */
function alternarCanais(abrir) {
  const tela = $("tela-sessao");
  // No Ramal os canais já estão fixos na grade. Uma gaveta invisível
  // consumiria o Escape destinado à janela aberta pelo menu do servidor.
  if (tela.dataset?.moldura === "ramal") return;
  const aberta = tela.dataset.canais === "abertos";
  const querAbrir = abrir ?? !aberta;
  if (querAbrir === aberta) return;
  if (querAbrir) {
    alternarPessoas(false);
    tela.dataset.canais = "abertos";
    botaoDeCanais.setAttribute("aria-expanded", "true");
    $("lista-voice_rooms").querySelector("button")?.focus();
    return;
  }
  // O foco volta para o botão só quando ele estava **dentro** da gaveta, que é
  // quando fechá-la o deixaria em lugar nenhum. Devolvê-lo sempre roubaria o
  // clique de quem fechou a gaveta apontando para o campo de mensagem.
  const perdido = document
    .querySelector(".painel-canais")
    ?.contains(document.activeElement);
  delete tela.dataset.canais;
  botaoDeCanais.setAttribute("aria-expanded", "false");
  if (perdido) botaoDeCanais.focus();
}

botaoDeCanais.addEventListener("click", () => alternarCanais());

/**
 * A porta da gaveta de pessoas.
 *
 * Ela nasce pelo mesmo motivo que a de canais e morre pelo mesmo: existe
 * porque a folha recolhe a faixa de pessoas abaixo de 1240px, e a folha a
 * esconde acima disso.
 *
 * **Por que ela faltava.** A ordem de recolher está escrita acima e continua
 * certa: a faixa não é onde se trabalha. O que estava errado era a segunda
 * metade da frase — «o que ela mostra não sai da tela com ela». A coluna de
 * salas lista quem está **em sala**; ela não lista quem está no servidor fora
 * delas, e não mostra o sinal por pessoa, que `specs/07` chama de elemento
 * assinatura deste produto. Nas duas, a faixa era o único lugar.
 */
const botaoDePessoas = elemento("button", "linha-pessoas", "Pessoas");
botaoDePessoas.type = "button";
botaoDePessoas.setAttribute("aria-expanded", "false");
botaoDePessoas.title = "Quem está aqui e a qualidade da conexão de cada um";
navegacaoCompacta.append(botaoDePessoas);
document.querySelector(".painel-pessoas").id = "painel-pessoas";
botaoDePessoas.setAttribute("aria-controls", "painel-pessoas");

/** Abre ou fecha a gaveta de pessoas. Espelho de `alternarCanais`. */
function alternarPessoas(abrir) {
  if (CASCA.modaisDoServidor) return CASCA.modaisDoServidor.pessoas(abrir);
  const tela = $("tela-sessao");
  const aberta = tela.dataset.pessoas === "abertas";
  const querAbrir = abrir ?? !aberta;
  if (querAbrir === aberta) return;
  if (querAbrir) {
    alternarCanais(false);
    tela.dataset.pessoas = "abertas";
    botaoDePessoas.setAttribute("aria-expanded", "true");
    $("lista-roster").querySelector("button")?.focus();
    return;
  }
  const perdido = document
    .querySelector(".painel-pessoas")
    ?.contains(document.activeElement);
  delete tela.dataset.pessoas;
  botaoDePessoas.setAttribute("aria-expanded", "false");
  if (perdido) botaoDePessoas.focus();
}

botaoDePessoas.addEventListener("click", () => alternarPessoas());

// Tocar na conversa fecha a gaveta, porque tocar na conversa é o que se faz
// depois de escolher onde falar. `pointerdown` e não `click`: com o clique, o
// primeiro toque na coluna de baixo só fechava a gaveta e o segundo é que
// chegava ao campo.
document
  .querySelector(".painel-linha")
  ?.addEventListener("pointerdown", () => { alternarCanais(false); alternarPessoas(false); });

// ------------------------------------------------------------------- ligação

$("form-busca").addEventListener("submit", (evento) => evento.preventDefault());

$("campo-busca").addEventListener("input", refazerBusca);

$("busca-proxima").addEventListener("click", async () =>
  desenharBusca(await invoke("busca_andar", { adiante: true })),
);
$("busca-anterior").addEventListener("click", async () =>
  desenharBusca(await invoke("busca_andar", { adiante: false })),
);
$("botao-buscar").addEventListener("click", () => alternarBusca());
$("busca-fechar").addEventListener("click", () => alternarBusca(false));
$("form-mensagem").addEventListener("submit", enviar);

// Colar imagem anexa. Na janela e não só no campo: quem copia uma captura de
// tela e aperta Ctrl+V raramente clicou no campo antes, e exigir o clique faria
// o gesto falhar exatamente na primeira vez que a pessoa o tenta.
window.addEventListener("paste", (evento) => {
  if ($("tela-sessao").hidden) return;
  colarImagem(evento).catch((falha) => console.warn("colar:", falha));
});

// **Enter manda, e este ouvinte existe para que isso não dependa da forma do
// formulário.**
//
// A nota ao lado do campo diz «Enter também envia», e até aqui essa promessa
// vinha inteira do *envio implícito* do navegador — o comportamento que faz um
// `<form>` mandar sozinho ao apertar Enter. Ele funciona, e tem pré-condições:
// **exatamente um** campo de texto, e um botão de submissão habilitado ou
// nenhum. Duas coisas sobre a forma do formulário, que mudam quando alguém
// mexe na barra de compor.
//
// **Registro de um erro meu, porque ele mudaria a leitura desta linha.** Este
// ouvinte nasceu de um pedido que eu li errado: entendi «Enter não envia» onde
// o pedido era «tire o botão ENVIAR, já que Enter envia». Enter sempre
// funcionou. Escrevi aqui, e num commit, que havia um defeito relatado em
// campo — não havia, e a frase saiu.
//
// O ouvinte fica porque o pedido de verdade é o que o torna necessário: com o
// botão ENVIAR removido, a promessa passa a se apoiar só na regra do «um campo
// de texto», e o próximo campo acrescentado a esta barra a apagaria sem tocar
// na frase que a faz.
//
// `isComposing`: quem digita com IME — japonês, coreano, chinês — usa Enter
// para confirmar a palavra que está montando. Mandar ali cortaria a frase no
// meio, e a tecla que confirma viraria a tecla que erra.
//
// `CASCA.enterEnvia` (P8, em `base.js`): no celular o Return quebra a fileira, e
// só o ENVIAR envia. O teclado do aparelho não tem Shift+Enter, e uma mensagem
// de duas fileiras não teria como ser escrita.
//
// **Antes do Enter, as teclas da mesa de texto da 1.0**, na ordem do que está
// mais por cima: a lista do `@` (setas, Enter ou Tab escolhe, Esc fecha); o
// Esc que cancela a resposta ou a edição; e a seta para cima no campo vazio,
// que edita a última mensagem própria. Cada uma para a tecla aqui
// (`stopPropagation`): o Esc que fecha a lista não fecha também a gaveta de
// canais, que é o ouvinte da janela.
$("campo-mensagem").addEventListener("keydown", (evento) => {
  if (teclaNasMencoes(evento)) {
    evento.preventDefault();
    evento.stopPropagation();
    return;
  }
  if (evento.key === "Escape" && modoDeCompor && !evento.isComposing) {
    evento.preventDefault();
    evento.stopPropagation();
    cancelarOModoDeCompor();
    return;
  }
  if (
    evento.key === "ArrowUp" && !evento.isComposing && !evento.shiftKey && !evento.altKey &&
    !evento.ctrlKey && !evento.metaKey && !modoDeCompor && $("campo-mensagem").value === "" &&
    mesaDeTextoNoServidor
  ) {
    evento.preventDefault();
    if (!editarAUltimaPropria()) anunciar(FRASES_DA_CONVERSA.semMensagemParaEditar);
    return;
  }
  if (evento.key !== "Enter" || evento.shiftKey || evento.isComposing) return;
  if (!CASCA.enterEnvia) return;
  evento.preventDefault();
  enviar(evento);
});

// A lista do `@` acompanha o cursor, e não só o que se digita: andar com a
// seta para dentro de um `@apelido` já escrito a reabre, e sair dele a fecha.
for (const quando of ["keyup", "click"]) {
  $("campo-mensagem").addEventListener(quando, (evento) => {
    if (quando === "keyup" && ["ArrowUp", "ArrowDown", "Enter", "Tab", "Escape"].includes(evento.key)) return;
    atualizarAsMencoes();
  });
}
// O campo perde o foco e a lista sai: uma lista aberta sobre a conversa sem
// ninguém escrevendo é uma lista esquecida. O clique numa opção não tira o
// foco (o `mousedown` dela é impedido, abaixo). **Um instante depois, e só se
// o foco não voltou**: num navegador de toque que tire o foco antes do clique,
// fechar na hora apagaria a opção debaixo do dedo, e o toque não escolheria
// ninguém — `escolherAMencao` devolve o foco ao campo, e a lista já fechou.
$("campo-mensagem").addEventListener("blur", () => {
  setTimeout(() => {
    if (document.activeElement !== $("campo-mensagem") && document.activeElement !== $("mencoes-lista")) {
      fecharAsMencoes();
    }
  }, 150);
});
$("mencoes-lista").addEventListener("mousedown", (evento) => evento.preventDefault());
$("mencoes-lista").addEventListener("click", (evento) => {
  const opcao = evento.target.closest?.("li[data-mencao]");
  if (opcao) escolherAMencao(Number(opcao.dataset.mencao));
});

$("compor-modo-cancelar").addEventListener("click", () => {
  if (modoDeCompor) {
    cancelarOModoDeCompor();
    return;
  }
  // A faixa só com um aviso (a mensagem saiu da conversa): o botão a dispensa.
  desenharOModoDeCompor();
  $("campo-mensagem").focus();
});

// Responder, editar e ir para a citada, por delegação: a conversa é
// reconciliada, o botão é o mesmo nó de um quadro ao seguinte, e quem diz de
// qual mensagem se trata é o `data-*` de agora.
$("lista-mensagens").addEventListener("click", (evento) => {
  const alvo = evento.target.closest?.("button[data-responder], button[data-editar], button[data-citada]");
  if (!alvo) return;
  if (alvo.dataset.citada) {
    irParaACitada(Number(alvo.dataset.citada));
    return;
  }
  const original = mensagemDeId(alvo.dataset.responder ?? alvo.dataset.editar);
  if (!original) return;
  if (alvo.dataset.editar) editarA(original);
  else responderA(original);
});

/**
 * O campo cresce com o que se escreve, até um teto.
 *
 * U17 pediu «suporte declarado a texto multilinha», e um `<textarea rows="1">`
 * que não cresce é multilinha só no papel: quem escreve três linhas vê uma e
 * rola dentro de uma caixa de trinta pixels.
 *
 * O teto existe porque a barra dividiria a tela com a conversa: um campo que
 * cresce sem limite empurra para fora justamente o que se está respondendo.
 * `scrollHeight` depois de zerar a altura é a medida do conteúdo — sem zerar,
 * ela nunca diminui.
 */
let campoPrecisaMedir = false;
function cresceOCampo() {
  const campo = $("campo-mensagem");
  // Durante a medida, "auto" encolhe o campo até uma linha. Reserve a
  // altura anterior na caixa para que essa mudança passageira não role
  // o histórico. Só a altura definitiva deve deslocar a última mensagem.
  const caixa = campo.parentElement;
  caixa.style.setProperty("--altura-em-medicao", campo.style.height);
  campo.style.height = "auto";
  // Oculto não tem scrollHeight: mantenha a altura automática até ficar visível.
  if (campo.scrollHeight > 0) {
    campoPrecisaMedir = false;
    campo.style.height = `${Math.min(campo.scrollHeight, 160)}px`;
  } else {
    campoPrecisaMedir = true;
    requestAnimationFrame(() => { if (campo.getClientRects().length) cresceOCampo(); });
  }
  caixa.style.removeProperty("--altura-em-medicao");
}

// Recalcula ao reaparecer ou mudar a largura, inclusive com rascunho multilinha.
if (typeof ResizeObserver !== "undefined") {
  let larguraDoCampo = -1;
  new ResizeObserver(([medida]) => {
    const largura = medida.contentRect.width;
    if (largura === larguraDoCampo && !campoPrecisaMedir) return;
    larguraDoCampo = largura;
    // A altura que ajustamos não realimenta o observador. Medir fora da entrega
    // também evita o ciclo de layout do WebKit quando o campo reaparece.
    if (largura > 0) requestAnimationFrame(cresceOCampo);
  }).observe($("campo-mensagem"));
}

$("campo-mensagem").addEventListener("input", () => {
  atualizarAsMencoes();
  cresceOCampo();
  // O rascunho é guardado a cada tecla, por canal: trocar de canal com algo
  // escrito apagava o que estava escrito. Ver `rascunhos`.
  guardarRascunho();
  // E o tamanho é medido em bytes, que é a unidade do contrato — ver
  // `medirOCorpo`. Um acento a mais derrubava a sessão inteira.
  medirOCorpo();
});

// Arrastar é o segundo jeito de escolher um arquivo, e não é mais o único: o
// botão ARQUIVO abre o seletor do sistema. Este ouvinte continua porque quem
// arrasta espera que arrastar funcione — não porque não haja alternativa.
//
// `listen()` não é chamada de JavaScript: é chamada de IPC ao plugin `event`, e
// todo comando de plugin passa pela ACL. `capabilities/janela.json` é o que faz
// esta linha ter efeito, e sem aquele arquivo isto aqui era um ouvinte escrito
// que nunca recebia nada. `tests/permissoes.rs` guarda essa metade.
listen("tauri://drag-drop", (evento) => {
  const caminhos = evento?.payload?.paths;
  if (!Array.isArray(caminhos) || caminhos.length === 0) return;
  // Fora desta tela, calado: quem está no Terminal servidor não largou o arquivo
  // aqui. Sem Linha aberta, **não** calado — o gesto foi nesta tela, e o
  // silêncio é indistinguível de defeito.
  if ($("tela-sessao").hidden) return;
  if (linhaAberta === null) {
    recusarAnexo("Abra um canal de texto antes de enviar arquivos");
    return;
  }
  // Um por vez, e o primeiro. Uma mensagem carrega um arquivo — o ADR 0027 dá
  // ao anexo uma linha por mensagem —, e pegar cinco calado deixaria quatro
  // deles sumindo sem explicação.
  if (caminhos.length > 1) anunciar("Só dá para enviar um arquivo por mensagem. Ficou o primeiro.");
  escolherAnexo(caminhos[0]);
});
$("anexo-tirar").addEventListener("click", tirarAnexo);
$("botao-anexar").addEventListener("click", abrirSeletorDeArquivo);
$("lista-mensagens").addEventListener("click", (evento) => {
  const salvar = evento.target.closest("button[data-anexo-salvar]");
  if (salvar) {
    salvarAnexo(Number(salvar.dataset.anexoSalvar));
    return;
  }
  // A prévia é buscada aqui e em nenhum outro lugar: no clique, e nunca na
  // rolagem nem no redesenho. Ver é baixar, e o teto de disco de quem hospeda
  // não pode virar banda de todo mundo por alguém abrir uma Linha.
  const fechar = evento.target.closest("button[data-anexo-fechar]");
  if (fechar) {
    previasFechadas.add(Number(fechar.dataset.anexoFechar));
    desenharMensagens();
    return;
  }
  const ver = evento.target.closest("button[data-anexo-previa]");
  if (ver) verPrevia(Number(ver.dataset.anexoPrevia));
  // A figura já baixada abre inteira (`visualizador.js`); não busca nada.
  const ampliar = evento.target.closest("button[data-anexo-ampliar]");
  if (ampliar) abrirVisualizador(Number(ampliar.dataset.anexoAmpliar));
});
invoke("pasta_de_downloads")
  .then((pasta) => {
    pastaDeDestino = pasta;
  })
  .catch((falha) => console.warn("pasta_de_downloads:", falha));
invoke("regras_de_previa")
  .then((regras) => {
    regrasDePrevia = regras;
  })
  .catch((falha) => console.warn("regras_de_previa:", falha));
invoke("dominios_de_gif")
  .then((dominios) => {
    dominiosDeGif = dominios;
  })
  .catch((falha) => console.warn("dominios_de_gif:", falha));
// Duas listas, um manipulador: as salas de voz e as Linhas ganharam cabeçalhos
// próprios (`B·03` e `B·04`) e deixaram de caber numa lista só.
$("lista-voice_rooms").addEventListener("click", alternarCanal);
/**
 * **Os detalhes técnicos** (a faixa `#telemetria`), abertos e fechados por
 * quem os pede: «Conexão boa», no painel da chamada e no cabeçalho dela. Fechar
 * devolve o foco a quem abriu.
 */
/** A folha da casca põe os detalhes técnicos atrás do estado do enlace? (`fidelidade-2.css`) */
function detalhesNoEnlace() {
  return getComputedStyle(document.documentElement).getPropertyValue("--seele-detalhes-no-enlace").trim() === "sim";
}

let quemAbriuOsDetalhes = null;
// O «Conexão boa» do painel da chamada abre a faixa onde a folha da casca diz
// que ela existe (`detalhesNoEnlace`, em `tela-chamada.js`); no celular os
// números estão na CHAMADA e em AJUSTES › CONEXÃO, e o botão só diz a conexão.
if (detalhesNoEnlace()) {
  $("painel-chamada-qualidade").setAttribute("aria-controls", "telemetria");
  $("painel-chamada-qualidade").setAttribute("aria-expanded", "false");
}
function alternarDetalhesTecnicos(abrir, quem = null) {
  const faixa = $("telemetria");
  if (!faixa) return;
  const aberta = abrir ?? !faixa.hasAttribute("data-aberta");
  faixa.toggleAttribute("data-aberta", aberta);
  for (const botao of document.querySelectorAll('[aria-controls="telemetria"]')) {
    botao.setAttribute("aria-expanded", aberta ? "true" : "false");
  }
  if (aberta) {
    quemAbriuOsDetalhes = quem;
    $("telemetria-fechar")?.focus({ preventScroll: true });
  } else if (quemAbriuOsDetalhes?.isConnected) {
    quemAbriuOsDetalhes.focus({ preventScroll: true });
    quemAbriuOsDetalhes = null;
  }
}
document.addEventListener("click", (evento) => {
  const botao = evento.target.closest('[aria-controls="telemetria"]');
  if (botao) alternarDetalhesTecnicos(null, botao);
});
document.addEventListener("keydown", (evento) => {
  if (evento.key !== "Enter" && evento.key !== " ") return;
  const papel = evento.target.closest?.('[aria-controls="telemetria"][role="button"]');
  if (!papel) return;
  evento.preventDefault();
  alternarDetalhesTecnicos(null, papel);
});
$("telemetria-fechar").addEventListener("click", () => alternarDetalhesTecnicos(false));
$("telemetria").addEventListener("keydown", (evento) => {
  if (evento.key === "Escape" && $("telemetria").hasAttribute("data-aberta")) {
    evento.stopPropagation();
    alternarDetalhesTecnicos(false);
  }
});

// «Convidar pessoas», sob a lista de membros: o mesmo do menu do servidor.
$("pessoas-convidar").addEventListener("click", () => {
  ITENS_DO_MENU_DO_SERVIDOR.find((item) => item.id === "menu-servidor-convidar")?.fazer();
});
// **Início, no alto da trilha: a tela de boas-vindas** (pedido do dono de
// 04/12). Abria «Meus servidores», que o «+» e o menu do servidor já abrem.
// Agora volta à entrada **sem sair de servidor nenhum** (`irParaAEntradaSemSair`,
// em `camada-sessoes.js`): as sessões e a voz seguem abertas, e a trilha leva
// de volta a cada uma.
$("trilha-inicio").setAttribute("aria-label", FRASES_DAS_SESSOES.voltarAoInicio);
$("trilha-inicio").title = FRASES_DAS_SESSOES.voltarAoInicio;
$("trilha-inicio").addEventListener("click", () => {
  if (typeof irParaAEntradaSemSair === "function") irParaAEntradaSemSair();
  else abrirServidores($("trilha-inicio"));
});
$("lista-linhas").addEventListener("click", alternarCanal);

/**
 * Pede uma sala nova ao servidor.
 *
 * Não há resposta a esperar, e isso é do desenho e não descuido: o servidor
 * anuncia a sala a **todos** os conectados, inclusive a quem pediu, e o anúncio
 * chega pela mesma porta de sempre. A tela redesenha porque a lista mudou, e
 * não porque este botão voltou.
 *
 * Quando a permissão falta, o que volta é um aviso de `PermissionDenied`, pelo
 * mesmo caminho de qualquer outro aviso. O formulário nem devia estar visível
 * nesse caso — mas quem chegar aqui assim mesmo é recusado pelo servidor, que é
 * onde a regra vale.
 */
/// Recebe o pedido **já feito**, e não o nome do comando.
///
/// Parece indireção à toa e não é. `tests/frontend.rs` amarra cada `invoke("…")`
/// literal a um comando registrado em `main.rs`, nos dois sentidos, procurando o
/// texto — um nome de comando que chega por parâmetro some desse laço, e o
/// guarda passa a dizer que o comando vivo nunca é chamado. Foi exatamente o que
/// aconteceu na primeira versão desta função, e antes dela na tabela de
/// dispositivos do Terminal server. Duas vezes no mesmo dia: o literal fica no
/// lugar da chamada, sempre.

/**
 * Quantos lugares a sala nova leva, conferido contra o fio antes de mandar
 * (pendência 58, item 55; lote C55 da F5).
 *
 * A cópia da primeira sala vale quando cabe no fio, de 1 a `lugares_da_sala`
 * (`limites_dos_campos`). Fora disso — um servidor configurado com uma sala de
 * mais lugares que isso, ou de zero —, e quando não há sala de onde copiar,
 * vale o teto. Recusar não teria saída: ninguém escreveu este número, e quem
 * administra ficaria sem como criar sala naquele servidor. A cópia que não
 * cabia ia ao núcleo, que recusava a sala calado. O ajuste vai ao `seele.log`.
 */
async function lugaresParaASalaNova() {
  const teto = (await tetosDosCampos())?.lugares_da_sala;
  const copiado = lugaresDeUmaSalaNova;
  if (typeof teto !== "number") {
    // Sem o teto (a ponte não respondeu), a cópia, como antes deste lote.
    if (Number.isInteger(copiado)) return copiado;
    throw new Error("os tetos dos campos não chegaram, e não há sala de onde copiar os lugares");
  }
  if (Number.isInteger(copiado) && copiado >= 1 && copiado <= teto) return copiado;
  if (copiado !== null) {
    registrarNoAnfitriao(
      "sessao",
      `a sala nova copiaria ${copiado} lugares da primeira sala, e o fio aceita de 1 a ${teto}: ela vai com ${teto}`,
      "aviso",
    );
  }
  return teto;
}

$("nova-voice_room").addEventListener("click", () => {
  abrirNomear({
    titulo: "Nova sala de voz",
    rotulo: "Nome da sala",
    exemplo: "nome da sala",
    acao: "Criar",
    aoConfirmar: async (nome) =>
      invoke("criar_voice_room", {
        name: nome,
        limit: await lugaresParaASalaNova(),
        channel: null,
      }),
  });
});

$("nova-linha").addEventListener("click", () => {
  abrirNomear({
    titulo: "Novo canal",
    rotulo: "Nome do canal",
    exemplo: "nome do canal",
    acao: "Criar",
    aoConfirmar: (nome) => criarEAbrirCanal(nome),
  });
});

/**
 * Cria um canal e **abre o canal criado** — U16.
 *
 * «Criar canal funciona, mas mantém a conversa no canal anterior sem uma ação
 * clara para abrir o novo.» Quem acaba de nomear um canal está prestes a
 * escrever nele: deixar a conversa onde estava faz o ato parecer não ter
 * acontecido, e a lista de canais é onde se descobre que ele existe — num item
 * a mais, no meio de vários.
 *
 * **A decisão de contexto fica explícita**, que é a outra metade do que a
 * auditoria pediu: o canal novo é aberto porque criar é pedir para usar, e não
 * porque o produto adivinhou. Quem não queria mudar de canal volta pelo item
 * anterior, que continua lá.
 *
 * O `id` do canal criado não vem da resposta — `criar_linha` não o devolve —,
 * então ele é procurado no retrato seguinte pelo nome. Não achar é um desfecho
 * possível e silencioso: o canal foi criado, e a conversa fica onde estava.
 */
async function criarEAbrirCanal(nome) {
  await invoke("criar_linha", { name: nome });
  const retrato = await invoke("snapshot");
  // O último com este nome: se já havia um homônimo, o novo é o que acabou de
  // entrar na lista.
  const criado = [...(retrato.channels ?? [])].reverse().find((c) => c.name === nome);
  if (!criado) return;
  linhaAberta = criado.id;
  await invoke("open_channel", { channel: linhaAberta });
  fecharChamada();
  // Foco no campo: quem criou o canal veio escrever nele.
  $("campo-mensagem").focus();
}
// O `×` da caixa de alerta, e o único fechamento dela: o `RECONHECER` de baixo
// saiu, porque duas portas para o mesmo ato numa caixa de 720px é a pessoa
// procurando qual das duas é a certa. O `id` não mudou junto com a forma — é o
// mesmo elemento, noutro canto.
/**
 * Fecha o alerta, dos dois lados.
 *
 * Esconder aqui e mais nada era o bug: `desenharAviso` roda a cada redesenho,
 * duas vezes por segundo, e reabria a caixa a partir do `Snapshot`, que ainda
 * trazia o aviso. Apagar uma sala com alguém dentro cobria a janela com um
 * alerta que voltava mais rápido do que dava para clicar.
 *
 * Esconder **antes** de mandar: o comando é uma travessia de ida e volta, e a
 * caixa tem de sumir no aperto e não no quadro seguinte.
 */
function fecharAlerta() {
  $("banner").hidden = true;
  invoke("dispensar_aviso").catch((falha) => console.warn("dispensar_aviso:", falha));
}

$("banner-fechar").addEventListener("click", fecharAlerta);
// E o mesmo fechamento pela tecla. Com o `×` sozinho, `Escape` deixou de ser
// conveniência: uma caixa que cobre a janela inteira e só se fecha com o
// ponteiro é pior que a redundância que ela perdeu. Só com ela na frente, ou a
// tecla seria engolida de quem está fechando uma busca atrás dela.
window.addEventListener("keydown", (evento) => {
  if (evento.key === "Escape" && !$("banner").hidden) {
    evento.preventDefault();
    fecharAlerta();
  }
});
// Dispensada, ela não volta com a sessão: a pessoa já leu.
$("veredito-fechar").addEventListener("click", () => {
  $("veredito").hidden = true;
  if (typeof guardarOVereditoDaVista === "function") guardarOVereditoDaVista(null);
});
// Fechada, ela não volta nesta execução — ver `foneJaAvisado`. A frase continua
// na ajuda e em CONFIGURAÇÕES · MICROFONE E SOM para quem quiser relê-la.
$("aviso-fone-fechar").addEventListener("click", () => ($("aviso-fone").hidden = true));
$("aviso-microfone-fechar").addEventListener("click", marcarOAvisoDoMicrofoneComoLido);

// O microfone e o som são da máquina. Na Início não há conversa para
// redesenhar e em outro servidor vale o estado da sessão que tem a voz.
function ligarControleDeAudio(id, campo, mudar) {
  $(id).addEventListener("click", async (evento) => {
    if (evento.currentTarget.getAttribute("aria-disabled") === "true") return;
    const outra = typeof naMolduraDoRamal === "function" && naMolduraDoRamal() && origemDoPainel?.tipo === "outra";
    try {
      const ligado = (outra ? origemDoPainel.sessao[campo] : null) ?? (await invoke("snapshot"))[campo];
      await mudar(!ligado);
      if (outra || !$("tela-boot").hidden) await recarregarSessoes();
      else await atualizar();
    } catch (falha) { anunciar(fraseDeErro(falha)); }
  });
}
ligarControleDeAudio("botao-mudo", "muted", (on) => invoke("set_muted", { on }));
ligarControleDeAudio("botao-surdo", "total_isolation", (on) => invoke("set_total_isolation", { on }));

// O deslizante manda enquanto arrasta: ouvir o efeito é o que diz onde parar.
// O ouvinte fica na lista inteira e não no cartão: os cartões agora vêm dentro
// de um `<ul>` por sala, e um ouvinte por grupo seria um por sala criada.
$("lista-roster").addEventListener("input", (evento) => {
  const alvo = evento.target;
  if (!alvo.classList.contains("volume")) return;
  const percent = Number(alvo.value);
  // A posição que o gesto acabou de mandar, até a próxima leitura do Rust
  // confirmá-la — e uma leitura de antes dele não a desfaz. Ver `marcarVolume`.
  marcarVolume(alvo.dataset.pessoa, percent);
  invoke("set_volume", { nickname: alvo.dataset.pessoa, percent }).catch((falha) => {
    console.warn("set_volume:", falha);
  });
});

/** O volume da ficha (no modal do computador e na folha do celular). */
function mandarOVolumeDaFicha(evento) {
  const alvo = evento.target;
  if (!alvo.classList.contains("volume")) return;
  const percent = Number(alvo.value);
  marcarVolume(alvo.dataset.pessoa, percent);
  invoke("set_volume", { nickname: alvo.dataset.pessoa, percent }).catch((falha) => {
    console.warn("set_volume:", falha);
  });
}

// **A ficha da pessoa** (0.19): o toque na linha — ou Enter/Espaço no alvo
// dela — abre o modal. Por delegação, na lista inteira: as linhas são
// reconciliadas a cada quadro, e o alvo é o botão do produto
// (`data-ficha-pessoa`), nunca o que um MOD desenhou.
function abrirFichaPelaLista(evento) {
  const alvo = evento.target.closest?.("button[data-ficha-pessoa]");
  if (!alvo) return;
  // No Mac, clicar numa linha pode deixar o foco na tela atrás do modal.
  abrirFichaDaPessoa(alvo.dataset.fichaPessoa, alvo);
}
$("lista-roster").addEventListener("click", abrirFichaPelaLista);
$("lista-mensagens").addEventListener("click", abrirFichaPelaLista);

if ($("ficha-pessoa")) {
  $("ficha-pessoa-fechar").addEventListener("click", () => fecharFichaDaPessoa());
  // O véu fecha, como nas outras camadas: o clique fora da caixa.
  fecharAoClicarFora("ficha-pessoa", () => fecharFichaDaPessoa());
  // EDITAR SEU PERFIL (na sua própria ficha): a ficha sai, o editor entra.
  $("ficha-pessoa").addEventListener("click", (evento) => {
    if (evento.target.closest?.(".perfis-editar-o-seu")) fecharFichaDaPessoa({ devolverOFoco: false });
  });
  // MODERAR: a ficha sai e a moderação entra, com o mesmo alvo da linha.
  $("ficha-pessoa").addEventListener("click", (evento) => {
    const alvo = evento.target.closest?.("button[data-moderar-pessoa]");
    if (!alvo) return;
    const quem = alvo.dataset.moderarPessoa;
    fecharFichaDaPessoa({ devolverOFoco: Boolean(CASCA.modaisDoServidor) });
    abrirModeracao(quem);
  });
  // O volume, pelo mesmo caminho do deslizante de antes: `marcarVolume` e o
  // comando, e uma leitura de antes do gesto não o desfaz.
  $("ficha-pessoa").addEventListener("input", mandarOVolumeDaFicha);
  ligarAcoesDeApresentacao($("ficha-pessoa"));
  // Esc fecha, e o Tab não sai da caixa (`aria-modal`).
  window.addEventListener("keydown", (evento) => {
    const camada = $("ficha-pessoa");
    if (camada.hidden) return;
    if (evento.key === "Escape") {
      evento.preventDefault();
      fecharFichaDaPessoa();
      return;
    }
    if (evento.key !== "Tab") return;
    const lista = [...camada.querySelectorAll('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')]
      .filter((e) => !e.disabled && !e.closest("[hidden]") && e.getClientRects().length > 0);
    if (lista.length === 0) return;
    const primeiro = lista[0];
    const ultimo = lista[lista.length - 1];
    const ativo = document.activeElement;
    if (!camada.contains(ativo)) {
      evento.preventDefault();
      (evento.shiftKey ? ultimo : primeiro).focus();
    } else if (evento.shiftKey && (ativo === primeiro || ativo === camada)) {
      evento.preventDefault();
      ultimo.focus();
    } else if (!evento.shiftKey && ativo === ultimo) {
      evento.preventDefault();
      primeiro.focus();
    }
  });
}

// O modo de voz é escolhido na configuração, sob `MODO DE VOZ` — três botões
// nomeados, um por modo, em `tela-server.js`. O operador tinha um quarto botão
// que ciclava TECLA → VOZ → ABERTO, e a comp da 0.9.0 não o desenha: um ciclo
// não mostra as opções que esconde, e quem quisesse VOZ estando em ABERTO
// tinha de passar por TECLA para chegar lá.




// A trilha, por delegação: os botões do histórico são reconstruídos quando a
// lista muda, e um ouvinte por botão seria um ouvinte perdido a cada redesenho.
$("trilha-outros").addEventListener("click", (evento) => {
  const item = evento.target.closest("button[data-alvo]");
  if (!item) return;
  // **Com várias sessões, entrar noutro é somar, e não trocar** (E3 da 0.17):
  // as abertas continuam, e não há o que confirmar.
  if (typeof variasSessoes === "function" && variasSessoes()) {
    abrirMaisUmaSessao(item.dataset.alvo, item.dataset.apelido);
    return;
  }
  pedirTrocaDeServidor(item.dataset.alvo, item.dataset.apelido, item.dataset.nome);
});

$("trilha-adicionar").addEventListener("click", () => {
  // O `+` abre a janela «Adicionar um servidor» (Interface 2.0) por cima da
  // sessão, com ou sem o contrato de várias sessões: entrar com um convite ou
  // criar um servidor (`abrirEntrarEmMaisUm`, em `camada-servidores.js`). O
  // que custa — com uma sessão só, sair desta — é perguntado no passo que o
  // gasta: o ENTRAR da prévia (`pedirTrocaDeServidor`) e o criar
  // (`pedirAEntrada`), com o nome do servidor que fica para trás.
  abrirEntrarEmMaisUm($("trilha-adicionar"));
});

// A outra saída, escrita — ver a nota no `index.html`. Ela sai deste servidor;
// o `SAIR DA SALA` ao lado sai só da sala de voz.
// O `DESCONECTAR` saiu da tela com a comp da 0.9.0. Quem chama `ejetar` agora é
// a confirmação do `+` da trilha, que diz `SAIR DE <servidor>` antes de sair —
// ver `pedirAEntrada` e `sairDoServidorParaAEntrada`.

// A barra de espaço fala, exceto enquanto se digita — a mesma colisão que a TUI
// resolve mantendo o push-to-talk fora do modo de inserção (decisão D19).
window.addEventListener("keydown", (evento) => {
  // `/` foca a busca, como no terminal. Só fora de um campo de texto — uma
  // barra digitada numa mensagem é uma barra — e só com a sessão na tela, ou
  // engoliria a tecla para focar um campo que está escondido.
  if (evento.key === "/" && !digitando() && !$("tela-sessao").hidden) {
    evento.preventDefault();
    // Abre a barra antes de focar: `focus()` num campo dentro de um `hidden`
    // não faz nada e não avisa, e a tecla passaria a não fazer nada.
    alternarBusca(true);
    return;
  }
  if (evento.target === $("campo-busca")) {
    if (evento.key === "Escape") {
      evento.preventDefault();
      alternarBusca(false);
      return;
    }
    if (evento.key === "Enter") {
      // Enter anda; Shift+Enter volta — o `n`/`N` do `connection`, no teclado que
      // esta janela tem.
      evento.preventDefault();
      invoke("busca_andar", { adiante: !evento.shiftKey }).then(desenharBusca);
      return;
    }
  }
  // `Escape` fecha a gaveta, depois da busca e antes da barra de espaço: com a
  // gaveta aberta sobre a conversa, ela é a coisa mais de cima que a tecla
  // pode estar querendo dispensar.
  if (evento.key === "Escape" && $("tela-sessao").dataset.canais === "abertos") {
    evento.preventDefault();
    alternarCanais(false);
    return;
  }
  if (evento.key === "Escape" && $("tela-sessao").dataset.pessoas === "abertas") {
    evento.preventDefault();
    alternarPessoas(false);
    return;
  }
  // Espaço e Enter ativam a ficha do autor sem acionar o microfone.
  if ((evento.key === " " || evento.key === "Enter") &&
      evento.target.closest?.("#lista-mensagens button[data-ficha-pessoa]")) return;
  if (evento.code === teclaDeFalar && !digitando() && !evento.repeat) {
    evento.preventDefault();
    teclaQueAbriuAFala = evento.code;
    segurarFala(true);
  }
});
window.addEventListener("keyup", (evento) => {
  // **Soltar a tecla que abriu o microfone sempre o fecha.**
  //
  // Esta linha era `evento.code === teclaDeFalar && !digitando()`, e as duas
  // condições estavam erradas por motivos diferentes:
  //
  //   - `!digitando()` — segurar Espaço fora do campo, clicar no compositor e
  //     soltar Espaço deixava o microfone aberto para sempre. Reproduzido em
  //     Chromium: saía `set_talking(true)` sem o `false` correspondente. A
  //     regra que impede **começar** a falar enquanto se digita não pode
  //     impedir **parar**;
  //   - `=== teclaDeFalar` — trocar a tecla na configuração enquanto ela está
  //     segurada faz a soltura não casar com nada, e o microfone fica aberto
  //     pelo mesmo caminho.
  //
  // Guardar qual tecla abriu resolve os dois: quem fecha é a soltura **daquela**
  // tecla, aconteça o que acontecer no meio.
  if (teclaQueAbriuAFala !== null && evento.code === teclaQueAbriuAFala) {
    teclaQueAbriuAFala = null;
    segurarFala(false);
  }
});
// Uma janela que perde o foco com o microfone aberto é um microfone esquecido.
//
// A tecla guardada é esquecida junto: sem isso, soltá-la depois de a janela
// voltar cairia num `keyup` que já não tem par, e uma segunda pressão não teria
// como abrir de novo.
window.addEventListener("blur", () => {
  teclaQueAbriuAFala = null;
  segurarFala(false);
});

// O core diz o que mudou; isto só redesenha, pelo snapshot, para a tela e o
// estado não discordarem — e no máximo um por quadro (`atualizarNoProximoQuadro`):
// um por evento era barato com dez pessoas e travava a página com 251.
listen("seele://event", (evento) => {
  const payload = evento.payload;
  if (payload && typeof payload === "object" && payload.Ended) {
    mostrarFim(payload.Ended.reason);
    return;
  }

  // Uma mensagem editada troca um corpo no lugar e uma apagada encurta a lista:
  // nos dois casos os deslocamentos guardados passam a apontar para outro texto,
  // que é a mesma falha que trocar de Linha causava, por outra porta. Mensagem
  // acrescentada não desloca nada — entra no fim —, mas o evento é um só e não
  // diz qual das três foi.
  //
  // Só com uma busca de pé, e só neste evento: refazer a busca a cada tique de
  // telemetria seria uma volta de IPC por nada, duas vezes por segundo.
  // O andamento de um arquivo. Não passa por `atualizar()`: enquanto sobe não
  // existe mensagem nenhuma na Linha — o servidor só publica quando os bytes
  // chegam inteiros —, então não há snapshot que carregue esta informação.
  if (payload && typeof payload === "object" && payload.TransferChanged) {
    transferenciaAndou(payload.TransferChanged.transfer);
    return;
  }

  // **Ser chamado toca o som de mensagem** (`alertas-sonoros.js`), uma vez por
  // aviso: o core levanta `Mentioned` só para o que é dito ao vivo, nunca para
  // o histórico. As preferências (o grupo «mensagens», o volume) e o intervalo
  // mínimo entre dois toques são do módulo. O aviso escrito sobe pelo retrato,
  // como todo aviso (`desenharAviso`).
  //
  // **Pelo nome, e não por `globalThis.alertasSonoros`.** O módulo é um
  // `const` do topo de um script clássico, e um `const` assim não vira
  // propriedade do objeto global: `globalThis.alertasSonoros` é `undefined` no
  // Chromium e no WebKit (medido em 10/11/2026, `bancada/mesa-de-texto.cjs`),
  // e um `?.` em cima dele é um som que nunca toca, calado. O `typeof` cobre a
  // página que não carrega o módulo.
  if (payload && typeof payload === "object" && payload.NoticeRaised?.notice?.reason === "Mentioned") {
    if (typeof alertasSonoros === "object") alertasSonoros.tocar("mensagem");
  }

  if (payload === "MessagesChanged" && buscaAtiva()) {
    soltarCasamentos();
    atualizar()
      .then(refazerBusca)
      .catch((falha) => console.warn("busca:", falha));
    return;
  }

  // **Um quadro da tela de alguém não muda o retrato**: quem o desenha é
  // `palco-imagem.js`. Redesenhar a sessão a cada um eram 30 retratos por
  // segundo, e o SEELE ficava lento para quem assiste e para quem compartilha
  // (o espelho da própria tela chega pelo mesmo evento). Abrir, fechar e trocar
  // de tela são outros eventos, e continuam redesenhando.
  if (payload?.ScreenFrame) return;

  atualizarNoProximoQuadro();
});

/**
 * **Um `atualizar()` por quadro, por mais eventos que cheguem nele**
 * (pendência 63).
 *
 * Cada pessoa da sessão manda um `PersonState` por segundo a todas as
 * conexões, e cada um chega aqui como um `RosterChanged`. Com um `atualizar()`
 * por evento, N pessoas eram N retratos pela ponte e N listas inteiras
 * redesenhadas por segundo, e o custo crescia com o quadrado: na M3 de 10/10,
 * 251 pessoas com um cartão de MOD em cada travaram a página, com a fila
 * crescendo enquanto houvesse sessão (`tools/lista-grande.cjs`: 4,9 s de
 * atraso em 5 s). Um quadro não mostra mais que um desenho, e o retrato pedido
 * no quadro é o mais novo, não um velho: os eventos que chegam no meio só
 * dizem que há o que pedir.
 *
 * Com a janela escondida não há quadro, e o pedido espera por um: o tique de
 * 500 ms continua puxando o retrato, como sempre puxou.
 */
let quadroDaAtualizacao = 0;
function atualizarNoProximoQuadro() {
  if (quadroDaAtualizacao) return;
  quadroDaAtualizacao = requestAnimationFrame(() => {
    quadroDaAtualizacao = 0;
    atualizar();
  });
}

// O relógio do topo é do relógio local, não do servidor.
/* O relógio saiu daqui na 0.9.0: ele mora na barra da janela, que a comp pôs
   por cima de todas as telas. Dois `setInterval` para o mesmo número é o mesmo
   número contado duas vezes, e o dia em que um deles parar ninguém sabe qual. */

// A telemetria muda sozinha entre eventos — nível de entrada, RTT, deriva. O
// uptime anda junto: ele é redesenhado por `desenharTelemetria`, e não por um
// segundo temporizador que contaria em paralelo e sairia de fase.
setInterval(() => {
  if (!$("tela-sessao").hidden) atualizar();
}, 500);

// ------------------------------------------------- os retratos das pessoas

/**
 * **O retrato de quem fala, onde a comp desenha iniciais.**
 *
 * Ele existia por inteiro e não aparecia em lugar nenhum: protocolo
 * (`SetPersonIcon`), disco, comando `imagem_da_pessoa` e um modal para escolher
 * a imagem — e o único lugar que chamava o comando era o próprio modal, para
 * mostrar de volta a quem acabou de escolher. Quem punha uma foto não era visto
 * por ninguém, nem por si mesmo fora daquela caixa. Foi assim que o relato de
 * campo chegou: «ícone e nome do usuário não serve pra nada».
 *
 * As superfícies são as que a comp já desenha — o avatar de cada mensagem e o
 * do operador —, então nada novo aparece na tela: o que muda é o que está
 * dentro do quadrado que já estava lá.
 *
 * # Por que um cache com revisão, e não uma busca por quadro
 *
 * Os bytes são até 8 KiB de PNG por pessoa, e a sessão redesenha duas vezes por
 * segundo. Buscar a cada quadro seria atravessar a ponte com megabytes por
 * minuto por causa de imagens que mudam quando alguém aperta um botão.
 *
 * `Snapshot::person_icons_revision` é o mesmo acordo que o retrato do servidor
 * já tem: um número que não significa nada sozinho, e cuja **diferença** manda
 * rebuscar. Enquanto ele não muda, o que está desenhado continua valendo.
 */
const retratos = new Map();
let revisaoDosRetratos = null;

/** Esquece tudo. Toda sessão nova começa por aqui. */
function esquecerRetratos() {
  retratos.clear();
  revisaoDosRetratos = null;
}

/**
 * **Quem também aparece na tela sem estar conectado** (2.0.5): os membros FORA
 * DO AR, quem escreveu as mensagens do canal aberto e quem tem perfil neste
 * servidor (o diretório «Perfis»). Antes só quem estava numa sala ou presente
 * tinha a imagem pedida, e todo o resto ficava nas iniciais — a foto de quem
 * saiu «se perdia» aqui, e não no servidor nem no core, que guardam a de todo
 * membro (`quem_entra_recebe_a_imagem_de_quem_esta_fora_do_ar`, em
 * `seele-server/tests/fora_do_ar.rs`).
 *
 * Os ids no formato do retrato (número): o mapa `retratos` é lido pelos dois.
 */
function idsQueTambemQueremRetrato() {
  const ids = new Set();
  const numero = (id) => {
    const n = Number(id);
    if (Number.isFinite(n) && id !== null && id !== "") ids.add(n);
  };
  for (const membro of foraDoAr) numero(membro.id);
  for (const mensagem of mensagens) numero(mensagem.author);
  if (typeof perfisOficiais !== "undefined") for (const id of perfisOficiais.porPessoa.keys()) numero(id);
  return ids;
}

/**
 * Põe em dia os retratos de quem está na tela, e diz se algum mudou.
 *
 * Busca só quem ainda não foi buscado — e, quando a revisão anda, busca todo
 * mundo de novo. Uma pessoa sem imagem entra no cache como `null`, que é o que
 * impede de perguntar de novo por ela a cada quadro.
 */
async function sincronizarRetratos(snapshot) {
  const revisao = snapshot.person_icons_revision ?? 0;
  if (revisaoDosRetratos !== revisao) {
    retratos.clear();
    revisaoDosRetratos = revisao;
  }

  const querem = new Set();
  for (const sala of snapshot.voice_rooms ?? []) {
    for (const pessoa of sala.people ?? []) querem.add(pessoa.id);
  }
  for (const pessoa of snapshot.presentes ?? []) querem.add(pessoa.id);
  for (const id of idsQueTambemQueremRetrato()) querem.add(id);

  const faltando = [...querem].filter((id) => !retratos.has(id));
  if (faltando.length === 0) return false;

  await Promise.all(
    faltando.map(async (id) => {
      try {
        retratos.set(id, (await invoke("imagem_da_pessoa", { person: id })) ?? null);
      } catch (falha) {
        // Uma sessão que caiu no meio da busca não é motivo de aviso na tela: o
        // próximo quadro ou não vem, ou vem com a lista vazia.
        console.warn("imagem_da_pessoa:", falha);
        retratos.set(id, null);
      }
    }),
  );
  return true;
}

/**
 * Põe o retrato num quadrado de avatar, ou deixa as iniciais.
 *
 * As iniciais **continuam sendo o padrão**, e não um lugar reservado: quem não
 * pôs imagem é desenhado como a comp o desenha. O retrato as substitui em vez
 * de conviver com elas — texto por cima de foto é o que nenhuma das duas coisas
 * queria ser.
 */
function vestirAvatar(quadrado, pessoaId, iniciais = quadrado.textContent) {
  // As iniciais são o texto que o quadrado traz, ou as que quem chama diz: um
  // quadrado que fica na tela de um quadro ao outro (o do operador) já pode
  // estar com o retrato, e sem texto nenhum.
  porODado(quadrado, "pessoaDoAvatar", pessoaId == null ? "" : String(pessoaId));
  porODado(quadrado, "iniciaisDoAvatar", iniciais);
  return aplicarAvatar(quadrado);
}

/**
 * **Veste um elemento com a capa de uma pessoa** (`pessoa.capa`; rascunho da
 * API 6, §4; tarefa 6): o cartão dela na chamada, a barra do operador. O
 * elemento ganha `data-pessoa-da-capa` — nunca `data-faixa`, que é a faixa de
 * sincronia (PERFIS R1) — e a capa entra como a primeira camada dele, atrás de
 * todo o conteúdo: o halo de quem fala, as pastilhas e o texto ficam por cima.
 */
function vestirCapa(quadro, pessoaId) {
  porODado(quadro, "pessoaDaCapa", pessoaId == null ? "" : String(pessoaId));
  agendarAsCapas();
  return aplicarCapa(quadro);
}

/**
 * **Quantas capas animam ao mesmo tempo** (rascunho da API 6, §4; tarefa 6,
 * Step 5c), contando a de quem usa. As outras mostram o quadro parado. O teto
 * não depende do tamanho da sala — uma sala vai a 250 pessoas. 6 é a partida
 * do rascunho, e a M3 mede.
 */
const TETO_DE_CAPAS_ANIMADAS = 6;

/** Quando cada pessoa foi vista falando por último: a ordem da escolha. */
const falouPorUltimo = new Map();

/** Anota que a pessoa está falando agora (o cartão dela, a barra de quem usa). */
function anotarQuemFala(pessoaId) {
  if (pessoaId != null) falouPorUltimo.set(String(pessoaId), performance.now());
}

/**
 * **Escolhe as capas que animam**: as visíveis, e entre elas quem falou por
 * último; no empate, a ordem da tela. Marca cada quadro com `data-capa-animada`,
 * que `aplicarCapa` lê.
 */
function escolherAsCapasAnimadas() {
  const quadros = [...document.querySelectorAll("[data-pessoa-da-capa]")];
  // **Com a janela oculta, nenhuma anima** (`capa.movimento-reduzido`; a
  // auditoria do `v6.json`, B8): o quadro parado, até ela voltar.
  // À vista é dentro da janela **e** da caixa que rola em volta (a fila de
  // nomes do painel do Ramal, 2.0.7, rola por dentro): a capa que a rolagem
  // escondeu fica parada, como a de fora da janela.
  const recortes = new Map();
  const recorte = (quadro) => {
    let r = { top: 0, left: 0, bottom: innerHeight, right: innerWidth };
    for (let no = quadro.parentElement; no && no !== document.body; no = no.parentElement) {
      if (!recortes.has(no)) {
        const s = getComputedStyle(no);
        const rola = s.display !== "contents" && (/(auto|scroll|hidden|clip)/.test(s.overflowY) || /(auto|scroll|hidden|clip)/.test(s.overflowX));
        recortes.set(no, rola ? no.getBoundingClientRect() : null);
      }
      const c = recortes.get(no);
      if (c) r = { top: Math.max(r.top, c.top), left: Math.max(r.left, c.left), bottom: Math.min(r.bottom, c.bottom), right: Math.min(r.right, c.right) };
    }
    return r;
  };
  const naVista = document.hidden ? [] : quadros.filter((quadro) => {
    const caixa = quadro.getBoundingClientRect();
    const r = caixa.width > 0 && caixa.height > 0 ? recorte(quadro) : null;
    return Boolean(r) && caixa.bottom > r.top && caixa.top < r.bottom
      && caixa.right > r.left && caixa.left < r.right
      && quadro.dataset.capaSempreParada !== "sim"
      && Boolean(quadro.dataset.pessoaDaCapa && capaDaPessoa(quadro.dataset.pessoaDaCapa));
  });
  const falou = (quadro) => falouPorUltimo.get(quadro.dataset.pessoaDaCapa) ?? 0;
  // `sort` é estável: no empate, fica a ordem da tela.
  const escolhidos = new Set(naVista.sort((a, b) => falou(b) - falou(a)).slice(0, TETO_DE_CAPAS_ANIMADAS));
  for (const quadro of quadros) porODado(quadro, "capaAnimada", escolhidos.has(quadro) ? "sim" : "nao");
}

/** Uma escolha por quadro de animação, por mais capas que se vistam nele. */
let capasAgendadas = false;
function agendarAsCapas() {
  if (capasAgendadas) return;
  capasAgendadas = true;
  requestAnimationFrame(() => {
    capasAgendadas = false;
    redesenharCapas();
  });
}

/** Atualiza só as capas: a chegada da mídia não remonta a chamada. */
function redesenharCapas() {
  escolherAsCapasAnimadas();
  document.querySelectorAll("[data-pessoa-da-capa]").forEach(aplicarCapa);
}

// A janela que some e volta troca as capas na hora, e não pelo
// `agendarAsCapas`: o `requestAnimationFrame` para com a janela oculta.
document.addEventListener("visibilitychange", () => redesenharCapas());

/**
 * Põe ou tira a camada da capa. **Com o movimento reduzido, o quadro parado**:
 * `animation: none` não para um GIF, e a capa guarda o primeiro quadro para
 * isso (`quadroEstatico`, em `base.js`). Sem o quadro parado, nada — uma capa
 * que se move para quem pediu que nada se movesse é pior que nenhuma.
 */
function aplicarCapa(quadro) {
  const id = quadro.dataset.pessoaDaCapa;
  const capa = id ? capaDaPessoa(id) : null;
  // Parada com o movimento reduzido, e fora das capas escolhidas para animar.
  const parada = quadro.dataset.capaAnimada !== "sim"
    || (typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches);
  const padrao = quadro.classList?.contains("ramal-conta") && !CASCA.perfilDesktop?.perfilProprioNaVista()
    ? perfilPadraoAtual()?.capa : null;
  const url = capa ? (parada ? capa.estatico : capa.url) : padrao?.url ?? null;
  // **Sem capa, a cor do perfil** (0.19, pedido do dono: «tem que ter a cor do
  // banner escolhido como fundo, caso não tenha imagem»). A mesma camada, o
  // mesmo véu e as mesmas regras de leitura da capa; o fundo é um degradê da
  // cor (`--cor-do-perfil`, `tela-sessao.css`). Só para quem tem perfil
  // oficial, e não onde quem veste já pinta a cor do rascunho (a faixa do
  // cartão do perfil, `data-cor-propria`).
  const cor = url || quadro.dataset.corPropria === "sim" ? null : corDoPerfilDe(id);
  let camada = quadro.querySelector(":scope > .capa-camada");
  if (!url && !cor) {
    camada?.remove();
    delete quadro.dataset.comCapa;
    delete quadro.dataset.capaDeCor;
    quadro.style.removeProperty("--cor-do-perfil");
    return quadro;
  }
  if (!camada) {
    camada = elemento("span", "capa-camada");
    camada.setAttribute("aria-hidden", "true");
    quadro.prepend(camada);
  }
  quadro.dataset.comCapa = "sim";
  if (url) {
    pintarOFundo(camada, url);
    delete quadro.dataset.capaDeCor;
    quadro.style.removeProperty("--cor-do-perfil");
  } else {
    pintarOFundo(camada, null);
    quadro.dataset.capaDeCor = "sim";
    quadro.style.setProperty("--cor-do-perfil", cor);
  }
  return quadro;
}

/**
 * O que se sabe do fundo de cada elemento: o que **esta casca** pintou nele
 * (`pintados`), o que foi pedido para um elemento ainda solto (`pedidos`), e o
 * resto do estilo em linha que a lista vestiu nele (`restos`). Um lugar só,
 * criado na primeira vez.
 */
function fundos() {
  return (globalThis.fundosDoSeele ??= {
    pintados: new WeakMap(),
    pedidos: new WeakMap(),
    restos: new WeakMap(),
    // Os que mostram o quadro parado de um GIF (movimento reduzido).
    parados: new WeakMap(),
  });
}

/**
 * **Põe uma imagem de fundo num elemento, e só quando é preciso.** A imagem é
 * um `data:`, e escrevê-la no estilo faz a janela reler o texto inteiro: 37 ms
 * por elemento com 10 MB, 3,7 ms com 1 MB (medido em 10/11/2026). Uma capa em
 * 4K, repintada a cada redesenho em cada lugar em que aparece, deixou o
 * aplicativo inteiro lento (relato do dono).
 *
 * - **A mesma imagem não é escrita de novo.** A comparação é com o que esta
 *   função pôs, guardado ao lado do elemento: ler o estilo de volta devolveria
 *   o mesmo texto enorme.
 * - **Num elemento solto, o pedido fica anotado e nada é escrito.** A lista de
 *   pessoas é refeita a cada meio segundo com elementos novos, que quase
 *   sempre só servem para comparar com os que já estão na tela
 *   (`vestirComo`). Quem entra na tela de verdade é pintado ao entrar
 *   (`assentarOFundo`).
 */
function pintarOFundo(alvo, url, agora = false) {
  const { pintados, pedidos } = fundos();
  if (alvo.isConnected === false && !agora) {
    if (url) {
      pedidos.set(alvo, url);
      alvo.setAttribute("data-fundo-pendente", "sim");
    } else {
      pedidos.delete(alvo);
      alvo.removeAttribute?.("data-fundo-pendente");
    }
    return;
  }
  // **Um GIF que se mexe para com o movimento reduzido** (pedido do dono de
  // 04/12): o avatar animado vira o 1º quadro (`quadroParadoDe`, em
  // `base.js`). A troca da preferência com a tela aberta repinta: o que conta
  // como «a mesma imagem» é a fonte **e** se ela está parada.
  const parar = Boolean(url) && typeof podeSeMexer === "function" && podeSeMexer(url) && movimentoReduzido();
  const { parados } = fundos();
  if ((pintados.get(alvo) ?? null) === url && (parados.get(alvo) ?? false) === parar) return;
  if (url && parar) {
    pintados.set(alvo, url);
    parados.set(alvo, true);
    quadroParadoDe(url).then((parado) => {
      if (parado && pintados.get(alvo) === url && parados.get(alvo)) alvo.style.backgroundImage = `url(${parado})`;
    });
  } else if (url) {
    alvo.style.backgroundImage = `url(${url})`;
    pintados.set(alvo, url);
    parados.delete(alvo);
  } else {
    parados.delete(alvo);
    alvo.style.removeProperty("background-image");
    pintados.delete(alvo);
  }
}

/** A imagem de fundo que um elemento tem, ou vai ter ao entrar na tela. */
function fundoDe(alvo) {
  const { pintados, pedidos } = fundos();
  return pedidos.get(alvo) ?? pintados.get(alvo) ?? null;
}

/** Um elemento que entrou na tela com o fundo pedido: é agora que ele é pintado. */
function assentarOFundo(alvo) {
  const { pedidos, restos } = fundos();
  const pedido = pedidos.get(alvo);
  if (pedido === undefined) return;
  pedidos.delete(alvo);
  alvo.removeAttribute("data-fundo-pendente");
  // O resto do estilo, lido antes da imagem: é curto, e é o que `vestirComo`
  // compara depois sem precisar reler o `data:`.
  restos.set(alvo, alvo.getAttribute("style") ?? "");
  pintarOFundo(alvo, pedido, true);
}

/**
 * Pinta os fundos pedidos de uma árvore que **vai entrar na tela agora**. Quem
 * a põe no documento chama isto antes: o elemento entra já pintado, e ninguém
 * que observe a lista vê uma mudança depois da entrada. O observador abaixo
 * fica para quem entra sem avisar.
 */
function assentarOsFundosDe(raiz) {
  if (raiz.nodeType !== 1) return;
  if (raiz.hasAttribute("data-fundo-pendente")) assentarOFundo(raiz);
  raiz.querySelectorAll("[data-fundo-pendente]").forEach(assentarOFundo);
}

// Todo elemento que entra no documento com um fundo pedido é pintado ali.
if (typeof MutationObserver === "function" && typeof document !== "undefined" && document.documentElement) {
  new MutationObserver((mudancas) => {
    for (const mudanca of mudancas) {
      for (const no of mudanca.addedNodes) {
        assentarOsFundosDe(no);
      }
    }
  }).observe(document.documentElement, { childList: true, subtree: true });
}

/**
 * **O estilo em linha de um elemento com fundo, vestido sem reler a imagem.**
 * O novo foi montado solto e nunca levou a imagem; o velho a tem. Comparar os
 * dois atributos `style` era ler megabytes duas vezes por linha, a cada meio
 * segundo. Aqui se compara o resto (curto) com o que foi vestido da última
 * vez, e a imagem, pela anotação.
 */
function vestirOEstiloComFundo(velho, novo) {
  const { pintados, restos } = fundos();
  const resto = novo.getAttribute("style") ?? "";
  // A primeira vez diante de um elemento que foi pintado já na tela: se ele
  // só tem a imagem no estilo e o novo não traz mais nada, o resto já está
  // certo, e nada se escreve. `style.length` conta as propriedades sem ler o
  // texto delas.
  if (!restos.has(velho) && resto === "" && velho.style.length === (pintados.has(velho) ? 1 : 0)) {
    restos.set(velho, "");
  }
  if (restos.get(velho) !== resto) {
    velho.style.cssText = resto;
    restos.set(velho, resto);
    // O `cssText` levou a imagem embora junto com o resto.
    pintados.delete(velho);
  }
  pintarOFundo(velho, fundoDe(novo));
}

/** A cor do perfil oficial de uma pessoa (`#rrggbb`), ou `null` sem perfil. */
function corDoPerfilDe(id) {
  if (!id || typeof perfilOficial !== "function") return null;
  const cor = perfilOficial(id)?.cor;
  return typeof cor === "string" && /^#[0-9a-f]{6}$/i.test(cor) ? cor.toLowerCase() : null;
}

/**
 * **A capa de uma pessoa, pela precedência** (0.19, `docs/0.19/perfis-oficiais.md`
 * §5.2): a contribuição de outro MOD (escolha de quem hospeda) → a capa do
 * perfil oficial → nada. A mesma ordem do avatar, em `aplicarAvatar`.
 */
function capaDaPessoa(id) {
  return capaContribuida(id)
    ?? (typeof capaOficial === "function" ? capaOficial(id) : null);
}

/** Atualiza só as imagens: a chegada da mídia não remonta a chamada. */
function redesenharAvatares() {
  document.querySelectorAll("[data-pessoa-do-avatar]").forEach(aplicarAvatar);
}

/**
 * Põe a imagem de uma pessoa num quadrado, pela precedência (0.19, §5.2): a
 * contribuição de outro MOD (escolha de quem hospeda) → a foto do perfil
 * oficial → o ícone nativo → as iniciais.
 */
function aplicarAvatar(quadrado) {
  const id = quadrado.dataset.pessoaDoAvatar;
  const uri = id === "" ? null
    : (typeof avatarContribuido === "function" ? avatarContribuido(id) : null)
      || (typeof fotoOficial === "function" ? fotoOficial(id) : null)
      || retratos.get(Number(id)) || retratos.get(id)
      || (quadrado.matches?.(".ramal-trilha-avatar, .voice_room-pessoa-foto, .chamada-avatar, .mensagem-avatar")
        && $("tela-sessao")?.dataset?.moldura === "ramal" && idDoRetratoLocal === id
        && !CASCA.perfilDesktop?.perfilProprioNaVista()
        && (perfilPadraoAtual()?.foto?.url || $("boot-perfil-inicial")?.querySelector(".boot-perfil-foto")?.src));
  if (uri) {
    pintarOFundo(quadrado, uri);
    porODado(quadrado, "comRetrato", "sim");
    porOTexto(quadrado, "");
  } else {
    pintarOFundo(quadrado, null);
    delete quadrado.dataset.comRetrato;
    // O cartão da chamada já tem o nome por extenso. As iniciais são
    // decorativas e vêm do mesmo atributo no CSS, inclusive após trocar a foto.
    if (!quadrado.classList?.contains("chamada-avatar")) {
      porOTexto(quadrado, quadrado.dataset.iniciaisDoAvatar ?? "");
    }
  }
  return quadrado;
}
