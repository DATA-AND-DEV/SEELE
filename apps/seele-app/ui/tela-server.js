// SEELE — o Terminal server (`#tela-server`).
//
// A configuração local: o que é desta máquina e não deste servidor. Quatro seções —
// ÁUDIO, ATALHOS, IDENTIDADE e ATUALIZAÇÃO. As três primeiras são a forma do
// comp v3, §8; a última é o botão de atualizar do ADR 0026, que é posterior ao
// comp e cai aqui porque qual SEELE está instalado é a coisa mais **desta
// máquina** que existe.
//
// APARÊNCIA saiu. Ela era o comp inteiro numa chave só — LEGENDAS SIMPLES —, e
// aquela camada deixou de ser um modo: a nota ao lado de um controle é parte do
// controle e aparece sempre. Uma seção de configuração sem nada para configurar
// é uma promessa de que há o que ajustar ali, e não havia.
//
// Alcançável das duas telas vivas, e volta para a que a abriu. Escolher
// microfone antes de conectar é tão comum quanto durante, e uma configuração
// atrás da sessão poria o controle atrás da porta que ele serve para abrir.
//
// ---- não há SALVAR, e a ausência é a decisão ----
//
// O comp desenha `SALVAR`, `DESCARTAR` e um estado sujo. Nada disso está aqui.
// A escolha vale na hora, e o que a tela mostra é o que **está valendo** — a
// lista de microfones diz qual abriu, e não qual foi pedido. Confirmação por
// estado, não por botão: um `SALVAR` num painel de áudio promete que nada muda
// até apertá-lo, e isso é falso para som, porque você precisa ouvir o efeito
// para saber se escolheu certo.
//
// ---- o que este arquivo não decide ----
//
// Nada. A lista de dispositivos vem do Rust, a escolha vai para o Rust, e é lá
// que ela é gravada e aplicada. Este arquivo não sabe o que é um id de
// dispositivo: ele o desenha nunca e o devolve inteiro. O modo de voz é o mesmo
// acordo — os três nomes chegam e voltam como chegaram, e nada aqui sabe o que
// cada um faz com o microfone.

"use strict";

/** Para onde VOLTAR devolve. `null` enquanto esta tela está fechada. */
let telaDeOrigem = null;
let aberturaDosAjustes = 0;

/**
 * O id escolhido, ou `null` para o padrão da máquina.
 *
 * Guardado aqui só para desenhar qual linha está acesa entre uma leitura e a
 * seguinte. A verdade mora no disco, do lado do Rust; isto é uma cópia da
 * última resposta dele, e toda escolha o consulta de novo.
 */
const escolhidoDe = { captura: null, saida: null };

/**
 * Id do aparelho para o nome dele, de cada lado.
 *
 * Existe para a linha `PADRÃO DA MÁQUINA` poder dizer no que ela deu, quando o
 * padrão é a escolha. Ver [`marcarUmaLista`]: a lista é construída num lugar,
 * que tem os nomes, e marcada noutro, que só tem o id do que abriu.
 */
const nomeDe = { captura: new Map(), saida: new Map() };

/**
 * Os dois lados do áudio, e como cada um se pergunta ao Rust.
 *
 * Uma tabela e não duas cópias do mesmo desenho. Entrada e saída se escolhem
 * exatamente do mesmo jeito — listar, ler o escolhido, escolher, e mostrar o
 * que **abriu** e não o que foi pedido — e duas implementações paralelas dessa
 * mesma dança divergiriam na primeira correção que alguém fizesse só de um
 * lado. O `seele-audio` fez a mesma escolha na camada dele, com `Wanted` e
 * `DeviceChoice` carregando os dois lados juntos em vez de dois `Option` em
 * fila, e pelo mesmo motivo.
 *
 * Os comandos entram como chamadas escritas, e não como nomes em variável, e
 * isso não é estilo. `tests/frontend.rs` amarra cada `invoke("…")` a um comando
 * registrado em `main.rs`, nos dois sentidos, procurando o literal no texto —
 * um nome guardado numa variável some desse laço, e o guarda passa a dizer que
 * seis comandos vivos nunca são chamados. A primeira versão desta tabela fez
 * exatamente isso.
 */
const LADOS = [
  {
    chave: "captura",
    lista: "lista-microfones",
    listar: () => invoke("microfones"),
    lerEscolhido: () => invoke("microfone_escolhido"),
    escolher: (dispositivo) => invoke("escolher_microfone", { dispositivo }),
  },
  {
    chave: "saida",
    lista: "lista-saidas",
    listar: () => invoke("saidas"),
    lerEscolhido: () => invoke("saida_escolhida"),
    escolher: (dispositivo) => invoke("escolher_saida", { dispositivo }),
  },
];


/**
 * O que a porta de saída diz, conforme de onde se entrou.
 *
 * O comp escreve `VOLTAR AO SERVIDOR` e daqui isso só é verdade metade das vezes:
 * esta tela também abre da entrada, onde não há servidor nenhum para voltar. Um
 * botão que promete o lugar errado é pior que um botão genérico.
 */
const VOLTA = {
  "tela-boot": "Voltar ao início",
  "tela-sessao": "Voltar ao servidor",
};

// ------------------------------------------------------------------- seções

/**
 * Abre uma seção e fecha as outras.
 *
 * O título e o subtítulo saem do `data-titulo` e do `data-sub` do próprio
 * botão. Uma tabela em JavaScript com as mesmas oito frases seria uma segunda
 * lista para alguém esquecer de atualizar no dia em que uma seção mudar de
 * nome — e o comp já erra assim, com `SECOES` longe da marcação que a desenha.
 *
 * `aria-current` e não só a barra laranja: a barra é o que sobra em
 * monocromático, e o `aria-current` é o que atravessa para quem não vê nenhuma
 * das duas.
 */
// ---- o celular (< 700px): o ÍNDICE das seções e, ao tocar numa, a seção inteira com um botão que volta ao índice. `data-vista` mora em #tela-server.
const SERVER_ESTREITO = window.matchMedia ? window.matchMedia("(max-width: 700px)") : null;
let abrindoOServer = false;

function vistaDoServer(vista) {
  const tela = $("tela-server");
  if (tela.dataset.vista !== vista) tela.dataset.vista = vista;
}

// ---- as duas portas (Interface 2.0): a engrenagem junto ao nome abre a `pessoal`, o menu do nome do servidor a `servidor`.

/** A porta de uma seção: a do grupo dela (`data-porta-da-secao`), e `pessoal` sem marca. */
function portaDaSecao(botao) {
  return botao?.closest("[data-porta-da-secao]")?.dataset.portaDaSecao ?? "pessoal";
}

/** A seção aparece no índice desta porta? (A `tudo` lista todas.) */
function secaoNaPorta(botao, porta) {
  const dela = portaDaSecao(botao);
  return porta === "tudo" || dela === "ambas" || dela === porta;
}

/**
 * Põe a camada numa porta: o índice filtra pelo CSS (`navegacao-2.css`), e o
 * título diz qual das duas é. Os textos são de `FRASES_DAS_CONFIGURACOES`.
 */
function porNaPorta(porta) {
  const tela = $("tela-server");
  if (tela.dataset.porta !== porta) tela.dataset.porta = porta;
  const f = CASCA.modaisDoServidor?.ajustes.titulo(porta) ??
    FRASES_DAS_CONFIGURACOES[porta] ?? FRASES_DAS_CONFIGURACOES.pessoal;
  const titulo = $("server-marca-titulo");
  if (titulo && titulo.textContent !== f.titulo) titulo.textContent = f.titulo;
  tela.dataset.anuncio = f.anuncio;
}

/**
 * A primeira seção à vista na porta, para quando a lembrada é da outra. As que
 * são só desta porta antes das que as duas dividem (MODS): quem abriu as
 * configurações do servidor quer começar pelo servidor.
 */
function primeiraSecaoDaPorta(porta) {
  const visiveis = [...document.querySelectorAll(".server-secao[data-painel]")]
    .filter((botao) => secaoNaPorta(botao, porta) && !botao.closest("li")?.hidden);
  return visiveis.find((botao) => portaDaSecao(botao) === porta && botao.id !== "secao-cargos") ?? visiveis[0] ?? null;
}

function abrirSecao(id) {
  if (id === "secao-mods" && !$("secao-mods")) return;
  // **Abrir direto uma seção da outra porta troca de porta** (Interface 2.0):
  // a portaria abre A PORTA, e uma recusa leva à MICROFONE E SOM; o índice
  // acompanha, em vez de mostrar um painel que a coluna não lista.
  // (Com guarda: os testes que recortam esta função a rodam sem as portas.)
  const daSecao = typeof portaDaSecao === "function" ? portaDaSecao($(id)) : "ambas";
  const portaAgora = $("tela-server").dataset.porta;
  if (daSecao !== "ambas" && portaAgora !== "tudo" && daSecao !== portaAgora) porNaPorta(daSecao);
  // Qualquer abertura de seção que não seja a do próprio abrirServer (o toque na lista, um atalho de outra tela) mostra a seção.
  if (typeof CASCA === "object") CASCA.modaisDoServidor?.ajustes?.secao(id);
  const vinhaDoIndice = $("tela-server").dataset.vista === "indice";
  if (!abrindoOServer && SERVER_ESTREITO && SERVER_ESTREITO.matches) vistaDoServer("secao");
  if (id === "secao-mods" && $("secao-mods").hidden) id = "secao-audio";
  // Só as seções com painel: CARGOS E PERMISSÕES abre uma camada, e não um painel.
  for (const botao of document.querySelectorAll(".server-secao[data-painel]")) {
    const atual = botao.id === id;
    botao.setAttribute("aria-current", atual ? "true" : "false");
    $(botao.dataset.painel).hidden = !atual;
    // **E sair da seção de áudio para o teste.** Um microfone aberto por uma tela que ninguém está olhando é um microfone esquecido — a mesma
    // regra do push-to-talk que perde o foco. Antes do `continue`: ele pulava as seções que não são a atual, e o encerramento nunca rodava.
    // Para SÓ o teste do microfone, e só se há um (aberto ou a abrir); a voz da sala não é tocada.
    if (!atual && botao.dataset.painel === "painel-audio" && (relogioDoTeste !== null || testeVivo !== null)) {
      pararOTesteDeMicrofone().catch((falha) => console.warn("teste:", falha));
    }
    if (!atual) continue;
    // O título é o `data-titulo` do botão, já em frase normal (Interface 2.0).
    $("server-titulo").textContent = botao.dataset.titulo;
    $("server-subtitulo").textContent = botao.dataset.sub;
    // **Desenhada ao abrir, e não ao subir a janela.** As duas listas de MODS
    // leem disco e perguntam ao servidor hospedado; fazê-lo no arranque
    // custaria isso a toda pessoa que nunca abre esta seção. E elas mudam por
    // fora — instalar um MOD copiando a pasta à mão, hospedar depois de já
    // estar aqui —, então o momento certo de ler é o de olhar.
    if (atual && botao.dataset.painel === "painel-mods") {
      desenharMods().catch((falha) => console.warn("mods:", falha));
    }
    // Os domínios de prévia liberados pelo mesmo motivo das listas de MODS: a
    // escolha vive em disco e pode ter sido feita por outra janela desta máquina.
    // Os controles de voz pelo mesmo motivo das listas de MODS: a escolha vive
    // em disco e pode ter sido feita por outra janela desta máquina.
    if (atual && botao.dataset.painel === "painel-audio") {
      desenharQualidadeDaVoz().catch((falha) => console.warn("voz:", falha));
    }
    if (atual && botao.dataset.painel === "painel-identidade") {
      desenharPreviasConsentidas().catch((falha) => console.warn("prévias:", falha));
    }
    if (atual && botao.dataset.painel === "painel-versoes") {
      desenharPainelDeVersoes().catch((falha) => console.warn("versões:", falha));
    }
    // A malha pelo mesmo motivo: a escolha vive em disco e pode ter sido feita
    // por outra janela desta máquina.
    if (atual && botao.dataset.painel === "painel-malha") {
      desenharMalha().catch((falha) => console.warn("malha:", falha));
    }
    // CONEXÃO: o registro da entrada cresce depois de a seção existir (a
    // espera, a entrada direta), e é lido na hora de olhar.
    if (atual && botao.dataset.painel === "painel-conexao" && typeof desenharDetalhesDaConexao === "function") {
      desenharDetalhesDaConexao();
    }
    // REDE pelo mesmo motivo: o uso do mês muda a cada ligação que precisou dele.
    if (atual && botao.dataset.painel === "painel-rede") {
      desenharRede().catch((falha) => console.warn("rede:", falha));
    }
    // PONTE-NO-SERVIDOR-INICIO — a opção da ponte pode ter mudado noutra janela.
    if (atual && botao.dataset.painel === "painel-porta" && typeof desenharEntradasPelaPonte === "function") {
      desenharEntradasPelaPonte().catch((falha) => console.warn("ponte no servidor:", falha));
    }
    // PONTE-NO-SERVIDOR-FIM
    // CONTA-APP-INICIO — a conta pode ter mudado noutro aparelho desde a última vez.
    if (atual && botao.dataset.painel === "painel-conta" && typeof desenharConta === "function") {
      desenharConta().catch((falha) => console.warn("conta:", falha));
    }
    // CONTA-APP-FIM
  }
  // Na janela estreita, abrir uma seção esconde a lista, e com ela o botão que tinha o foco: o foco vai para o título da seção (que não é
  // controle, `tabindex="-1"`), e o leitor de tela começa por ele. O SEÇÕES devolve o foco ao botão da seção que estava aberta.
  if (vinhaDoIndice && !abrindoOServer && SERVER_ESTREITO && SERVER_ESTREITO.matches) {
    $("server-titulo").tabIndex = -1;
    $("server-titulo").focus({ preventScroll: true });
  }
  // **A seção nova começa no começo dela.**
  //
  // A validação nativa de 20/09/2026: «ao trocar da gestão de MODs para
  // Microfone e som, a área abriu com o começo do conteúdo acima da região
  // visível; rolar para cima recuperou os títulos». A rolagem é do painel
  // inteiro, e ele não é recriado ao trocar de seção — então a posição da
  // seção anterior fica, e a nova nasce no meio de si mesma.
  //
  // Herdar a rolagem tem sentido quando se volta ao mesmo lugar; entre duas
  // seções diferentes ela é uma posição sem contexto nenhum.
  const painel = document.querySelector(".server-painel");
  if (painel) painel.scrollTop = 0;
}

// ------------------------------------------------------------------- desenho

/**
 * A lista de microfones, com o escolhido aceso.
 *
 * A linha de cima é sempre o padrão da máquina. Não é um dispositivo: é a
 * ausência de escolha, e ela precisa ser escolhível de volta — sem ela, quem
 * experimentou uma interface e a desconectou ficaria com uma preferência
 * apontando para um aparelho que não existe mais e sem nada na tela que a
 * desfaça.
 */
async function desenharDispositivos() {
  await Promise.all(LADOS.map(desenharUmLado));
}

async function desenharUmLado(lado) {
  let dispositivos;
  let escolhido;
  try {
    [dispositivos, escolhido] = await Promise.all([
      lado.listar(),
      lado.lerEscolhido(),
    ]);
  } catch (falha) {
    // **A recusa esperada do celular.** Na página do navegador a ponte recusa
    // `saidas` e `saida_escolhida` com a frase «o celular toca pela saída de som
    // do sistema» (`RecusaDaPonte`): é o que a página não faz, e não uma falha.
    // Sem este desvio a recusa subia por `abrirServer` como promessa sem dono
    // (um PAGEERROR a cada ida a AJUSTES), e a lista ficava como estava. Só a
    // `RecusaDaPonte` é tratada; qualquer outra falha — a do desktop inclusive —
    // continua subindo como antes.
    if (!falha?.RecusaDaPonte) throw falha;
    escolhidoDe[lado.chave] = null;
    nomeDe[lado.chave] = new Map();
    repovoar($(lado.lista), [elemento("li", "server-dispositivos-vazio", fraseDeErro(falha))]);
    return;
  }
  escolhidoDe[lado.chave] = escolhido ?? null;
  nomeDe[lado.chave] = new Map(dispositivos.map((d) => [d.id, d.name]));

  const lista = $(lado.lista);
  if (dispositivos.length === 0) {
    // Lista vazia é "a máquina não quis enumerar", e não "não há aparelho".
    // Quem escreve a segunda frase aqui mente para quem tem áudio funcionando.
    const vazio = elemento("li", "server-dispositivos-vazio", "Nenhum dispositivo encontrado neste aparelho");
    repovoar(lista, [vazio]);
    return;
  }

  const linhas = [linhaDeDispositivo(lado, "", "Padrão do sistema", false)];
  for (const dispositivo of dispositivos) {
    linhas.push(linhaDeDispositivo(lado, dispositivo.id, dispositivo.name, dispositivo.default));
  }
  repovoar(lista, linhas);
  // Marcadas na mesma tarefa em que nascem. Deixar para o snapshot seguinte
  // deixaria um quadro com a lista inteira apagada, e o quadro apagado é o que
  // diz "nenhum destes está escolhido".
  marcarLinhas(null);
}

/**
 * Uma linha da lista, de qualquer um dos dois lados. `id` vazio é o padrão da
 * máquina, que não é dispositivo nenhum: é a ausência de escolha, e precisa ser
 * escolhível de volta — sem ela, quem experimentou uma interface e a
 * desconectou ficaria com uma preferência apontando para um aparelho que não
 * existe mais e sem nada na tela que a desfaça.
 */
function linhaDeDispositivo(lado, id, nome, ehPadrao) {
  const linha = elemento("li");
  const botao = elemento("button", "server-dispositivo");
  botao.type = "button";
  botao.dataset.dispositivo = id;
  botao.dataset.padrao = ehPadrao ? "sim" : "nao";
  botao.append(
    elemento("span", "server-dispositivo-nome", nome),
    elemento("span", "server-dispositivo-marca"),
  );
  // O id sai daqui exatamente como entrou. Nada nesta janela o interpreta —
  // vazio vira `null`, que é como o Rust escreve "o padrão da máquina".
  botao.addEventListener("click", () => escolher(lado, id === "" ? null : id));

  linha.append(botao);
  return linha;
}

/**
 * Acende o que está escolhido e diz o que está aberto.
 *
 * São duas coisas e não uma, e é a divergência entre elas que esta tela existe
 * para mostrar: o escolhido é o que ficou gravado, e o aberto é o que a máquina
 * conseguiu abrir. Empatam na maior parte do tempo e separam justamente quando
 * importa — a interface escolhida ontem que está desconectada hoje aparece como
 * ESCOLHIDO, e o microfone embutido que assumiu o lugar dela como EM USO. Uma
 * tela que desenhasse só o primeiro chamaria a escolha de realidade.
 *
 * É também o que substitui o `SALVAR` do comp: não há o que confirmar quando a
 * tela já diz o que está valendo.
 *
 * A marca é texto, e não só a barra laranja: `specs/06-clientes-gui.md` proíbe
 * informação transmitida só por cor.
 */
function marcarLinhas(snapshot) {
  // Os dois campos são lidos aqui, e não na tabela `LADOS`, porque são a coisa
  // que esta função existe para comparar: `capture` e `playback` são o que o
  // `Snapshot` diz ter **aberto**, contra o que ficou gravado.
  marcarUmaLista("captura", $("lista-microfones"), snapshot?.capture?.id ?? null);
  marcarUmaLista("saida", $("lista-saidas"), snapshot?.playback?.id ?? null);
}

function marcarUmaLista(chave, lista, aberto) {
  for (const botao of lista.querySelectorAll(".server-dispositivo")) {
    const id = botao.dataset.dispositivo === "" ? null : botao.dataset.dispositivo;
    const escolhido = escolhidoDe[chave] === id;
    botao.dataset.escolhido = escolhido ? "sim" : "nao";

    let marca = "";
    if (aberto !== null && aberto === id) marca = "Em uso";
    else if (escolhido) marca = "Escolhido";
    else if (botao.dataset.padrao === "sim") marca = "Padrão";

    const alvo = botao.querySelector(".server-dispositivo-marca");
    if (alvo) alvo.textContent = marca;

    // **A linha do padrão diz no que ela deu**, e isto é conserto de leitura,
    // não enfeite.
    //
    // `PADRÃO DA MÁQUINA` não é um aparelho: é a ausência de escolha. Então ela
    // nunca pode carregar `EM USO`, que sai do id do que o `Voice` abriu —
    // quem escolhe o padrão lê `ESCOLHIDO` numa linha e `EM USO` noutra e
    // conclui, com toda a razão de quem só tem a tela para ler, que a ordem foi
    // gravada e não cumprida. Foi o relato: «mostra o microfone escolhido, mas
    // o outro como em uso». Não havia defeito embaixo — as duas linhas eram o
    // mesmo aparelho, e a tela é que não dizia isso.
    //
    // O nome resolvido e não uma terceira marca: `ESCOLHIDO · EM USO` nas duas
    // linhas faria duas linhas dizerem que estão em uso, que é a mesma
    // confusão do avesso.
    // `id === null` e **não** `dataset.padrao`: aquele marca o aparelho que o
    // sistema tem como padrão, e esta é a linha da ausência de escolha, que
    // nasce com `ehPadrao` falso. Escrevi a comparação errada primeiro, e ela
    // teria renomeado o aparelho em vez da linha.
    if (id !== null) continue;
    const nome = botao.querySelector(".server-dispositivo-nome");
    if (!nome) continue;

    // **O que a linha diz depende de o padrão ser a escolha.**
    //
    // O aparelho aberto só é o «no que o padrão deu» quando ninguém escolheu
    // outro: com o monitor 27QHD240 escolhido à mão e os alto-falantes do
    // MacBook como padrão do macOS, a linha dizia `PADRÃO DA MÁQUINA · 27QHD240`
    // e, logo abaixo, os alto-falantes saíam marcados `PADRÃO` — a tela chamava
    // de padrão da máquina o aparelho que a pessoa mesma escolheu, e o padrão
    // de verdade aparecia como se fosse outra coisa (pendência 54).
    //
    // Com um aparelho escolhido, a linha diz o padrão **do sistema**, a linha de
    // `dataset.padrao === "sim"`: é o que a pessoa teria se a escolhesse de
    // volta. Sem nenhuma linha marcada, a máquina não disse qual é o padrão, e
    // a linha fica sem nome em vez de inventar um.
    let resolvido = null;
    if (escolhidoDe[chave] !== null) {
      resolvido = lista.querySelector(
        '.server-dispositivo[data-padrao="sim"] .server-dispositivo-nome',
      )?.textContent;
    } else if (aberto !== null) {
      resolvido = nomeDe[chave].get(aberto);
    }
    nome.textContent = resolvido
      ? `Padrão do sistema · ${resolvido}`
      : "Padrão do sistema";
  }
}

/**
 * O medidor de entrada, do mesmo `input_level` que a telemetria da sessão lê.
 *
 * Sem sessão não há nível. Um medidor parado em zero diria "seu microfone não
 * capta nada", que é uma frase diferente e falsa — daí o travessão.
 */
function desenharNivel(snapshot) {
  const medidor = $("server-nivel");
  const nota = $("server-nivel-nota");
  if (!snapshot || !snapshot.audio_available) {
    medidor.dataset.vivo = "nao";
    // **Sem voz, a linha sai do estado da abertura** — pendência 52. O áudio
    // só abre dentro de uma sala, então fora dela não há voz e não falta nada:
    // a linha diz onde a pessoa está, e não que ela está sem áudio. Ver
    // `ABERTURA_DO_AUDIO`.
    const abertura = snapshot
      ? ABERTURA_DO_AUDIO[snapshot.abertura_do_audio] ?? ABERTURA_DO_AUDIO.fora_de_sala
      : null;
    medidor.textContent = abertura?.medidor ?? "— sem conexão";
    // **A frase de baixo sai do mesmo estado que a de cima** — U08. Ela era
    // fixa, e dizia «Fale normalmente: os blocos sobem com a sua voz» debaixo
    // de um medidor que acabara de dizer que não há sessão de áudio.
    if (nota) {
      const foraDeSala = !snapshot || snapshot.abertura_do_audio === "fora_de_sala";
      nota.textContent = foraDeSala ? "" : (abertura?.frase ?? "");
      nota.hidden = !nota.textContent;
    }
    return;
  }
  if (nota) { nota.textContent = ""; nota.hidden = true; }

  const nivel = Math.max(0, Math.min(1, snapshot.telemetry.input_level));
  medidor.dataset.vivo = "sim";
  // O número acompanha os blocos pela mesma regra que a marca acompanha a cor:
  // a forma sozinha não é legível em monocromático nem por leitor de tela.
  // A barra é desenho do CSS (`--parte`); o texto é só o número, que é o que o leitor de tela lê.
  medidor.style.setProperty("--parte", `${Math.round(nivel * 100)}%`);
  medidor.textContent = `${Math.round(nivel * 100)}%`;
}

/**
 * Qual dos três modos do microfone está valendo.
 *
 * Três e não a chave de sim ou não do comp: uma chave de dois lados esconderia
 * o terceiro estado — o aberto, que é justamente o que ninguém quer ligar sem
 * saber. `aria-pressed` carrega a escolha para quem não vê o preenchimento.
 *
 * **Um dos três está sempre marcado.** Sem sessão, `gravado` é o que vai valer
 * na próxima: a escolha ou, sem escolha, o padrão desta instalação — a voz para
 * quem chegou, a tecla para quem já usava (`modo_de_voz_escolhido`, no Rust).
 * Antes ele era só a escolha, e quem nunca escolheu via três botões apagados.
 *
 * **Sem sessão eles funcionam**, e isto mudou. O texto aqui dizia que ficavam
 * apagados porque «`set_voice_mode` fala com uma sessão aberta, e não há
 * preferência em disco que os lembre» — as duas metades deixaram de ser
 * verdade no mesmo commit: o comando passou a gravar antes de aplicar, e
 * `preferences` ganhou a linha `voice_mode`.
 *
 * Então escolher o modo na tela de entrada vale, e vale para a próxima conexão.
 * Com sessão, o que manda é o `snapshot` — é o que o microfone está fazendo de
 * verdade, e ele vence o que estava escrito.
 *
 * @param {object|null} snapshot a sessão, ou `null` quando não há
 * @param {string|null} gravado o modo que vai valer, para quando não há sessão
 */
function desenharModos(snapshot, gravado) {
  const valendo = snapshot ? snapshot.voice_mode : gravado;
  for (const botao of document.querySelectorAll(".server-modo")) {
    botao.disabled = false;
    botao.removeAttribute("title");
    botao.setAttribute("aria-pressed", valendo === botao.dataset.modo);
  }
}

/**
 * O apelido em uso.
 *
 * O único dado de identidade que esta janela alcança sem um comando novo. A
 * chave em si está em disco (ADR 0017) e nada a lê para cá — daí não haver tipo,
 * impressão digital nem data nesta seção, e nem molduras vazias no lugar delas.
 *
 * Sem sessão não há apelido reivindicado, e o travessão é a resposta certa: o
 * nome que se digita na entrada só vira o seu depois que o PERSISTENCE o vincula.
 */
function desenharIdentidade(snapshot) {
  const alvo = $("server-apelido");
  if (CASCA.modaisDoServidor) {
    const f = FRASES_DO_RAMAL.preferencias;
    const padrao = perfilPadraoAtual()?.nome_exibido?.trim() || $("boot-perfil-nome")?.textContent.trim();
    const nome = padrao && padrao !== "—" ? padrao : "";
    porOTexto(alvo.parentElement.querySelector(".rotulo"), f.nomePadrao);
    porOTexto(alvo, nome || f.semNome);
    alvo.classList.toggle("ausente", !nome);
    porOTexto($("server-identidade-frase"), f.identidade);
    return;
  }
  const apelido = apelidoApresentado(snapshot?.me, snapshot?.nickname ?? "", snapshot?.identidades_apresentadas ?? {});
  // **Fora de servidor, o travessão não responde nada** — U09.
  //
  // «Identidade fora de servidor mostra apelido `——` e fala em "neste
  // servidor".» O travessão é o que este produto escreve onde não mediu, e ele
  // está certo dentro de uma sessão: ali há um apelido, e ele pode estar em
  // branco. Fora dela não há **pergunta**: nenhum servidor reservou nada, e um
  // travessão faz parecer que algo falhou.
  //
  // Um estado vazio contextual é o que a auditoria pediu, e ele é uma frase e
  // não um símbolo.
  const foraDeSessao = !snapshot;
  alvo.textContent = foraDeSessao
    ? "Você ainda não entrou num servidor"
    : (apelido === "" ? "sem apelido reservado aqui" : apelido);
  alvo.classList.toggle("ausente", foraDeSessao || apelido === "");

  // A frase acompanha o estado, em vez de falar de um servidor que pode não
  // existir. A chave é do dispositivo e vale sempre; o apelido é por servidor.
  const frase = $("server-identidade-frase");
  if (!frase) return;
  frase.textContent = foraDeSessao
    ? "Sua identidade fica neste aparelho e é a mesma em todos os servidores. O nome que aparece pode mudar de um servidor para outro."
    : "Neste servidor, seu nome está reservado para a sua identidade: ninguém mais pode usá-lo.";
}

/**
 * Os domínios cuja prévia automática foi liberada, e o botão que desfaz cada um.
 *
 * ADR 0053. A lista existe para poder ser desfeita: um consentimento dado num
 * clique e invisível depois é um consentimento que ninguém revoga — e aí «por
 * domínio, uma vez» vira «para sempre, sem lembrar de quem».
 *
 * Lida do disco a cada abertura desta seção, e não guardada: outra janela desta
 * máquina pode ter liberado um domínio no meio.
 */
async function desenharPreviasConsentidas() {
  const lista = $("server-previas");
  const vazio = $("server-previas-vazio");
  if (!lista) return;
  let dominios = [];
  try {
    dominios = await invoke("previas_consentidas");
  } catch (falha) {
    console.warn("prévias consentidas:", falha);
  }
  vazio.hidden = dominios.length > 0;
  const itens = dominios.map((dominio) => {
    const item = elemento("li", "server-lista-item");
    item.append(elemento("span", "server-lista-valor", dominio));
    const botao = elemento("button", "server-lista-acao", "Esquecer");
    botao.type = "button";
    botao.dataset.esquecerPrevia = dominio;
    botao.title = `Imagens de ${dominio} voltam a pedir permissão antes de aparecer`;
    item.append(botao);
    return item;
  });
  repovoar(lista, itens);
}

// O clique de desfazer, por delegação: a lista é reconstruída a cada abertura, e
// um ouvinte por botão seria um ouvinte jogado fora a cada desenho.
$("server-previas")?.addEventListener("click", async (evento) => {
  const botao = evento.target.closest?.("[data-esquecer-previa]");
  if (!botao) return;
  try {
    await invoke("esquecer_previa", { dominio: botao.dataset.esquecerPrevia });
  } catch (falha) {
    console.warn("esquecer prévia:", falha);
  }
  await desenharPreviasConsentidas();
});

// ------------------------------------------------- qualidade de voz (F01, F02)
//
// Três controles e um teste, e eles moram juntos porque respondem à mesma
// pergunta: **o que sai deste microfone?**

/** Os controles de voz que estão valendo, ou `null` se não deu para ler. */
let controlesDaVoz = null;

/** O relógio que lê o teste de microfone enquanto ele roda, ou `null`. */
let relogioDoTeste = null;

/**
 * O corte que o portão está usando de verdade, em dBFS, ou `null` sem medida.
 *
 * **Dois números, e o que decide é este.** No padrão, o limiar acompanha o ruído
 * medido — a régua mostra o alvo, e o portão corta acima dele enquanto houver
 * ruído. Desenhar a marca na régua enganaria exatamente quem abriu o teste para
 * descobrir por que o microfone não abre: a barra passaria de uma marca que não
 * decide nada. Ver `EstadoDoTesteDeMicrofone::corte_dbfs`.
 *
 * `null` fora do teste, porque fora dele não há medida — e ali a régua é a melhor
 * resposta que existe.
 */
let corteMedidoDbfs = null;

/**
 * Lê os controles do Rust e desenha os três.
 *
 * Lidos e não guardados aqui: o padrão da sensibilidade depende de a redução de
 * ruído estar ligada, e essa regra é do núcleo. Uma cópia dela em JavaScript
 * seria uma segunda decisão sobre a mesma régua, esperando para discordar.
 */
async function desenharQualidadeDaVoz() {
  try {
    controlesDaVoz = await invoke("controles_da_voz");
  } catch (falha) {
    console.warn("controles da voz:", falha);
    return;
  }
  const filtro = $("server-reducao-de-ruido");
  if (filtro) filtro.checked = controlesDaVoz.supressao > 0;

  const regua = $("server-sensibilidade");
  const valor = $("server-sensibilidade-valor");
  if (regua) {
    // Os extremos vêm do Rust — ver `ControlesDaVoz`.
    regua.min = String(controlesDaVoz.abertura_minima_dbfs);
    regua.max = String(controlesDaVoz.abertura_maxima_dbfs);
    if (document.activeElement !== regua) {
      regua.value = String(controlesDaVoz.abertura_dbfs);
    }
  }
  if (valor) {
    // O número, e se ele é escolha ou padrão. «Padrão» por extenso porque um
    // número que ninguém escolheu, mostrado como escolha, faz a pessoa achar que
    // já mexeu nisso.
    valor.textContent = controlesDaVoz.abertura_escolhida
      ? `${controlesDaVoz.abertura_dbfs.toFixed(1)} dB`
      : `${controlesDaVoz.abertura_dbfs.toFixed(1)} dB · padrão`;
  }
  const padrao = $("server-sensibilidade-padrao");
  if (padrao) padrao.hidden = !controlesDaVoz.abertura_escolhida;
  desenharCorteDoMedidor();
}

/**
 * Onde o corte da transmissão cai na barra do medidor.
 *
 * A barra vai do extremo sensível ao extremo surdo da mesma faixa do controle, e
 * a marca do corte é a sensibilidade escolhida. Sem ela um medidor é só uma
 * barra que se mexe: o que a pessoa está ajustando é **onde** ela corta.
 */
function desenharCorteDoMedidor() {
  const corte = $("server-nivel-corte");
  if (!corte || !controlesDaVoz) return;
  // O medido quando há medida; a régua quando não há. Ver `corteMedidoDbfs`.
  const onde = corteMedidoDbfs ?? controlesDaVoz.abertura_dbfs;
  corte.style.left = `${porcentoNaBarra(onde)}%`;
}

/** Onde um nível em dBFS cai na barra, de 0 a 100. */
function porcentoNaBarra(dbfs) {
  if (!controlesDaVoz) return 0;
  const { abertura_minima_dbfs: piso, abertura_maxima_dbfs: teto } = controlesDaVoz;
  const faixa = teto - piso;
  if (faixa <= 0) return 0;
  return Math.max(0, Math.min(100, ((dbfs - piso) / faixa) * 100));
}

$("server-reducao-de-ruido")?.addEventListener("change", async (evento) => {
  try {
    await invoke("ajustar_reducao_de_ruido", { forca: evento.target.checked ? 1 : 0 });
  } catch (falha) {
    console.warn("redução de ruído:", falha);
  }
  await desenharQualidadeDaVoz();
});

// `input` e não `change`: a sensibilidade é contínua, e o teste ao lado existe
// para a pessoa ouvir a diferença enquanto arrasta. Esperar a soltura faria o
// controle parecer emperrado.
$("server-sensibilidade")?.addEventListener("input", async (evento) => {
  const dbfs = Number(evento.target.value);
  try {
    await invoke("ajustar_sensibilidade_da_voz", { dbfs });
  } catch (falha) {
    console.warn("sensibilidade da voz:", falha);
  }
  await desenharQualidadeDaVoz();
});

$("server-sensibilidade-padrao")?.addEventListener("click", async () => {
  try {
    // `null` é «volte ao padrão», e não um número: o padrão depende da redução de
    // ruído, e gravar o valor que ele tinha agora o congelaria.
    await invoke("ajustar_sensibilidade_da_voz", { dbfs: null });
  } catch (falha) {
    console.warn("sensibilidade da voz:", falha);
  }
  await desenharQualidadeDaVoz();
});

// **O ciclo do teste do microfone é UM só, em ordem.** O backend tem um teste (um slot) e responde em ordem de chegada, então:
//   - `abrir` e `fechar` entram numa FILA (`filaDoTeste`): nenhum par de invokes corre ao mesmo tempo, e um fechar lento termina antes de o abrir
//     seguinte sair;
//   - cada COMEÇAR toma uma GERAÇÃO; parar, abandonar, fechar a tela, trocar de seção e o SEÇÕES a incrementam;
//   - TODA continuação depois de um `await` (a abertura, a leitura do estado, o monitoramento) confere a geração antes de tocar a UI ou de chamar
//     PARAR: uma resposta velha não esconde, não re-rotula e não encerra um teste novo;
//   - COMEÇAR é ignorado enquanto uma abertura está pendente (`abrindoOTeste`): o duplo clique não abre dois.
// Quem encerra um teste pendente é o `fechar` que PARAR enfileirou DEPOIS do abrir dele: não há fechar «tardio» solto que pudesse matar o novo.
let geracaoDoTeste = 0;
let testeVivo = null;
let abrindoOTeste = false;
let filaDoTeste = Promise.resolve();

/** Põe uma operação do teste (abrir/fechar) na fila: ela só começa quando as anteriores terminaram, bem ou mal. */
function naFilaDoTeste(operacao) {
  const rodando = filaDoTeste.then(operacao, operacao);
  filaDoTeste = rodando.catch(() => {});
  return rodando;
}

$("server-testar-microfone")?.addEventListener("click", async () => {
  if (relogioDoTeste !== null) {
    await pararOTesteDeMicrofone();
    return;
  }
  // Uma abertura já pendente: o segundo clique não abre outra.
  if (abrindoOTeste) return;
  const minha = ++geracaoDoTeste;
  testeVivo = minha;
  abrindoOTeste = true;
  try {
    await naFilaDoTeste(() => invoke("abrir_teste_de_microfone"));
  } catch (falha) {
    if (minha !== geracaoDoTeste) return;
    testeVivo = null;
    abrindoOTeste = false;
    $("server-nivel-frase").textContent = fraseDeErro(falha);
    $("server-nivel-da-voz").hidden = false;
    return;
  }
  // Foi parado, abandonado ou trocado enquanto a abertura estava pendente: não reabre a UI (o fechar que PARAR enfileirou encerra este).
  if (minha !== geracaoDoTeste) return;
  abrindoOTeste = false;
  $("server-testar-microfone").textContent = "Parar o teste";
  $("server-ouvir-microfone").hidden = false;
  $("server-nivel-da-voz").hidden = false;
  // Dez vezes por segundo: o medidor tem de acompanhar a fala, e um quadro de
  // áudio são 20 ms — ler mais depressa que isso leria o mesmo número duas vezes.
  relogioDoTeste = setInterval(() => {
    lerOTesteDeMicrofone(minha).catch((falha) => console.warn("teste de microfone:", falha));
  }, 100);
});

$("server-ouvir-microfone")?.addEventListener("click", async () => {
  const botao = $("server-ouvir-microfone");
  const ligado = botao.getAttribute("aria-pressed") !== "true";
  const minha = geracaoDoTeste;
  try {
    await invoke("monitorar_o_microfone", { ligado });
  } catch (falha) {
    console.warn("monitorar o microfone:", falha);
  }
  // O teste mudou (parou, ou outro começou) enquanto a resposta vinha: ela não toca a UI de quem não a pediu.
  if (minha !== geracaoDoTeste) return;
  botao.setAttribute("aria-pressed", ligado ? "true" : "false");
  botao.textContent = ligado ? "Parar de ouvir" : "Ouvir a minha voz";
});

/** Lê o teste e desenha o medidor. */
async function lerOTesteDeMicrofone(minha) {
  const estado = await invoke("estado_do_teste_de_microfone");
  // Uma leitura VELHA (o teste parou ou outro começou enquanto ela vinha) não desenha, não para nada e não mexe na UI.
  if (minha !== geracaoDoTeste) return;
  if (!estado) {
    await pararOTesteDeMicrofone();
    return;
  }
  if (estado.falha) {
    $("server-nivel-frase").textContent = estado.falha;
    await pararOTesteDeMicrofone();
    return;
  }
  // A marca do corte segue a medida enquanto o teste roda.
  corteMedidoDbfs = estado.corte_dbfs;
  desenharCorteDoMedidor();
  $("server-nivel-preenchido").style.width = `${porcentoNaBarra(estado.nivel_dbfs)}%`;
  // O estado na própria barra, e não no contêiner — ver a nota na folha de
  // estilo sobre o guarda das classes desenhadas por duas regras.
  $("server-nivel-preenchido").dataset.aberto = estado.aberto ? "sim" : "nao";
  // **As três coisas que a pessoa está tentando descobrir**, numa frase: o nível,
  // se está transmitindo agora, e quantas vezes abriu. A terceira é a que responde
  // «o ventilador está abrindo isto?» sem ninguém precisar ouvir — com a sala em
  // silêncio, ela tem de ficar parada.
  //
  // **E o corte, quando ele não é o da régua.** O limiar sobe com o ruído da
  // sala, e sem esta frase a pessoa arrasta a régua até o fim sensível e o
  // microfone continua sem abrir, sem nada na tela explicando por quê. É o
  // «o produto sabe e não conta» na forma em que ele custa mais.
  const subiu = controlesDaVoz && estado.corte_dbfs > controlesDaVoz.abertura_dbfs + 0.5;
  $("server-nivel-frase").textContent =
    `${estado.aberto ? "Falando" : "Em silêncio"} · ` +
    `o microfone ligou ${estado.aberturas} ${estado.aberturas === 1 ? "vez" : "vezes"}` +
    ` · nível ${estado.nivel_dbfs.toFixed(1)} dB` +
    (subiu ? ` · o barulho do ambiente está alto; o microfone só liga com voz mais forte (a partir de ${estado.corte_dbfs.toFixed(1)} dB)` : "");
}

/** Fecha o teste e devolve os botões ao estado parado. */
async function pararOTesteDeMicrofone() {
  geracaoDoTeste += 1;
  testeVivo = null;
  abrindoOTeste = false;
  if (relogioDoTeste !== null) {
    clearInterval(relogioDoTeste);
    relogioDoTeste = null;
  }
  // **A UI volta ao parado AGORA, antes do `await`**: o fechar pode demorar, e um COMEÇAR novo no meio dele não pode ser re-rotulado nem
  // escondido por um reset que chegasse depois.
  const botao = $("server-testar-microfone");
  if (botao) botao.textContent = "Começar o teste";
  const ouvir = $("server-ouvir-microfone");
  if (ouvir) {
    ouvir.hidden = true;
    ouvir.setAttribute("aria-pressed", "false");
    ouvir.textContent = "Ouvir a minha voz";
  }
  const medidor = $("server-nivel-da-voz");
  if (medidor) medidor.hidden = true;
  // Sem teste não há medida, e a marca volta para a régua.
  corteMedidoDbfs = null;
  desenharCorteDoMedidor();
  try {
    await naFilaDoTeste(() => invoke("fechar_teste_de_microfone"));
  } catch (falha) {
    console.warn("fechar teste de microfone:", falha);
  }
}

// --------------------------------------------------------------------- ações

/** Escolhe um microfone, ou volta para o padrão da máquina com `null`. */
async function escolher(lado, id) {
  const erro = $("server-erro");
  erro.hidden = true;
  try {
    await lado.escolher(id);
  } catch (falha) {
    // Revelar antes de escrever: `role="alert"` não anuncia o que já estava na
    // página enquanto ela estava escondida.
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
  }
  await desenharDispositivos();
  await atualizarServer();
}

/** Troca o modo do microfone. O nome do modo volta como chegou. */
async function escolherModo(modo) {
  try {
    await invoke("set_voice_mode", { mode: modo });
    // Quem escolheu um modo achou o lugar que o aviso do microfone por voz
    // ensina: ele não precisa mais ser dito (`tela-sessao.js`).
    marcarOAvisoDoMicrofoneComoLido();
  } catch (falha) {
    // Gravar é o que pode falhar; aplicar sem sessão não é falha. Um aviso e
    // o redesenho abaixo, que mostra o que ficou valendo de verdade.
    console.warn("set_voice_mode:", falha);
  }
  await atualizarServer();
}

/** Abre a configuração, lembrando de onde. */
async function abrirServer(origem, porta = origem === "tela-sessao" ? "pessoal" : "tudo") {
  // Com a tela de origem ainda visível, ou não há foco a lembrar: é o que
  // devolve a engrenagem — ou o TERMINAL SERVER da entrada — a quem a apertou.
  const vez = ++aberturaDosAjustes;
  guardarFoco(origem);
  // A Início pode manter uma sessão conectada em segundo plano. No desktop
  // só uma ação explícita de administração abre as opções do servidor.
  if (CASCA.modaisDoServidor && porta === "tudo") porta = "pessoal";
  porNaPorta(porta);
  const lembrada = document.querySelector('.server-secao[aria-current="true"]');
  if (!lembrada || lembrada.closest("li")?.hidden || !secaoNaPorta(lembrada, porta)) {
    const primeira = primeiraSecaoDaPorta(porta);
    if (primeira) {
      abrindoOServer = true;
      try {
        abrirSecao(primeira.id);
      } finally {
        abrindoOServer = false;
      }
    }
  }
  // A tela de origem **fica visível atrás**: este é um diálogo desde a 0.9.0,
  // e o que está atrás é justamente o que se está tentando consertar.
  telaDeOrigem = origem;
  vistaDoServer("indice");
  $("tela-server").hidden = false;
  $("server-erro").hidden = true;
  // A tecla gravada, relida a cada abertura: ela pode ter sido trocada noutra
  // janela, e a lista de atalhos que mente é o defeito que esta linha impede.
  recarregarTeclaDeFalar().then(desenharTeclaDeFalar);
  conferirMicrofone().catch((falha) => console.warn("microfone:", falha));
  // A recusa da seção do servidor some junto: ela é sobre o arquivo que alguém
  // escolheu da última vez, e reabrir a tela não é tentar de novo.
  $("server-servidor-erro").hidden = true;
  $("server-voltar-texto").textContent = VOLTA[origem] ?? "Voltar";
  // **A faixa de contexto certa no primeiro quadro.** A tela já está visível
  // (`hidden = false` acima), e o primeiro `await` desta função entrega o
  // quadro ao navegador. `atualizarServer` escreve a faixa antes do primeiro
  // `await` dele; chamado aqui, antes de qualquer espera, ele a escreve na mesma
  // tarefa que mostra a tela. A rodada 2 só o chamava depois da lista de
  // aparelhos, e os primeiros quadros diziam a faixa da abertura anterior —
  // «segura ESPAÇO» com o microfone já mudo, ou a sala de uma sessão que acabou.
  //
  // Sem `await`, e o `atualizarServer` de depois da lista continua: a lista
  // nasce marcada sem retrato (`marcarLinhas(null)`), e é a segunda leitura que
  // põe EM USO nela. Esperar esta primeira antes da lista deixaria o EM USO
  // apagado até o próximo ciclo de 500 ms. Esconder a faixa ao fechar também
  // tiraria o texto velho, mas seria um segundo escritor, e a tela abriria sem
  // faixa em vez de com a certa.
  atualizarServer().catch((falha) => console.warn("configuração:", falha));
  await desenharDispositivos();
  if (vez !== aberturaDosAjustes) return;
  await atualizarServer();
  if (vez !== aberturaDosAjustes) return;
  // A janela pode ter aberto uma caixa sobre ela durante o carregamento.
  if (outraCaixaSobreOsAjustes()) return;
  // A seção lembrada precisa reler a sessão: ela pode ter aberto antes de hospedar.
  const selecionada = document.querySelector('.server-secao[aria-current="true"]');
  abrindoOServer = true;
  try {
    if (selecionada && !selecionada.hidden) abrirSecao(selecionada.id);
  } finally {
    abrindoOServer = false;
  }
  // **O foco vai para a seção ABERTA** (2.0.7, revisão das capturas): o
  // `data-foco` da camada é MICROFONE E SOM, a primeira da lista, e quem
  // entrava por CONTA (ou clicava noutra seção antes de a lista de aparelhos
  // chegar) via o anel em MICROFONE E SOM com CONTA aberta. O anel em si é só
  // do teclado (`.server-secao:focus-visible`): aberta com o ponteiro, a
  // seção recebe o foco sem anel.
  const ativa = document.querySelector('.server-secao[aria-current="true"]');
  if (focavel(ativa)) {
    ativa.focus();
    anunciar($("tela-server").dataset.anuncio ?? "");
  } else {
    abrirTela("tela-server");
  }
}

/**
 * A tecla de colar, na forma desta plataforma — U18.
 *
 * A tabela dizia `CTRL+V` em toda máquina, e no Mac a tecla é Cmd: quem lê a
 * tabela e tenta Ctrl+V não cola nada, e conclui que a função não existe.
 *
 * Esta é a única linha da tabela que não nomeia uma tecla que um script nosso
 * escuta — quem a entrega é o sistema, já traduzida, pelo evento `paste` —, e é
 * justamente por isso que o texto tem de mudar por plataforma: nós não
 * escolhemos a combinação, então não podemos escrever uma só.
 *
 * `navigator.platform` está obsoleto e continua sendo o que a WebView responde;
 * `userAgentData.platform` é o caminho novo e não existe em toda WebView. Os
 * dois, nessa ordem, e o padrão é Ctrl — errar para o lado do que a maioria das
 * máquinas usa.
 */
function desenharTeclaDeColar() {
  const tecla = $("atalho-colar");
  if (!tecla) return;
  const plataforma = String(
    navigator.userAgentData?.platform ?? navigator.platform ?? "",
  ).toLowerCase();
  const ehMac = plataforma.includes("mac");
  const texto = ehMac ? "Cmd+V" : "Ctrl+V";
  if (tecla.textContent !== texto) tecla.textContent = texto;
}

desenharTeclaDeColar();

// A linha de contraste descreve a escolha do sistema, inclusive se ela
// mudar enquanto os ajustes estiverem abertos.
(function acompanharContraste() {
  const estado = document.querySelector("#painel-aparencia .aparencia-cartao:last-child .aparencia-estado");
  if (!estado || !window.matchMedia) return;
  const sistema = window.matchMedia("(prefers-contrast: more)");
  const desligado = estado.textContent;
  function atualizarEstado() {
    estado.textContent = sistema.matches ? "Ligado no sistema" : desligado;
    estado.parentElement.dataset.valendo = sistema.matches ? "sim" : "nao";
  }
  atualizarEstado();
  sistema.addEventListener?.("change", atualizarEstado);
})();

/**
 * O botão que leva à acessibilidade do sistema — U07.
 *
 * Ligado uma vez, e escondido onde não há destino único a abrir: no Linux cada
 * ambiente põe a acessibilidade num lugar, e um botão que às vezes não faz nada
 * é um botão que ensina a não confiar nos outros.
 */
invoke("ha_ajustes_de_acessibilidade")
  .then((tem) => {
    const botao = $("aparencia-ajustes");
    if (!botao) return;
    botao.hidden = !tem;
    if (!tem) return;
    botao.addEventListener("click", () => {
      // Sem `catch` que mostre erro: um botão de conveniência que não abriu não
      // é motivo para uma segunda mensagem em cima da primeira. Do lado do
      // Rust ele também é silencioso, e pelo mesmo motivo.
      invoke("abrir_ajustes_de_acessibilidade").catch((falha) => {
        console.warn("ajustes de acessibilidade:", falha);
      });
    });
  })
  .catch((falha) => console.warn("ajustes de acessibilidade:", falha));

/**
 * A faixa de contexto do cabeçalho: onde você está enquanto mexe aqui.
 *
 * # Por que ela existe
 *
 * A configuração passou a ocupar a área útil da janela (U29), e uma tela que
 * cobre tudo parece ter substituído a sessão. A pergunta que ela cria é
 * concreta — «minha voz continua indo?» —, e é ela que faz alguém fechar a
 * configuração antes de terminar o que veio fazer.
 *
 * O §«Formato recomendado» da auditoria pede exatamente isto: «Voz e conexão
 * continuam ativas; uma faixa compacta informa sala, microfone e como retornar
 * à conversa.»
 *
 * # De onde sai o que ela diz
 *
 * Do mesmo retrato que a sessão desenha, e não de um estado paralelo: dois
 * lugares contando a mesma coisa é onde um deles fica para trás. Fora de
 * sessão ela some — não há contexto nenhum para dizer, e uma frase vazia seria
 * ruído no cabeçalho.
 */
function desenharContextoDaSessao() {
  const faixa = $("server-contexto");
  if (!faixa) return;
  // `desenhado` mora em `tela-sessao.js` e é o último retrato colhido. Fora de
  // sessão ele é nulo, que é a resposta certa.
  const retrato = typeof desenhado === "object" ? desenhado : null;
  if (CASCA.modaisDoServidor && ($("tela-server").dataset.porta === "servidor" || telaDeOrigem !== "tela-sessao")) {
    const servidor = $("tela-server").dataset.porta === "servidor" ? retrato?.server ?? "" : "";
    porOTexto(faixa, servidor);
    porOEscondido(faixa, !servidor);
    return;
  }
  if (!retrato) {
    faixa.hidden = true;
    faixa.textContent = "";
    return;
  }
  const sala = retrato.voice_rooms?.find((c) => c.occupied_by_us);
  // **A mesma distinção da linha do operador.** O reteste de `c4fe3ea`: aqui
  // ainda dizia «microfone aberto» com o modo em TECLA, porque esta linha só
  // olhava `muted`. São três coisas — o aparelho, como ele abre, e se está
  // indo ao ar —, e «aberto» sem ressalva só é verdade no terceiro modo.
  //
  // **E a tecla pelo nome.** «abre na tecla» dizia que há uma e não qual, e a
  // tecla de falar se troca logo ao lado, em ATALHOS. `teclaDeFalar` é a que o
  // `keydown` compara (`tela-sessao.js`).
  //
  // Ler a mesma variável não basta para concordar: esta faixa não é redesenhada
  // a cada quadro da sessão, como a do operador. Ela fica certa porque
  // `atualizarServer` a redesenha ao abrir e a cada 500 ms, e é o único que a
  // desenha. Escrita só ao abrir, ela dizia ESPAÇO ao lado do botão que já dizia
  // F, e o modo de antes depois de uma troca de modo (revisões do lote J).
  //
  // A frase passa pela casca (`CASCA.fraseDoModo`, em `base.js`): o desktop a diz
  // como está aqui, e o celular, que não tem tecla, diz o botão que se segura.
  const comoAbre = CASCA.fraseDoModo(retrato.voice_mode, {
    PushToTalk: `microfone abre enquanto segura ${nomeDaTecla(teclaDeFalar)}`,
    VoiceActivated: "microfone abre por voz",
    Open: "microfone aberto",
  }[retrato.voice_mode] ?? "microfone aberto");
  const partes = [
    sala ? naSala(sala.name) : "Fora das salas",
    retrato.muted ? "microfone mudo" : comoAbre,

  ];
  faixa.textContent = partes.join(" · ");
  faixa.hidden = false;
}

/**
 * «Na sala X», sem a palavra duas vezes (2.0.7, revisão das capturas): a sala
 * que já se chama «Sala principal» ou «SALA 1» dizia «Na sala Sala
 * principal». Quando o nome começa pela palavra, ele vai sozinho.
 */
function naSala(nome) {
  return /^sala(\s|$)/i.test(String(nome).trim()) ? `Na ${nome}` : `Na sala ${nome}`;
}

/** Fecha e devolve para a tela que a abriu. */
function fecharServer() {
  aoSairDosMods(fecharServerMesmo);
}

function aoSairDosMods(sair) {
  // **Sair com rascunho por salvar perde a decisão sem dizer.**
  //
  // O painel de MODs passou a ter estado pendente: os interruptores mexem
  // numa seleção, e o servidor só muda no SALVAR. Fechar a tela joga essa
  // seleção fora, e fazer isso calado é o modo de falhar que este repositório
  // mais conhece — «o produto sabe e não conta».
  //
  // Pergunta e volta, em vez de salvar por conta própria: aplicar o conjunto
  // derruba todo mundo que está dentro, e isso não é coisa que se faça porque
  // alguém clicou em VOLTAR.
  if (typeof haRascunhoPorSalvar === "function" && haRascunhoPorSalvar()) {
    abrirConfirmacao(
      "Sair sem salvar?",
      "Você mudou os mods deste servidor e ainda não salvou.\n" +
        "Se sair agora, as mudanças se perdem e o servidor continua com a " +
        "lista anterior.",
      "Sair sem salvar",
      () => {
        descartarORascunho();
        sair();
      },
    );
    return;
  }
  sair();
}

/** O fechamento propriamente dito, depois de a pergunta acima ter passado. */
function fecharServerMesmo() {
  aberturaDosAjustes += 1;
  if (typeof CASCA === "object") CASCA.modaisDoServidor?.ajustes?.sair();
  guardarFoco("tela-server");
  // **O teste de microfone morre com a tela.** Um microfone aberto por uma tela
  // que ninguém está olhando é um microfone esquecido — a mesma regra do
  // push-to-talk que perde o foco.
  pararOTesteDeMicrofone().catch((falha) => console.warn("teste de microfone:", falha));
  $("tela-server").hidden = true;
  const volta = telaDeOrigem ?? "tela-boot";
  telaDeOrigem = null;
  // A mesma porta, dos dois lados: quem entrou pela engrenagem da sessão sai
  // nela, e quem entrou pelo TERMINAL SERVER da entrada sai nele.
  voltarParaTela(volta);
  // Só quando se volta para a sessão: `desenharMensagens` sai cedo enquanto a
  // lista está sem layout, e redesenhar aqui é o outro lado desse acordo. Vindo
  // da tela de entrada não há sessão nenhuma a redesenhar.
  if (volta === "tela-sessao") {
    atualizar().catch((falha) => console.warn("voltar do Terminal server:", falha));
  }
}

/**
 * Some sem devolver ninguém.
 *
 * Para quem já está trocando de tela por cima: a sessão pode acabar enquanto
 * esta tela está aberta — um operador derruba, o enlace descarrega —, e
 * `mostrarFim` escolhe a tela seguinte por conta própria. Fechar de volta para a
 * origem ali reabriria a sessão que acabou de terminar; não fechar deixaria duas
 * telas empilhadas, porque toda `.tela` tem a altura da janela.
 */
function abandonarServer() {
  aberturaDosAjustes += 1;
  if (typeof CASCA === "object") CASCA.modaisDoServidor?.ajustes?.sair();
  // A tela some sem fechar por `fecharServerMesmo` (a queda, `mostrarFim`): o teste do microfone morre com ela, e só ele.
  pararOTesteDeMicrofone().catch((falha) => console.warn("teste de microfone:", falha));
  $("tela-server").hidden = true;
  telaDeOrigem = null;
}

/**
 * Puxa o snapshot para o medidor, para quem está capturando, para os modos do
 * microfone e para o apelido.
 *
 * Sem sessão isto falha, e falhar é o estado normal desta tela quando aberta da
 * entrada — não é aviso de nada.
 */
async function atualizarServer() {
  // **A faixa de contexto, por aqui e só por aqui.** Ela era escrita ao abrir a
  // tela e mais nunca: trocada a tecla de falar ou o modo do microfone com a
  // configuração aberta, ela continuava dizendo o de antes (revisões do lote J).
  // Daqui ela anda junto com o resto desta tela, a cada 500 ms.
  //
  // **Antes do primeiro `await`**, e é isso que a deixa certa no primeiro
  // quadro: ela lê o quadro da sessão e a tecla, e não o retrato que esta
  // função vai buscar, então não tem por que esperar a ponte. Escrita depois
  // dela, a configuração aparecia com a faixa da abertura anterior até a
  // resposta chegar (rodada 3 do lote J).
  desenharContextoDaSessao();
  let snapshot = null;
  try {
    snapshot = await invoke("snapshot");
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("snapshot:", falha);
  }
  // O modo em disco só é perguntado quando não há sessão para responder — com
  // ela, o `snapshot` já diz o que o microfone está fazendo, e uma volta de IPC
  // a cada meio segundo por um valor que não seria usado é volta desperdiçada.
  let gravado = null;
  if (!snapshot) {
    try {
      gravado = await invoke("modo_de_voz_escolhido");
    } catch (falha) {
      console.warn("modo_de_voz_escolhido:", falha);
    }
  }

  const temSessao = Boolean(snapshot) && telaDeOrigem === "tela-sessao";
  if ($("secao-mods")) {
    $("secao-mods").hidden = !temSessao;
    $("server-grupo-mods").hidden = !temSessao;
    document.querySelector('[aria-labelledby="server-grupo-mods"]').hidden = !temSessao;
    if (!temSessao && !$("painel-mods").hidden) abrirSecao("secao-audio");
  }

  desenharNivel(snapshot);
  marcarLinhas(snapshot);
  desenharModos(snapshot, gravado);
  await atualizarTeclaGlobal();
  await atualizarNotificacoesDoSistema();
  desenharIdentidade(snapshot);
  desenharServidor(snapshot);
  await desenharEstadoDoServidor();
  const grupoServidor = document.querySelector('[aria-labelledby="server-grupo-servidor"]');
  const deServidor = $("tela-server").dataset.porta === "servidor";
  const temDestino = (!CASCA.modaisDoServidor || deServidor)
    && Array.from(grupoServidor?.children ?? []).some(item => !item.hidden);
  if (grupoServidor) grupoServidor.hidden = !temDestino;
  $("server-grupo-servidor").hidden = !temDestino;
  await sincronizarIcone(snapshot);
}

// ------------------------------------------------------------- o servidor
//
// A única seção desta tela que não é desta máquina: o nome e a imagem do
// servidor, para quem tem permissão de mudá-los.
//
// ---- o que esta metade decide, e o que ela não decide ----
//
// Ela não decide **nada** sobre quem pode. `may_customise_server` chega pronto
// no snapshot, resolvido pelo PERMISSIONS a partir das permissões desta conexão, e
// esconder a seção não impede ninguém de nada: um pedido sem a permissão é
// recusado no servidor e volta como aviso. Isto é não oferecer o que não ia
// funcionar — a mesma decisão que a coluna de canais toma com os formulários de
// criar.
//
// Ela também não decide o que é uma imagem aceitável. Os dois números que a
// frase escreve vêm do Rust, e quem recusa uma imagem é o protocolo, com o
// número dele dentro do erro.

/**
 * O teto e o lado que o servidor aceita, como o Rust os conta.
 *
 * Buscados uma vez e guardados: são constantes de protocolo, e não mudam
 * enquanto este binário for este binário. `null` enquanto a resposta não
 * chegou — e nesse intervalo a frase fica vazia em vez de trazer números
 * inventados.
 */
let regrasDoIcone = null;

/**
 * A imagem que está desenhada, e a revisão que a produziu.
 *
 * `revisao` é o `icon_revision` do snapshot, e é o acordo inteiro: os bytes não
 * viajam no snapshot — ele atravessa a ponte em JSON duas vezes por segundo —,
 * então o que se compara é um número, e só quando ele anda é que
 * `icone_do_server` é chamado. `null` quer dizer «não há sessão que eu tenha
 * desenhado», e não «revisão zero»: um servidor novo começa a contar do zero de
 * novo, e sem essa distinção a imagem do servidor anterior ficaria no
 * cabeçalho do seguinte.
 */
const iconeDesenhado = { revisao: null, uri: null };
const iconesDasSessoes = new Map();
let pedidoDoIcone = 0;

function chaveDoIcone(carimbo = vistaDaJanela) {
  return `${carimbo?.sessao ?? "legado"}:${carimbo?.geracao ?? 0}`;
}

function iconeDaSessao(carimbo) {
  return iconesDasSessoes.get(chaveDoIcone(carimbo))?.uri ?? null;
}


/** Pinta a prévia e a trilha a partir dos bytes já lidos, sem novo IPC. */
function pintarIcone() {
  const uri = iconeDesenhado.uri;
  {
    const alvo = $("server-icone-previa");
    if (uri) alvo.src = uri;
    else alvo.removeAttribute("src");
    alvo.hidden = !uri;
  }
  // O dizer só existe na tela de configuração: no cabeçalho, a ausência de
  // imagem é o cabeçalho de sempre, e não uma lacuna a explicar.
  $("server-icone-vazio").hidden = Boolean(uri);
  desenharSessoes();
}

/** Esquece a imagem desenhada. Toda sessão nova começa por aqui. */
function esquecerIcone() {
  pedidoDoIcone += 1;
  iconesDasSessoes.delete(chaveDoIcone());
  if (iconeDesenhado.revisao === null && iconeDesenhado.uri === null) return;
  iconeDesenhado.revisao = null;
  iconeDesenhado.uri = null;
  pintarIcone();
}

/**
 * Busca os bytes **só** quando a revisão andou.
 *
 * É o precedente de `messages_revision`, e o custo que ele evita é concreto:
 * são até oito mil bytes atravessando a ponte em JSON, e um redesenho os
 * puxaria duas vezes por segundo para uma imagem que muda quando alguém aperta
 * um botão.
 */
async function sincronizarIcone(snapshot) {
  if (!snapshot) {
    esquecerIcone();
    return;
  }
  const chave = chaveDoIcone();
  const anterior = iconesDasSessoes.get(chave);
  if (anterior && anterior.revisao === snapshot.icon_revision) {
    const mudou = iconeDesenhado.uri !== anterior.uri;
    iconeDesenhado.revisao = anterior.revisao;
    iconeDesenhado.uri = anterior.uri;
    if (mudou) pintarIcone();
    return;
  }
  const pedido = ++pedidoDoIcone;
  const epoca = epocaDaVista;
  // Marcar a revisão antes da espera evita baixar de novo no próximo quadro.
  const leitura = { revisao: snapshot.icon_revision, uri: anterior?.uri ?? null };
  iconesDasSessoes.set(chave, leitura);
  iconeDesenhado.revisao = leitura.revisao;
  iconeDesenhado.uri = leitura.uri;
  try {
    const bytes = await invoke("icone_do_server");
    if (pedido !== pedidoDoIcone || epoca !== epocaDaVista || chave !== chaveDoIcone()) {
      if (iconesDasSessoes.get(chave) === leitura) iconesDasSessoes.delete(chave);
      return;
    }
    leitura.uri = bytes ? uriDeIcone(bytes) : null;
    iconeDesenhado.uri = leitura.uri;
  } catch (falha) {
    if (iconesDasSessoes.get(chave) === leitura) iconesDasSessoes.delete(chave);
    if (pedido !== pedidoDoIcone || epoca !== epocaDaVista || chave !== chaveDoIcone()) return;
    if (falha !== "NotConnected" && !falha?.ForaDaVista) console.warn("icone_do_server:", falha);
    iconeDesenhado.revisao = null;
    iconeDesenhado.uri = null;
  }
  pintarIcone();
}

/**
 * Puxa um snapshot só para a imagem, fora do laço desta tela.
 *
 * Chamado pelo `ServerChanged` e por mais nada. Uma volta de IPC por troca de
 * nome ou de imagem é barata; o que seria caro — e o que o `icon_revision`
 * existe para evitar — é buscar os **bytes**, e isso continua acontecendo só
 * quando o número anda.
 */
async function seguirOServidor() {
  const epoca = epocaDaVista;
  const chave = chaveDoIcone();
  let snapshot = null;
  try {
    snapshot = await invoke("snapshot");
  } catch (falha) {
    if (falha !== "NotConnected" && !falha?.ForaDaVista) console.warn("snapshot:", falha);
  }
  // O invoke descarta respostas antigas; o catch também não pode limpar B.
  if (epoca !== epocaDaVista || chave !== chaveDoIcone()) return;
  await sincronizarIcone(snapshot);
}

/**
 * Quem pode ver a seção, e o que ela mostra.
 *
 * O campo do nome traz o nome que **está valendo**, e não o que foi digitado —
 * é a mesma regra que faz a lista de microfones dizer qual abriu. Ele só não é
 * reescrito enquanto está sob o cursor: uma tela que sobrescreve o que alguém
 * está digitando, duas vezes por segundo, é uma tela em que ninguém consegue
 * escrever nada.
 */
function desenharServidor(snapshot) {
  const pode = snapshot?.may_customise_server === true;
  $("secao-servidor-item").hidden = !pode;
  // Os cargos são de um servidor: só com uma sessão desenhada.
  $("secao-cargos-item").hidden = !snapshot || typeof abrirCargos !== "function";
  // CONEXÃO: o diagnóstico da entrada desta janela, em toda sessão (a tela
  // «Entrar no servidor», que o mostrava, saiu). Aberta, acompanha o retrato.
  $("secao-conexao-item").hidden = !snapshot || typeof desenharDetalhesDaConexao !== "function";
  if (snapshot && !$("painel-conexao").hidden) desenharDetalhesDaConexao(snapshot);

  // Quando uma permissão cai, não passe de administração para preferências.
  if (CASCA.modaisDoServidor && $("tela-server").dataset.porta === "servidor") {
    const ativa = document.querySelector('.server-secao[aria-current="true"]');
    if (ativa?.closest("li")?.hidden) {
      const outra = primeiraSecaoDaPorta("servidor");
      if (outra) abrirSecao(outra.id);
      else if (!$("tela-server").hidden) fecharServer();
    }
  } else if ((!pode && $("secao-servidor").getAttribute("aria-current") === "true")
      || (!snapshot && $("secao-conexao").getAttribute("aria-current") === "true")) {
    abrirSecao("secao-audio");
  }
  // O bloco «Banner» (protocolo 18), em `banner-do-servidor.js`: ele mesmo se
  // esconde sem a permissão ou num servidor 17.
  if (typeof desenharBannerNasConfiguracoes === "function") {
    desenharBannerNasConfiguracoes(snapshot).catch((falha) => console.warn("banner do servidor:", falha));
  }
  if (!pode) return;

  const campo = $("server-nome-valor");
  if (document.activeElement !== campo) campo.value = snapshot.server ?? "";
}

/** O bloco da linha, criado na primeira volta e guardado aqui, sem id. */
const appsMaisNovos = { bloco: null, corpo: null, texto: null };

/**
 * As mensagens de apps mais novos que o servidor desta janela pulou (a P12).
 *
 * **Só na janela que hospeda**: `estado_do_servidor` responde
 * `hospedando: false` em qualquer outra, e aí a linha some, porque não há
 * servidor de que falar. Na que hospeda ela fica **sempre à vista**, com o
 * zero dito — nunca escondida por o número ser zero.
 *
 * A linha nasce aqui, dentro do `#painel-servidor`, e não no `index.html`:
 * é um bloco só, e o resto do painel continua sendo do HTML.
 */
async function desenharEstadoDoServidor() {
  let estado = null;
  try {
    estado = await invoke("estado_do_servidor");
  } catch (falha) {
    console.warn("estado_do_servidor:", falha);
  }
  if (!appsMaisNovos.bloco) {
    const bloco = document.createElement("div");
    bloco.className = "server-bloco";
    const topo = document.createElement("div");
    topo.className = "server-bloco-topo";
    const nome = document.createElement("h3");
    nome.className = "server-bloco-nome";
    nome.textContent = "Versões de quem entra";
    topo.append(nome);
    // No corpo, como os outros blocos do painel: direto no bloco, a frase
    // encostava na borda (1 px, medido no roteiro `apps-mais-novos.js`).
    const corpo = document.createElement("div");
    corpo.className = "server-bloco-corpo";
    bloco.append(topo, corpo);
    $("painel-servidor").append(bloco);
    appsMaisNovos.bloco = bloco;
    appsMaisNovos.corpo = corpo;
  }
  appsMaisNovos.bloco.hidden = estado?.hospedando !== true;
  if (appsMaisNovos.bloco.hidden) return;
  const texto = fraseDasMensagensDeAppsMaisNovos(
    estado.mensagens_desconhecidas,
    estado.sessoes_com_desconhecidas,
  );
  // A cada meio segundo chega a mesma frase; reescrever o corpo sem mudança
  // desfaria uma seleção de texto no meio.
  if (texto === appsMaisNovos.texto) return;
  appsMaisNovos.texto = texto;
  // **Um parágrafo por linha da frase.** O número numa, o que fazer na outra:
  // `.nota` reflui a quebra num espaço, e as duas partes saíam coladas.
  appsMaisNovos.corpo.replaceChildren(...texto.split("\n").map((parte) => {
    const paragrafo = document.createElement("p");
    paragrafo.className = "nota";
    paragrafo.textContent = parte;
    return paragrafo;
  }));
}

/**
 * A frase da regra.
 *
 * **Sem os dois números**, agora que o app encolhe a imagem antes de enviá-la.
 * Eles continuam sendo a regra do protocolo e continuam vindo do Rust — o que
 * mudou é que deixaram de ser uma tarefa de quem escolhe. Dizer «no máximo
 * 8 KiB» a quem tem uma foto de 3 MB é enunciar um requisito sem dizer como
 * cumpri-lo, e a resposta honesta era «não sei, use outro programa».
 */
function desenharRegraDoIcone() {
  if (!regrasDoIcone) return;
  $("server-icone-regra").textContent =
    "Qualquer imagem. Ela é reduzida a um ícone de até " +
    `${regrasDoIcone.lado} pixels e ${emKibibytes(regrasDoIcone.limite_bytes)} ` +
    "antes de ser enviada aos outros.";
}

/** `8 KiB` — o teto como uma pessoa o lê. */
function emKibibytes(bytes) {
  return `${Math.round(bytes / 1024)} KB`;
}

/**
 * A frase de uma imagem recusada.
 *
 * As duas recusas são separadas porque o passo seguinte é outro: uma fotografia
 * dá para encolher, e um PDF não vira imagem por mais que se insista. E o
 * número sai do próprio erro, e não da cópia que o Rust guarda para escrever a
 * frase de cima: quem manda é o protocolo, e é o número dele que a pessoa tem
 * de acreditar.
 */
function fraseDeIcone(falha) {
  if (falha === "IconNotAPicture") {
    return (
      "Este arquivo não pode ser usado como imagem do servidor.\n" +
      "Use PNG, JPEG, WebP ou GIF que o app consiga abrir."
    );
  }
  if (falha && typeof falha === "object" && falha.IconTooBig) {
    const teto = emKibibytes(falha.IconTooBig.limit_bytes);
    return `Imagem grande demais.\nO máximo é ${teto}.`;
  }
  // As recusas do passo de recorte (2.0.2) são as da foto do perfil: o HEIC
  // pelo nome, o arquivo grande demais, a imagem que mudou no meio.
  // Só essas: as outras (a conexão, a permissão) seguem com a frase de sempre.
  const doRecorte = FRASES_DOS_PERFIS.imagem;
  const recusasDoRecorte = ["Heic", "TipoRecusado", "ImagemVazia", "ImagemGrandeDemais", "ArquivoIlegivel", "Mudou"];
  if (typeof falha === "string" && recusasDoRecorte.includes(falha)) return doRecorte[falha];
  if (falha && typeof falha === "object" && falha.ImagemGrandeDemais) return doRecorte.ImagemGrandeDemais;
  return fraseDeErro(falha);
}

/** Mostra o que deu errado, revelando antes de escrever. */
function erroDoServidor(falha) {
  const onde = $("server-servidor-erro");
  onde.hidden = false;
  onde.textContent = fraseDeIcone(falha);
}

/** Manda o nome que está na caixa. Sai do campo, vale. */
async function renomearServidor() {
  const campo = $("server-nome-valor");
  const nome = campo.value.trim();
  $("server-servidor-erro").hidden = true;
  // Vazio é desistir da edição, e não pedir um servidor sem nome: a FFI engole
  // o nome em branco antes de mandá-lo, e a tela devolve o que está valendo
  // para que a caixa não fique mentindo.
  if (nome === "") {
    await atualizarServer();
    return;
  }
  // **O teto do fio, em bytes, antes de mandar** (pendência 58, item 55; lote
  // C55 da F5). Era um `maxlength="64"` no campo, que contava caracteres: um
  // nome acentuado cabia nele e não no quadro, e o núcleo o recusava sem a
  // janela saber. Sem o `atualizarServer` de baixo, e com o foco de volta: o
  // redesenho põe o nome de agora no campo que não tem foco, e a pessoa
  // perderia o que escreveu justo quando a frase manda encurtá-lo.
  const grandeDemais = await passaDoTeto("nome_do_servidor", nome);
  if (grandeDemais) {
    const onde = $("server-servidor-erro");
    onde.hidden = false;
    onde.textContent = grandeDemais;
    campo.focus();
    return;
  }
  try {
    await invoke("renomear_server", { name: nome });
  } catch (falha) {
    erroDoServidor(falha);
  }
  await atualizarServer();
}

/**
 * **Abre o seletor, depois o recorte, e põe o pedaço escolhido** (2.0.2, pedido
 * do dono: «o recorte da imagem do servidor»). O mesmo passo da foto do perfil
 * (`camada-recorte.js`), com a moldura quadrada: arrastar e aproximar, e
 * Confirmar direto pega o centro. Quem corta é o Rust, sobre os bytes de
 * origem (`recorte::icone_do_servidor`, ou o `.wasm` no navegador), e depois
 * a escada do ícone até 256 px e 8 KiB.
 */
async function escolherIcone() {
  const botao = $("server-icone-escolher");
  $("server-servidor-erro").hidden = true;
  botao.disabled = true;
  try {
    // `escolheu: false` é ter fechado o seletor sem escolher, que é o desfecho
    // mais comum de todos e não é falha nenhuma.
    const escolhida = await invoke("escolher_imagem_do_server_para_recortar");
    if (escolhida?.escolheu) {
      // Num servidor 18 o GIF sobe também animado, ao lado do PNG
      // (`aplicar_imagem_recortada_do_server`), e o recorte não diz mais que
      // ele fica parado.
      const animaNoServidor = await invoke("fala_o_banner").then((fala) => fala === true, () => false);
      const recorte = await recortarAImagem({ lado: "Servidor", ...escolhida, animaNoServidor });
      if (!recorte) {
        // Cancelou o recorte: nada muda, e os bytes que esperavam são soltos.
        invoke("esquecer_imagem_a_recortar", { alca: escolhida.alca })
          .catch((falha) => console.warn("esquecer_imagem_a_recortar:", falha));
      } else {
        await invoke("aplicar_imagem_recortada_do_server", { alca: escolhida.alca, recorte });
        anunciar("Imagem do servidor trocada.");
      }
    }
  } catch (falha) {
    erroDoServidor(falha);
  } finally {
    botao.disabled = false;
  }
  await atualizarServer();
}

/** Tira a imagem, deixando o servidor sem nenhuma. */
async function tirarIcone() {
  $("server-servidor-erro").hidden = true;
  try {
    await invoke("tirar_icone_do_server");
    anunciar("Este servidor ficou sem imagem.");
  } catch (falha) {
    erroDoServidor(falha);
  }
  await atualizarServer();
}

// --------------------------------------------------------------- atualizar
//
// ADR 0026, e o desenho é a decisão daquele ADR: **quem decide é a pessoa**.
// Duas metades — procurar só olha, instalar só instala o que já foi olhado — e
// nenhuma das duas roda sozinha. Não há consulta ao abrir a janela, não há
// consulta no laço de meio segundo desta tela, e não há instalação silenciosa.
// Num produto cujo argumento é que o servidor é seu, um app que fala com o
// github.com a cada arranque contradiz o argumento.
//
// O que este arquivo **não** decide: se há versão nova, se o pacote é
// legítimo, e o que fazer quando não é. Tudo isso é do Rust, e chega aqui como
// `Option<VersaoNova>` ou como uma das seis variantes de `FalhaAoAtualizar`,
// que viram frase em `frases.js` como todo o resto.


/** Quantos bytes tem um megabyte, para a contagem ao lado da barra. */
const BYTES_POR_MEGA = 1024 * 1024;

/** `4,2 MB` — o tamanho como uma pessoa o lê, no idioma da máquina. */
function emMegabytes(bytes) {
  const mega = bytes / BYTES_POR_MEGA;
  return `${mega.toLocaleString(undefined, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  })} MB`;
}

/**
 * O andamento do download, do canal `seele://atualizacao`.
 *
 * `total` é opcional porque o servidor pode não mandar o tamanho, e é aí que
 * está a única decisão desta função: **sem total não há barra**. Uma barra
 * desenhada sobre um denominador inventado trava em algum lugar e mente sobre
 * quanto falta; o travessão e a contagem ao lado dizem a verdade inteira — já
 * vieram tantos megabytes, e ninguém disse de quantos.
 *
 * É a mesma resposta que a barra da bateria interna dá para a mesma falta, e
 * ela usa o mesmo `naoMedido` de `tela-sessao.js` para dizê-lo.
 */
function desenharAndamentoDoDownload(andamento) {
  $("atualizacao-andamento").hidden = false;
  const barra = $("atualizacao-barra");
  const contagem = $("atualizacao-baixados");

  if (!andamento.total) {
    naoMedido(
      barra,
      "Baixando…",
    );
    contagem.textContent = `Baixando… (${emMegabytes(andamento.baixados)} até agora)`;
    return;
  }

  const parte = Math.max(0, Math.min(100, Math.round((andamento.baixados / andamento.total) * 100)));
  // A porcentagem ao lado dos blocos, sempre: `specs/06-clientes-gui.md` proíbe
  // informação que só a forma carregue, e uma parede de blocos é forma.
  barra.style.setProperty("--parte", `${parte}%`);
  medido(barra, `${parte}%`);
  contagem.textContent = `${emMegabytes(andamento.baixados)} de ${emMegabytes(andamento.total)}`;
}

/**
 * Escreve o que a consulta achou — ou que não achou nada.
 *
 * Não achar nada é a resposta boa e comum, e ela tem frase própria: «você está
 * na última versão» é uma coisa diferente de «não consegui perguntar», e as
 * duas caindo no mesmo lugar da tela seriam a mesma tela para um sucesso e uma
 * falha.
 */
function desenharAchado(nova) {
  const achado = $("atualizacao-achado");
  atualizacaoAchada = nova ?? null;
  // Um botão principal por vez: com a versão achada, é o de instalar.
  $("atualizacao-procurar").className = nova ? "botao-secundario" : "botao";
  if (!nova) {
    achado.hidden = true;
    $("atualizacao-estado").textContent = "Você está na versão mais recente.";
    return;
  }

  // «da X para a Y», e não uma seta: a face de dados embarcada não tem seta, e
  // as duas versões escritas por extenso são o que uma pessoa compara.
  $("atualizacao-estado").textContent =
    `Nova versão disponível: ${nova.versao} (você tem a ${nova.instalada}).`;

  // **A que muda a versão do servidor é dita aqui também** (E4 da 0.17), e não
  // só no aviso: quem lê as notas antes de apertar já sabe o que o aviso vai
  // perguntar. Na mesma versão do servidor, nada a mais.
  const muda = $("atualizacao-travessia");
  const fronteira = nova.fronteira;
  if (nova.pede_aviso && fronteira?.tipo === "cruza") {
    muda.textContent =
      `Esta atualização muda a versão do servidor. Quem continuar na ${nova.instalada} não vai conseguir conversar com quem estiver na ${nova.versao}.` + (nova.adiada ? ` ${FRASES_DA_TRAVESSIA.adiadaAntes}` : "");
    muda.hidden = false;
  } else if (nova.pede_aviso) {
    muda.textContent = FRASES_DA_TRAVESSIA.naoSabe;
    muda.hidden = false;
  } else {
    muda.hidden = true;
  }

  // As notas são opcionais — o manifesto pode não trazer nenhuma. O bloco some
  // inteiro nesse caso, porque um cabeçalho «O QUE MUDA» sobre o vazio é pior
  // que nenhum cabeçalho.
  const notas = (nova.notas ?? "").trim();
  $("atualizacao-notas-bloco").hidden = notas === "";
  $("atualizacao-notas").textContent = notas;

  achado.hidden = false;
}

/**
 * A atualização anterior que não pegou, dita uma vez.
 *
 * # Por que o app precisa dizer isto
 *
 * No Windows o atualizador do Tauri entrega o instalador ao shell e sai com
 * `exit(0)` **sem olhar** se o shell conseguiu abri-lo — o retorno do
 * `ShellExecuteW` é descartado no código dele. UAC negado, elevação que falha,
 * instalador que aborta: o app fecha do mesmo jeito, e quem reabre está na
 * versão de antes sem uma palavra sobre por quê.
 *
 * Foi relatado exatamente assim: «depois da versão 10.1-1 toda vez que atualizo
 * e fecho o app, ao abrir de novo volta pra essa versão. Por que não está
 * persistindo?». A pergunta é a prova de que faltava a frase — a pessoa teve de
 * descobrir sozinha, comparando números.
 *
 * Uma vez e não a cada abertura: o Rust apaga o bilhete ao lê-lo. Uma queixa que
 * se repete é uma queixa que se aprende a ignorar, e a próxima tentativa escreve
 * o bilhete de novo se falhar de novo.
 */
async function contarAAtualizacaoQueNaoPegou() {
  let alvo = null;
  try {
    alvo = await invoke("atualizacao_que_nao_pegou");
  } catch (falha) {
    console.warn("atualizacao_que_nao_pegou:", falha);
    return;
  }
  if (!alvo) return;

  const frase =
    `A atualização para a ${alvo} não foi concluída. ` +
    "Abra a configuração e tente de novo, respondendo Sim quando o Windows pedir permissão.";

  // **Na entrada, e não escondida na configuração.**
  //
  // A abertura é o momento em que a pessoa descobre o problema — foi
  // comparando o número da versão que ela o descobriu da primeira vez. Uma
  // frase guardada atrás de uma engrenagem chegaria depois da pergunta.
  const naEntrada = $("boot-erro");
  if (naEntrada) {
    naEntrada.hidden = false;
    naEntrada.textContent = frase;
  }

  // E também ao lado do botão que tenta de novo, que é onde ela vira ação.
  const erro = $("atualizacao-erro");
  if (erro) {
    erro.hidden = false;
    erro.textContent = frase;
  }
}

// Uma vez, ao subir. O bilhete é apagado na leitura, do lado do Rust.
contarAAtualizacaoQueNaoPegou().catch((falha) =>
  console.warn("a atualização anterior:", falha),
);

// **Aberta pelo launcher de outra linha, esta janela não se atualiza** (spec
// 0.16, D-linha-1). O atualizador trocaria o app guardado no depósito do
// launcher por outra linha. O comando recusa de qualquer jeito; a seção some
// para não oferecer um botão que só sabe recusar.
invoke("abertura")
  .then((aberta) => {
    if (!aberta?.pelo_lancador) return;
    const secao = $("secao-atualizacao");
    const item = secao?.closest("li");
    if (item) item.hidden = true;
  })
  .catch((falha) => console.warn("abertura:", falha));

/** A versão nova que a última procura achou, ou `null`. */
let atualizacaoAchada = null;

/** Quem tinha o foco antes do aviso, para devolvê-lo ao fechar. */
let focoAntesDaTravessia = null;

/**
 * **O aviso antes de atualizar para além da quebra** (E4 da 0.17).
 *
 * Diz o que muda (a versão do servidor, quem deixa de conversar com quem, que
 * a versão de agora continua guardada) e quantas conversas caem, quando o
 * Rust diz (`conversas_abertas`). O foco nasce no CANCELAR.
 */
function abrirTravessia(nova) {
  const fronteira = nova.fronteira ?? { tipo: "nao_sabe" };
  const cruza = fronteira.tipo === "cruza";
  const de = cruza ? FRASES_DA_TRAVESSIA.servidor(fronteira.de) : null;
  const para = cruza ? FRASES_DA_TRAVESSIA.servidor(fronteira.para) : null;
  $("travessia-de-para").textContent = `${nova.instalada} → ${nova.versao}`;
  $("travessia-titulo").textContent = cruza ? FRASES_DA_TRAVESSIA.titulo : FRASES_DA_TRAVESSIA.tituloNaoSabe;
  $("travessia-resumo").textContent = FRASES_DA_TRAVESSIA.resumo(nova.instalada, nova.versao);
  const itens = cruza
    ? FRASES_DA_TRAVESSIA.itens(nova.instalada, nova.versao, de, para)
    : [FRASES_DA_TRAVESSIA.naoSabe];
  itens.push(FRASES_DA_TRAVESSIA.conversas(Number(nova.conversas_abertas) || 0));
  itens.push(FRASES_DA_TRAVESSIA.hospedando);
  repovoar($("travessia-itens"), itens.map((texto) => elemento("li", null, texto)));
  const adiada = $("travessia-adiada");
  adiada.hidden = !nova.adiada;
  adiada.textContent = nova.adiada ? FRASES_DA_TRAVESSIA.adiadaAntes : "";
  $("travessia-cancelar").textContent = FRASES_DA_TRAVESSIA.cancelar;
  $("travessia-adiar").textContent = FRASES_DA_TRAVESSIA.adiar;
  $("travessia-prosseguir").textContent = FRASES_DA_TRAVESSIA.prosseguir(nova.versao);
  for (const id of ["travessia-cancelar", "travessia-adiar", "travessia-prosseguir"]) $(id).disabled = false;
  $("travessia-erro").hidden = true;
  focoAntesDaTravessia = document.activeElement;
  $("travessia").hidden = false;
  $("travessia-cancelar").focus();
}

/** Fecha o aviso e devolve o foco a quem o abriu. */
function fecharTravessia() {
  $("travessia").hidden = true;
  const volta = focoAntesDaTravessia;
  focoAntesDaTravessia = null;
  if (volta && document.contains(volta) && !volta.disabled) volta.focus();
  else $("atualizacao-procurar")?.focus();
}

/**
 * Uma das três respostas. CANCELAR e ADIAR dizem ao Rust a escolha
 * (`escolher_atualizacao`) e nada é baixado; PROSSEGUIR instala com a versão
 * confirmada.
 */
async function responderTravessia(resposta) {
  if ($("travessia").hidden) return;
  const nova = atualizacaoAchada;
  if (resposta === "prosseguir" && nova) {
    fecharTravessia();
    await instalarAtualizacao(nova.versao);
    return;
  }
  for (const id of ["travessia-cancelar", "travessia-adiar", "travessia-prosseguir"]) $(id).disabled = true;
  try {
    await invoke("escolher_atualizacao", { escolha: resposta === "adiar" ? "adiar" : "cancelar" });
  } catch (falha) {
    // A escolha não gravou: o aviso fica aberto e diz por quê, em vez de
    // fechar como se tivesse dado certo.
    for (const id of ["travessia-cancelar", "travessia-adiar", "travessia-prosseguir"]) $(id).disabled = false;
    $("travessia-erro").hidden = false;
    $("travessia-erro").textContent = fraseDeErro(falha);
    return;
  }
  fecharTravessia();
  $("atualizacao-achado").hidden = true;
  atualizacaoAchada = null;
  $("atualizacao-estado").textContent = resposta === "adiar"
    ? FRASES_DA_TRAVESSIA.adiada(nova?.versao ?? "")
    : FRASES_DA_TRAVESSIA.cancelada;
}

/** Pergunta se há versão nova. Não baixa nada. */
async function procurarAtualizacao() {
  const botao = $("atualizacao-procurar");
  const erro = $("atualizacao-erro");
  botao.disabled = true;
  erro.hidden = true;
  $("atualizacao-estado").textContent = "Procurando…";
  try {
    desenharAchado(await invoke("procurar_atualizacao"));
  } catch (falha) {
    $("atualizacao-estado").textContent = "";
    $("atualizacao-achado").hidden = true;
    // Revelado antes de escrito, como todo `role="alert"` desta janela.
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
  } finally {
    botao.disabled = false;
  }
}

/**
 * Baixa, confere a assinatura, instala e reabre.
 *
 * **Não há caminho de sucesso depois do `await`.** Quando dá certo, o processo
 * é encerrado e reaberto — no Windows pelo próprio instalador, nos outros dois
 * por `app.restart()` —, então a única linha que roda depois é a do erro. O
 * aviso do que isso custa está na marcação, acima do botão, e é lido antes de
 * ele ser apertado.
 */
async function instalarAtualizacao(confirmada = null) {
  // **O aviso vem antes do download** (E4 da 0.17): uma versão que muda a
  // versão do servidor pergunta primeiro, e só o PROSSEGUIR do aviso volta
  // aqui com a versão confirmada. O Rust confere de novo
  // (`TravessiaNaoConfirmada`): a tela não é a única porta.
  const nova = atualizacaoAchada;
  if (nova?.pede_aviso && confirmada !== nova.versao) {
    abrirTravessia(nova);
    return;
  }
  const instalar = $("atualizacao-instalar");
  const procurar = $("atualizacao-procurar");
  const erro = $("atualizacao-erro");
  instalar.disabled = true;
  procurar.disabled = true;
  erro.hidden = true;
  $("atualizacao-estado").textContent =
    "Baixando e conferindo a atualização. O SEELE vai fechar e abrir de novo sozinho.";
  $("atualizacao-andamento").hidden = false;
  naoMedido($("atualizacao-barra"), "Começando o download…");
  $("atualizacao-baixados").textContent = "";

  try {
    // Na mesma versão do servidor, o pedido de sempre, sem campo novo.
    await invoke("instalar_atualizacao", confirmada ? { confirmada } : undefined);
  } catch (falha) {
    // Qualquer falha daqui deixa este SEELE inteiro: o pacote é conferido antes
    // de qualquer arquivo instalado ser tocado. As seis frases dizem isso.
    $("atualizacao-andamento").hidden = true;
    $("atualizacao-estado").textContent = "";
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
    instalar.disabled = false;
    procurar.disabled = false;
    // A escolha foi consumida do lado do Rust — `instalar_atualizacao` a tira
    // do lugar em vez de emprestá-la. Quem quiser tentar de novo procura de
    // novo, e a consulta nova é o que confirma que a versão ainda é aquela.
    $("atualizacao-achado").hidden = true;
  }
}

// ------------------------------------------------------------------- ligação

$("botao-server").addEventListener("click", () => {
  if (CASCA.modaisDoServidor) $("botao-server").focus({ preventScroll: true });
  abrirServer("tela-boot");
});
// A engrenagem junto ao nome: a porta pessoal. A do servidor é o menu do nome
// do servidor (`menu-servidor.js`).
$("botao-server-sessao").addEventListener("click", () => abrirServer("tela-sessao", "pessoal"));
$("server-fechar").addEventListener("click", fecharServer);

// Clicar no véu fecha, como em toda camada desta janela — o
// `toda_camada_fecha_apertando_fora_dela` cobra isso de todas, e a
// configuração passou a ser uma na 0.9.0.
//
// A regra vale mais aqui que nas outras: esta camada tem cinco seções e muitos
// campos, e quem a abriu por engano no meio de uma conversa não deve ter de
// procurar o FECHAR entre eles.
fecharAoClicarFora("tela-server", fecharServer);

for (const botao of document.querySelectorAll(".server-secao[data-painel]")) {
  botao.addEventListener("click", () => abrirSecao(botao.id));
}

// No desktop os cargos são uma seção da administração. Nas outras cascas
// o editor conserva sua própria janela.
$("secao-cargos").addEventListener("click", () => {
  if (typeof abrirCargos !== "function") return;
  if (CASCA.modaisDoServidor) return abrirSecao("secao-cargos");
  fecharServer();
  abrirCargos({});
});

for (const botao of document.querySelectorAll(".server-modo")) {
  botao.addEventListener("click", () => escolherModo(botao.dataset.modo));
}

$("atualizacao-procurar").addEventListener("click", procurarAtualizacao);
// Sem argumento: o clique não é uma confirmação do aviso.
$("atualizacao-instalar").addEventListener("click", () => instalarAtualizacao());
$("travessia-cancelar").addEventListener("click", () => responderTravessia("cancelar"));
$("travessia-adiar").addEventListener("click", () => responderTravessia("adiar"));
$("travessia-prosseguir").addEventListener("click", () => responderTravessia("prosseguir"));
fecharAoClicarFora("travessia", () => responderTravessia("cancelar"));
$("travessia").addEventListener("keydown", (evento) => {
  if (evento.key === "Escape") {
    evento.preventDefault();
    evento.stopPropagation();
    responderTravessia("cancelar");
  }
  // O foco não sai da caixa enquanto ela pergunta (`aria-modal`).
  if (evento.key === "Tab") {
    const botoes = [...$("travessia").querySelectorAll("button:not([hidden]):not(:disabled)")];
    const [primeiro, ultimo] = [botoes[0], botoes.at(-1)];
    if (evento.shiftKey && document.activeElement === primeiro) {
      evento.preventDefault();
      ultimo.focus();
    } else if (!evento.shiftKey && document.activeElement === ultimo) {
      evento.preventDefault();
      primeiro.focus();
    }
  }
});

$("server-icone-escolher").addEventListener("click", escolherIcone);
$("server-icone-tirar").addEventListener("click", tirarIcone);

// Sair do campo é mandar. `change` é o evento que diz as duas coisas de uma vez
// — o valor mudou **e** a edição terminou —, e é ele que faz o Enter e o clique
// fora valerem a mesma coisa sem um botão no meio. Um valor escrito pelo script
// não o dispara, então o redesenho de meio em meio segundo não se manda de volta
// para o servidor.
$("server-nome-valor").addEventListener("change", renomearServidor);
// O Enter só tira o foco; quem manda continua sendo o `change` acima. Sem isto
// o cursor fica na caixa depois de renomear, e nada na tela diz que acabou.
$("server-nome-valor").addEventListener("keydown", (evento) => {
  if (evento.key === "Enter") $("server-nome-valor").blur();
});

// Os dois números da imagem, uma vez. São constantes do protocolo — não mudam
// enquanto este binário for este binário —, e a frase que os usa fica vazia até
// eles chegarem, em vez de trazer números escritos à mão que possam divergir.
invoke("regras_do_icone_do_server")
  .then((regras) => {
    regrasDoIcone = regras;
    desenharRegraDoIcone();
  })
  .catch((falha) => console.warn("regras_do_icone_do_server:", falha));

// A imagem do cabeçalho tem de acompanhar a sessão, e o cabeçalho fica na tela
// **ao lado** desta: o laço lá embaixo só roda com a configuração na frente. Daí
// este ouvinte, e daí ele ser estreito — `ServerChanged` é o único evento que a
// imagem pode ter mudado, e ele não chega por telemetria nem por mensagem.
//
// `ConnectStageChanged` é o zerar, e é ele porque é o único aviso que existe
// **antes** de haver sessão. Sem isto, entrar num servidor sem imagem logo
// depois de sair de um que tinha deixaria a imagem do anterior no cabeçalho do
// seguinte: a revisão de um servidor novo recomeça do zero, e nada chegaria para
// contradizer o que já estava desenhado.
listen("seele://event", (evento) => {
  const payload = evento.payload;
  if (payload === "ServerChanged") {
    seguirOServidor().catch((falha) => console.warn("ServerChanged:", falha));
    return;
  }
  if (payload && typeof payload === "object" && (payload.Ended || payload.ConnectStageChanged)) {
    esquecerIcone();
  }
});

// O andamento do download. Um canal separado do `seele://event` da conversa, e
// a separação é do Rust: aquele carrega o que a FFI emite sobre a sessão, e
// bytes baixados não são evento de sessão nenhuma — quem baixa não precisa
// estar em sessão, e quem está em sessão não deve peneirar bytes.
listen("seele://atualizacao", (evento) => {
  desenharAndamentoDoDownload(evento.payload);
});

function outraCaixaSobreOsAjustes() {
  const janela = $("tela-server");
  const abertas = document.querySelectorAll('[role="dialog"]:not([hidden]),[role="alertdialog"]:not([hidden])');
  return [...abertas].some((no) => no !== janela && !janela.contains(no) && focavel(no));
}

// Escape fecha, que é o que uma tela sobreposta faz. Só com ela na frente, ou
// engoliria a tecla de quem está fechando uma busca na sessão.
window.addEventListener("keydown", (evento) => {
  if (evento.key === "Escape" && !$("tela-server").hidden && !evento.defaultPrevented && !outraCaixaSobreOsAjustes()) {
    if (CASCA.modaisDoServidor?.ajustes.voltar({ pelaTecla: true })) {
      evento.preventDefault();
      return;
    }
    evento.preventDefault();
    fecharServer();
  }
});

/**
 * **O foco fica DENTRO de CONFIGURAÇÕES.** A camada é `aria-modal`, e a tela de trás continua no documento (a voz e a sessão seguem de pé atrás
 * dela): sem isto, o Tab saía do último controle direto para a entrada ou a sessão, e o leitor de tela anunciava como modal uma janela que o foco
 * deixava sem aviso. Tab no último controle volta ao primeiro, Shift+Tab no primeiro vai ao último, e um foco que já está fora (um clique no vão)
 * é trazido de volta. O Esc fecha (o ouvinte acima) e o foco volta a quem abriu (`fecharServerMesmo` → `voltarParaTela`).
 */
function focaveisDaConfiguracao() {
  const seletor = 'button, [href], input, select, textarea, summary, [tabindex]:not([tabindex="-1"])';
  return [...$("tela-server").querySelectorAll(seletor)]
    .filter((e) => !e.disabled && !e.closest("[hidden]") && e.getClientRects().length > 0);
}

function prenderOFocoDaConfiguracao(evento) {
  const raiz = $("tela-server");
  if (evento.key !== "Tab" || raiz.hidden || raiz.getAttribute("aria-modal") !== "true" || outraCaixaSobreOsAjustes()) return;
  const lista = focaveisDaConfiguracao();
  if (lista.length === 0) {
    evento.preventDefault();
    raiz.focus();
    return;
  }
  const primeiro = lista[0];
  const ultimo = lista[lista.length - 1];
  const ativo = document.activeElement;
  if (!raiz.contains(ativo)) {
    evento.preventDefault();
    (evento.shiftKey ? ultimo : primeiro).focus();
  } else if (evento.shiftKey && (ativo === primeiro || ativo === raiz)) {
    evento.preventDefault();
    ultimo.focus();
  } else if (!evento.shiftKey && ativo === ultimo) {
    evento.preventDefault();
    primeiro.focus();
  }
}

window.addEventListener("keydown", prenderOFocoDaConfiguracao);

// O estado inicial da tela, escrito uma vez com ela ainda escondida: a seção de
// áudio aberta. Nenhum quadro chega a mostrar o cabeçalho vazio.
abrirSecao("secao-audio");

// O nível de entrada muda sozinho, e é a única coisa viva nesta tela. Mesmo
// meio segundo da telemetria da sessão, e só com a tela na frente: um `invoke`
// duas vezes por segundo para uma tela escondida é uma volta de IPC por nada.
setInterval(() => {
  if (!$("tela-server").hidden) atualizarServer();
}, 500);

/* `nomeDaTecla` desceu para `base.js`.
 *
 * Esta lista era a única a nomear teclas, e deixou de ser: a linha de estado do
 * operador e a ajuda dizem a tecla de falar pelo nome. `base.js` carrega antes
 * das duas telas, e esta carrega depois de `tela-sessao.js`. */

/** Se o botão está esperando a próxima tecla. */
let ouvindoTecla = false;

/** Escreve na lista de atalhos qual tecla está valendo. */
function desenharTeclaDeFalar(codigo) {
  const botao = $("server-tecla-falar");
  if (!botao) return;
  botao.dataset.tecla = codigo;
  botao.textContent = nomeDaTecla(codigo);
  botao.setAttribute("aria-label", `Falar enquanto segura: ${nomeDaTecla(codigo)}. Clique para trocar`);
}

/**
 * Para de esperar tecla, com ou sem escolha.
 *
 * Sempre redesenha a partir do que está valendo de verdade, e não do que se
 * esperava gravar: se a gravação falhou, a lista tem de voltar a mostrar a
 * tecla antiga, que é a que ainda abre o microfone.
 */
function pararDeOuvirTecla() {
  ouvindoTecla = false;
  const botao = $("server-tecla-falar");
  if (botao) delete botao.dataset.ouvindo;
  // A faixa de contexto do cabeçalho também diz a tecla («segura ESPAÇO»), e
  // quem a redesenha com a tecla nova é `atualizarServer`, no próximo meio
  // segundo — o mesmo caminho do modo do microfone.
  recarregarTeclaDeFalar().then(desenharTeclaDeFalar);
  conferirMicrofone().catch((falha) => console.warn("microfone:", falha));
}

if ($("server-tecla-falar")) {
  $("server-tecla-falar").addEventListener("click", () => {
    ouvindoTecla = true;
    const botao = $("server-tecla-falar");
    botao.dataset.ouvindo = "sim";
    // O rótulo muda junto da cor: `06-clientes-gui.md` proíbe informação que
    // só a cor carregue, e «este botão está esperando» é informação.
    botao.textContent = "Aperte uma tecla";
  });

  // Fase de captura: esta janela tem outros ouvintes de `keydown`, e enquanto
  // se escolhe uma tecla nenhum deles pode agir. Escolher ESC não pode fechar
  // a tela no mesmo gesto.
  window.addEventListener(
    "keydown",
    (evento) => {
      if (!ouvindoTecla) return;
      evento.preventDefault();
      evento.stopPropagation();
      // Escape desiste sem trocar: é preciso haver uma saída para quem abriu
      // isto sem querer, e ela não pode ser «escolher alguma tecla».
      if (evento.code === "Escape") {
        pararDeOuvirTecla();
        return;
      }
      invoke("escolher_tecla_de_falar", { tecla: evento.code })
        .catch((falha) => console.warn("não consegui gravar a tecla:", falha))
        .finally(pararDeOuvirTecla);
      // A tecla nova pode não servir de atalho do sistema (SHIFT sozinho, por
      // exemplo): quem lê isso é a linha FORA DA JANELA, no próximo meio segundo
      // de `atualizarServer`.
    },
    true,
  );

  // Perder o foco desiste. Um botão deixado à espera capturaria a primeira
  // tecla de quem voltasse à janela para fazer outra coisa.
  window.addEventListener("blur", () => {
    if (ouvindoTecla) pararDeOuvirTecla();
  });
}

// ------------------------------------------ a tecla de falar fora da janela
//
// A opção e a frase do estado. O estado é do Rust (`tecla_global.rs`) e a frase
// é de `fraseDaTeclaGlobal` (`tela-sessao.js`): esta tela não decide nada, e
// não diz «ligada» antes de o Rust dizer que gravou.

/**
 * Desenha a opção a partir de um retrato, ou a esconde sem ele.
 *
 * `aviso` é uma frase a mais, quando gravar a escolha falhou: o interruptor
 * volta ao que está valendo e a frase diz por quê.
 */
function desenharTeclaGlobal(retrato, aviso = null) {
  const bloco = $("tecla-global-bloco");
  if (!bloco) return;
  bloco.hidden = !retrato;
  if (!retrato) return;
  $("server-tecla-global").checked = retrato.ligada;
  const estado = $("server-tecla-global-estado");
  estado.dataset.estado = retrato.estado;
  escreverOTexto(estado, [aviso, fraseDaTeclaGlobal(retrato)].filter(Boolean).join(" "));
}

/** Relê o estado e redesenha. Chamada por `atualizarServer`, com a tela aberta. */
async function atualizarTeclaGlobal() {
  desenharTeclaGlobal(await recarregarTeclaGlobal());
}

$("server-tecla-global")?.addEventListener("change", async (evento) => {
  try {
    const retrato = await invoke("ligar_tecla_global", { ligada: evento.target.checked });
    anotarTeclaGlobal(retrato);
    desenharTeclaGlobal(retrato);
  } catch (falha) {
    // O disco recusou: nada mudou no sistema, e a tela diz isso em vez de
    // deixar o interruptor numa posição que não é a que vale.
    console.warn("tecla de falar fora da janela:", falha);
    desenharTeclaGlobal(await recarregarTeclaGlobal(), FRASES_DA_TECLA_GLOBAL.naoGravou);
  }
});

// ----------------------------------------------- a permissão do microfone
//
// Veio da tela de entrada, que a comp da 0.9.0 dissolveu — e este é o lugar
// certo: a permissão é do sistema operacional e desta máquina, negá-la não
// impede de entrar num servidor, impede de falar. Perguntá-la antes de conectar
// era perguntar cedo demais.
//
// Conferida ao abrir a configuração, e não uma vez ao carregar a janela: num app
// não assinado a concessão morre a cada build, e quem foi aos ajustes do sistema
// resolver isso volta aqui para ver se resolveu.

async function conferirMicrofone() {
  const bloco = $("boot-microfone");
  if (!bloco) return;
  let permissao = "NaoSeSabe";
  try {
    permissao = await invoke("permissao_de_microfone");
  } catch (falha) {
    console.warn("permissao_de_microfone:", falha);
  }
  const dito = PERMISSAO_DE_MICROFONE[permissao];
  bloco.hidden = !dito;
  if (!dito) return;
  $("boot-microfone-diz").textContent = dito.diz;
  $("boot-microfone-nota").textContent = dito.nota;
}

$("boot-microfone-ajustes").addEventListener("click", () => {
  invoke("abrir_ajustes_do_microfone").catch((falha) =>
    console.warn("abrir_ajustes_do_microfone:", falha),
  );
});

/**
 * Os bytes de um PNG como um `data:` que um `<img>` aceita.
 *
 * Montado aqui, tipo de mídia incluído, e isso seria errado para um anexo — lá
 * o tipo é uma **alegação** de quem mandou, e o ADR 0027 proíbe a tela de
 * juntar as duas coisas. Aqui não há alegação nenhuma para o conteúdo
 * desmentir: a mensagem do protocolo carrega bytes e mais nada, e o que ela
 * aceita é PNG e só PNG, conferido nas duas pontas pela assinatura. `image/png`
 * não é uma promessa desta linha; é o que estes bytes já provaram ser antes de
 * chegarem aqui.
 *
 * `data:` e não um blob porque a Content Security Policy desta janela é
 * `img-src 'self' data:` e não se mexe nela por causa de uma imagem.
 */
function uriDeIcone(bytes) {
  // Em pedaços, e não `String.fromCharCode(...bytes)`: espalhar oito mil
  // argumentos numa chamada estoura a pilha em alguns motores, e a falha
  // apareceria como a imagem simplesmente não desenhando.
  let cru = "";
  for (let de = 0; de < bytes.length; de += 4096) {
    cru += String.fromCharCode.apply(null, bytes.slice(de, de + 4096));
  }
  return `data:image/png;base64,${btoa(cru)}`;
}

/**
 * O tom da pílula de estado de cada MOD — só enfeite, nunca informação.
 *
 * A frase (`ATIVO NESTE SERVIDOR`, `SELECIONADO · falta SALVAR`…) é escrita por
 * `camada-mods.js` e continua sendo o que diz o estado; aqui ela só ganha
 * `data-tom`, que a folha lê para pintar a pílula de verde, laranja ou neutra.
 * Sem o atributo a pílula é neutra e a tela inteira continua legível.
 */
function marcarOTomDosMods() {
  const lista = $("lista-mods");
  if (!lista) return;
  for (const estado of lista.querySelectorAll(".mods-estado")) {
    const frase = estado.textContent;
    const tom = frase.startsWith("Ativo") ? "ativo"
      : frase.startsWith("Vai ser") ? "pendente"
        : "neutro";
    if (estado.dataset.tom !== tom) estado.dataset.tom = tom;
  }
}
if (typeof MutationObserver === "function" && $("lista-mods")) {
  new MutationObserver(marcarOTomDosMods).observe($("lista-mods"), { childList: true, subtree: true });
}


/**
 * Os alertas sonoros desta máquina (0.19): o interruptor, o volume, o TESTAR e
 * uma caixa por grupo. O motor (`alertas-sonoros.js`) é o dono das
 * preferências e as grava; aqui só se desenha o que ele diz e se devolve o que
 * a pessoa mexeu. Com o interruptor desligado, a régua e as caixas ficam
 * apagadas **com o valor que tinham**: ligar de novo não pergunta tudo outra vez.
 */
function ligarOsAlertasSonoros() {
  const ligado = $("alertas-ligado");
  const volume = $("alertas-volume");
  const valor = $("alertas-volume-valor");
  const caixas = [...document.querySelectorAll("#alertas-bloco input[data-grupo]")];
  function desenhar() {
    const prefs = alertasSonoros.preferencias();
    ligado.checked = prefs.ligado;
    const percentual = Math.round(prefs.volume * 100);
    volume.value = String(percentual);
    valor.textContent = `${percentual}%`;
    volume.setAttribute("aria-valuetext", `${percentual} por cento`);
    for (const caixa of caixas) caixa.checked = prefs.grupos[caixa.dataset.grupo] === true;
    volume.disabled = !prefs.ligado;
    for (const caixa of caixas) caixa.disabled = !prefs.ligado;
    $("alertas-bloco").dataset.desligado = prefs.ligado ? "nao" : "sim";
  }
  ligado.addEventListener("change", () => {
    alertasSonoros.definir({ ligado: ligado.checked });
    // Desligar cala o que estiver tocando agora (uma ligação que chega).
    if (!ligado.checked) alertasSonoros.pararTudo();
    desenhar();
  });
  volume.addEventListener("input", () => {
    alertasSonoros.definir({ volume: Number(volume.value) / 100 });
    desenhar();
  });
  for (const caixa of caixas) {
    caixa.addEventListener("change", () => {
      alertasSonoros.definir({ grupos: { [caixa.dataset.grupo]: caixa.checked } });
      desenhar();
    });
  }
  $("alertas-testar").addEventListener("click", () => alertasSonoros.tocar("conectou", { teste: true }));
  desenhar();
}
ligarOsAlertasSonoros();

// ------------------------------------------------ as notificações do sistema
//
// O interruptor e a frase do estado. A escolha e a permissão são de quem as
// guarda (o Rust no app, a ponte na página) e a frase é de `fraseDoEstado`
// (`notificacao-do-sistema.js`): esta tela não decide nada, e não diz
// «ligadas» antes de quem grava dizer que gravou.

/** De quanto em quanto a tela aberta relê o estado: a permissão muda fora dela (nos ajustes do sistema, nas permissões do navegador). */
const NOTIFICACOES_A_CADA_MS = 5000;

/** Quando o estado foi lido por último, e o sistema desta máquina (`plataforma`), para a frase do caminho. */
let notificacoesLidasEm = 0;
let plataformaDasNotificacoes = null;

/**
 * Desenha o interruptor e a frase a partir de um retrato `{ ligadas,
 * permissao }`, ou diz que não se sabe.
 *
 * `aviso` é uma frase a mais, quando gravar a escolha falhou: o interruptor
 * volta ao que está valendo e a frase diz por quê. Onde o navegador não tem
 * notificação (`NaoHa`), o interruptor fica desligado e parado, e a frase diz
 * que não há.
 */
function desenharNotificacoesDoSistema(retrato, aviso = null) {
  const chave = $("notificacoes-ligadas");
  const estado = $("notificacoes-estado");
  if (!chave || !estado) return;
  chave.checked = Boolean(retrato?.ligadas);
  chave.disabled = !retrato || retrato.permissao === "NaoHa";
  estado.dataset.permissao = retrato?.permissao ?? "";
  const frase = retrato
    ? notificacaoDoSistema.fraseDoEstado(retrato, plataformaDasNotificacoes)
    : FRASES_DA_NOTIFICACAO.desconhecido;
  escreverOTexto(estado, [aviso, frase].filter(Boolean).join(" "));
}

/** Relê o estado e redesenha. */
async function relerNotificacoesDoSistema(aviso = null) {
  notificacoesLidasEm = Date.now();
  plataformaDasNotificacoes ??= await invoke("plataforma").catch(() => null);
  desenharNotificacoesDoSistema(await notificacaoDoSistema.estado(), aviso);
}

/** Chamada por `atualizarServer`, com a tela aberta: relê de tempos em tempos, e não a cada meio segundo. */
async function atualizarNotificacoesDoSistema() {
  if (Date.now() - notificacoesLidasEm < NOTIFICACOES_A_CADA_MS) return;
  await relerNotificacoesDoSistema();
}

// **Nada é esperado antes de `definir`**: na página de navegador é dentro
// deste gesto que a permissão é pedida, e um `await` antes dele a tiraria do
// gesto — o navegador não mostra a pergunta, ou a mostra de um jeito que
// ensina a recusar. Por isso o ouvinte não é `async`.
$("notificacoes-ligadas")?.addEventListener("change", (evento) => {
  notificacaoDoSistema.definir(evento.target.checked).then(
    (retrato) => {
      notificacoesLidasEm = Date.now();
      desenharNotificacoesDoSistema(retrato);
    },
    (falha) => {
      // Não gravou: nada mudou, e a tela diz isso em vez de deixar o
      // interruptor numa posição que não é a que vale.
      console.warn("notificações do sistema:", falha);
      return relerNotificacoesDoSistema(FRASES_DA_NOTIFICACAO.naoGravou);
    },
  );
});

// O botão SEÇÕES (só no celular, dentro de uma seção): volta ao índice e põe o foco na seção que estava aberta.
$("server-ao-indice").addEventListener("click", () => {
  // Voltar ao índice sai da seção: o teste do microfone, se houver, para (só ele).
  if (relogioDoTeste !== null || testeVivo !== null) pararOTesteDeMicrofone().catch((falha) => console.warn("teste:", falha));
  vistaDoServer("indice");
  (document.querySelector('.server-secao[aria-current="true"]') ?? document.querySelector(".server-secao"))?.focus();
});

// ------------------------------------------------------ COPIAR DIAGNÓSTICO

/**
 * Põe um texto na área de transferência. A API moderna primeiro; onde o
 * WKWebView a recusa, o comando antigo sobre um campo escondido, como em
 * `camada-portaria.js`. Devolve se copiou.
 */
async function copiarTexto(texto) {
  if (navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(texto);
      return true;
    } catch (falha) {
      console.warn("copiar o diagnóstico pela área de transferência:", falha);
    }
  }
  const campo = document.createElement("textarea");
  campo.value = texto;
  campo.setAttribute("readonly", "");
  campo.style.position = "fixed";
  campo.style.opacity = "0";
  document.body.append(campo);
  campo.select();
  try {
    return document.execCommand("copy");
  } catch (falha) {
    console.warn("copiar o diagnóstico pelo comando antigo:", falha);
    return false;
  } finally {
    campo.remove();
  }
}

/** COPIAR DIAGNÓSTICO: o registro da última chamada, e uma frase curta do que houve. */
async function copiarDiagnostico() {
  const frase = $("diagnostico-copia");
  frase.textContent = "";
  let texto;
  try {
    texto = await invoke("diagnostico_da_ultima_chamada");
  } catch (falha) {
    console.warn("ler o registro da última chamada:", falha);
    frase.textContent = FRASES_DO_DIAGNOSTICO.naoLeu;
    return;
  }
  if (typeof texto !== "string" || !texto) {
    frase.textContent = FRASES_DO_DIAGNOSTICO.nenhuma;
    return;
  }
  frase.textContent = (await copiarTexto(texto))
    ? FRASES_DO_DIAGNOSTICO.copiado
    : FRASES_DO_DIAGNOSTICO.naoCopiou;
}

$("diagnostico-copiar")?.addEventListener("click", copiarDiagnostico);
// **Só no app.** A página do navegador não grava chamada nenhuma (o registro é
// do `seele-app`), e o bloco diria «cada chamada deixa um registro neste
// computador» sobre um computador em que isso não acontece.
if (typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI && $("diagnostico-bloco")) {
  $("diagnostico-bloco").hidden = true;
}
