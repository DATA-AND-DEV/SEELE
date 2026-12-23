// SEELE — a tela de chamada (`#tela-chamada`).
//
// A grade de quem está na sala de voz: um cartão por pessoa, com estado em
// palavra, sinal e volume; e o monitor da sala à direita. É a tela `chamada` do comp
// v3 (`.superpowers/sdd/comp-inventario-v3.md` §7).
//
// ---- o que este arquivo não decide ----
//
// Nada. A faixa de cada sincronia chega decidida do core (`SignalBand`), quem
// está falando chega no snapshot, a severidade de um aviso chega decidida, e as
// quatro ações são quatro `invoke`. Não há limiar, não há média calculada aqui
// e não há estado derivado de protocolo — a mesma regra que o topo de `base.js`
// escreve para a janela inteira, e que `specs/06-clientes-gui.md` escreve para
// os dois clientes.
//
// ---- o que saiu, e por quê ----
//
// O v2 desta tela desenhava metade dos campos vazios, com travessão e `title`
// explicando a falta. O v3 é a resposta a um teste entre duas máquinas que
// achou a interface fiel e difícil ao mesmo tempo, e numa tela que existe para
// ser simples um travessão explicado é ruído: quem entra numa sala de voz quer saber
// quem está falando, não quais campos este protocolo ainda não carrega.
//
// Então saíram, em vez de ficarem vazios:
//
//   - **a onda por pessoa.** `Telemetry.input_level` é escalar e é **nosso** —
//     amplitude por interlocutor não atravessa a fronteira e não é derivável de
//     nada que atravesse. Vinte e quatro barras paradas seriam vinte e quatro
//     afirmações de silêncio; oscilando, vinte e quatro mentiras animadas com o
//     nome de outra pessoa embaixo.
//   - **o atraso por pessoa.** `Telemetry.rtt_ms` é o desta máquina até o
//     servidor, um número só. Ele continua na telemetria da tela de operação, que
//     é onde ele é verdade.
//   - **a tag de subsistema** (`MEDIA·01`), que o protocolo não tem.
//   - **a rota e o cronômetro da conexão**, pela mesma razão — ver `EM SESSÃO`,
//     abaixo, para o que ficou no lugar do segundo.
//
// O registro dessas ausências não sumiu do produto: ele está no inventário
// (§1.3, §7 e §9.7), que é onde alguém procura antes de tentar desenhá-las de
// novo. Uma tela não é o lugar de guardar a lista do que o protocolo não tem.
//
// ---- o que vem de fora ----
//
// `naoMedido`, `medido`, `duracao`, `comecoDaSessao`, `blocos`, `volumesLidos`
// e `lerVolumes` são declarados em `tela-sessao.js`, e este arquivo os usa em
// vez de escrever os seus. Os scripts dividem um escopo global (ADR 0019, e o
// bloco de abertura de `base.js`), e `tela-fim.js` já faz o mesmo com
// `desenhado` e `linhaAberta`.
//
// `volumesLidos` em particular **precisa** ser o mesmo mapa das duas telas: é a
// última resposta de `volumes_locais`, e duas cópias dela são duas telas
// discordando sobre o mesmo controle. O volume em si mora no Rust, na conexão
// (F1-vazamento): a janela não guarda o dela, e um servidor novo começa sem
// volume nenhum. `comecoDaSessao` pela mesma razão do mapa — o relógio daqui e
// o `UPTIME` de lá contam a mesma coisa.

"use strict";

/**
 * Os eventos que **esta janela** viu passar, do mais novo para o mais velho.
 *
 * O comp desenha cinco linhas de histórico — `NUNES.S entrou`,
 * `HORAKI.H saiu` — e o inventário §9.8 deixou em aberto quanto disso o servidor
 * guarda. A resposta é: nada. `Event::RosterChanged` diz que o roster mudou,
 * nunca o quê, e não há histórico de entrada, saída nem mudo em lugar
 * nenhum do core.
 *
 * Então esta lista carrega só o que passou por aqui de verdade: os avisos que o
 * core levantou desde que a janela abriu, e as duas chaves que esta pessoa
 * virou nesta tela. É pouco, e é honesto — a alternativa era escrever um
 * passado que ninguém registrou.
 */
const EVENTOS_DA_CHAMADA = [];

/** Quantos eventos ficam. O painel tem altura para uns dez; o resto é rolagem. */
const EVENTOS_LEMBRADOS = 40;

// ------------------------------------------------------------------- desenho

/**
 * A tela inteira, a partir de um snapshot — ou da falta de um.
 *
 * `null` é o estado normal desta tela sem sessão, e não um erro: ela é
 * alcançável só de dentro da operação, mas a sessão pode acabar com ela aberta.
 */
function desenharChamada(snapshot) {
  const voice_room = snapshot ? snapshot.voice_rooms.find((c) => c.occupied_by_us) : null;

  desenharORodapeDoOperador(voice_room, snapshot?.minha_transmissao);
  desenharBarraDaChamada(snapshot, voice_room);
  desenharPalco(snapshot, voice_room);
  desenharAvisoDaQualidade(snapshot, voice_room);
  desenharCartoes(snapshot, voice_room);
  desenharOPalcoDosMods(snapshot);
}

// ------------------------------------------------- o aviso de qualidade

/**
 * **A frase que diz de que lado está o problema** quando a ligação fica ruim.
 *
 * Uma frase só, e só quando o núcleo a acende: o lado, a pessoa e a hora de
 * acender e de apagar (com a histerese que não deixa piscar) chegam decididos
 * em `snapshot.qualidade.aviso` (`seele-ffi/src/qualidade.rs`). Aqui não há
 * limiar nem média — a regra do topo deste arquivo. O texto é de `frases.js`.
 *
 * O parágrafo é `role="status"`: quem usa leitor de tela ouve a frase quando
 * ela aparece, uma vez, e não a cada redesenho — o texto só é reescrito quando
 * muda.
 */
function desenharAvisoDaQualidade(snapshot, voice_room) {
  const aviso = $("chamada-aviso");
  if (!aviso) return;
  const frase = fraseDaQualidade(snapshot?.qualidade?.aviso ?? null, voice_room);
  if (aviso.textContent !== frase) aviso.textContent = frase;
  if (aviso.hidden !== !frase) aviso.hidden = !frase;
  const lado = frase ? snapshot.qualidade.aviso.lado : "";
  if ((aviso.dataset.lado ?? "") !== lado) aviso.dataset.lado = lado;
}

/**
 * O texto do aviso, ou `""` sem aviso. Uma pessoa que o núcleo culpa e que já
 * saiu do retrato (o aviso e a sala são do mesmo retrato, mas um MOD pode ter
 * escondido alguém) vira a frase que não culpa ninguém, e não um nome vazio.
 */
function fraseDaQualidade(aviso, voice_room) {
  if (!aviso || !voice_room) return "";
  const texto = FRASES_DA_QUALIDADE[aviso.lado];
  if (typeof texto !== "function") return "";
  if (aviso.lado !== "DeAlguem") return texto();
  const pessoa = voice_room.people.find((p) => p.id === aviso.pessoa);
  return pessoa ? texto(nomeNaChamada(pessoa)) : FRASES_DA_QUALIDADE.DaLigacao();
}

/**
 * O nome de uma pessoa como o cartão o escreve, sem o «(você)»: o nome
 * exibido do perfil oficial, ou o apelido apresentado.
 */
function nomeNaChamada(pessoa) {
  const exibido = typeof perfilOficial === "function" ? perfilOficial(pessoa.id)?.nome_exibido?.trim() : "";
  return exibido || apelidoApresentado(pessoa.id, pessoa.nickname);
}

// ------------------------------------------------------- o palco dos MODs

/**
 * Se o palco está escondido atrás da grade. **Começa escondido**, e volta a
 * escondido quando o palco sai: quem o traz à frente é a pessoa, com VER O
 * PALCO. A grade é onde moram as capas de quem fala (D-capa-1), e um MOD que
 * registra o palco não tira a grade da vista de ninguém sem ela pedir.
 */
let palcoDosModsEscondido = true;

/**
 * **`chamada.palco`** (rascunho da API 6, §5; tarefa 7, Step 5): o palco dos
 * MODs, como vista alternativa à grade.
 *
 * A substituição escolhida — pela preferência desta máquina, ou pela
 * prioridade — é o miolo; os acréscimos moram numa faixa abaixo dele, na
 * ordem do registro. Só dentro de uma sala: o palco é da chamada.
 *
 * **Começa escondido**: o palco que chega não toma a vista. VER O PALCO, na
 * barra da chamada, aparece com ele e o traz à frente; VER A GRADE o devolve
 * para trás.
 *
 * **Chamado também pelo desenho da sessão**, e não só pelo desta tela: a
 * chamada só se redesenha com a vista dela à frente, e quem sai da sala com a
 * conversa à frente deixaria o palco montado — e o som dele seguiria. Sair da
 * sala o desmonta, e `calarOsSonsQueSairamDaTela` cala o que ele tocava; o
 * palco escondido por VER A GRADE continua montado, e o som dele continua
 * (rascunho §11).
 */
function desenharOPalcoDosMods(snapshot) {
  const palco = $("palco-de-mods");
  if (!palco) return;
  const sala = snapshot?.voice_rooms?.find((s) => s.occupied_by_us) ?? null;
  // A região que a casca não tem fica vazia, e quem contribui sabe
  // (`regiaoAusente`, em `base.js`).
  const naCasca = Boolean(sala) && !regiaoAusente("chamada.palco");
  const escolhida = naCasca
    ? contribuicoesDosMods.escolherSubstituicao(
      "chamada.palco",
      "",
      typeof modPreferidoPara === "function" ? modPreferidoPara("chamada.palco") : "",
    ).escolhida
    : null;
  const desenho = escolhida ? montarContribuicao(escolhida, "") : null;
  const acrescimos = naCasca ? conteudoDasContribuicoes("chamada.palco") : [];
  repovoar($("palco-de-mods-miolo"), desenho ? [desenho] : []);
  repovoar($("palco-de-mods-acrescimos"), acrescimos);
  porOEscondido($("palco-de-mods-acrescimos"), acrescimos.length === 0);

  const tem = Boolean(desenho) || acrescimos.length > 0;
  if (!tem) palcoDosModsEscondido = true;
  // **De quem é o palco**, escrito pelo produto, e não pelo MOD.
  const quem = [...new Set([
    ...(desenho ? [escolhida.mod] : []),
    ...acrescimos.map((no) => no.dataset.mod),
  ])];
  porOTexto($("palco-de-mods-quem"), tem ? `Telas de ${quem.join(" e ")}` : "");
  const aFrente = tem && !palcoDosModsEscondido;
  porOEscondido(palco, !aFrente);
  if ($("vista-chamada").hasAttribute("data-palco-de-mods") !== aFrente) $("vista-chamada").toggleAttribute("data-palco-de-mods", aFrente);
  porOEscondido($("palco-de-mods-ver-o-palco"), !(tem && palcoDosModsEscondido));

  // Quem está no palco, e onde: a substituição no miolo, os acréscimos na
  // faixa. Um MOD que faz os dois mede pelo miolo.
  modsDoPalco.clear();
  for (const no of acrescimos) modsDoPalco.set(no.dataset.mod, "palco-de-mods-acrescimos");
  if (desenho) modsDoPalco.set(escolhida.mod, "palco-de-mods-miolo");
  // Só a quem chegou, ou mudou de lugar: o tamanho que muda é do observador.
  dizerOTamanhoDoPalco(true);
}

/** Os MODs do palco agora, cada um com o contêiner que é dele. */
const modsDoPalco = new Map();

/** O que cada MOD do palco já ouviu: `contêiner:largura×altura`. */
const tamanhoDoPalcoDito = new Map();

/**
 * **O tamanho do palco, a cada MOD dele** (rascunho da API 6, §5 e §7.2): o
 * `lugar` com a largura e a altura que ele tem ali — a substituição, o miolo;
 * o acréscimo, a faixa — e `regiao: 'chamada.palco'`, para o MOD saber de que
 * lugar é o tamanho. Escondido, 0 × 0. Só quando muda, e para quem a API tem
 * os eventos da tela; quem chega ao palco ouve o tamanho de agora.
 *
 * **Dois caminhos, um dono cada.** O desenho chama com `soQuemChegou`: só o
 * MOD que entrou no palco, ou trocou de lugar nele, ouve o tamanho de agora.
 * O tamanho que muda — a janela, a coluna, VER O PALCO e VER A GRADE — é do
 * `ResizeObserver`. Medir a cada desenho cobriria o observador: o laço da
 * chamada passa a cada meio segundo, e a bancada não veria o observador
 * faltar (medido).
 */
function dizerOTamanhoDoPalco(soQuemChegou = false) {
  for (const id of [...tamanhoDoPalcoDito.keys()]) {
    if (!modsDoPalco.has(id)) tamanhoDoPalcoDito.delete(id);
  }
  if (modsDoPalco.size === 0) return;
  const casca = cascaDoRetrato();
  for (const [id, onde] of modsDoPalco) {
    const caixa = $(onde);
    const largura = Math.round(caixa?.clientWidth ?? 0);
    const altura = Math.round(caixa?.clientHeight ?? 0);
    const chave = `${onde}:${largura}×${altura}`;
    const dito = tamanhoDoPalcoDito.get(id);
    if (dito === chave) continue;
    if (soQuemChegou && dito?.startsWith(`${onde}:`)) continue;
    const instancia = modsCarregados.get(id);
    if (!instancia?.admite?.(geracaoDaSessao)) continue;
    if (!(CAPACIDADES_POR_API[Number(instancia.api)] ?? []).includes("eventos-da-tela")) continue;
    tamanhoDoPalcoDito.set(id, chave);
    donoDaRegiao({ id, hash: instancia.hash }, instancia).falar({
      nome: "lugar",
      onde: casca.onde,
      regioes: casca.regioes,
      largura,
      altura,
      regiao: "chamada.palco",
    });
  }
}

// O tamanho muda sem retrato novo: a janela, a coluna, VER O PALCO.
if (typeof ResizeObserver === "function") {
  const observador = new ResizeObserver(() => dizerOTamanhoDoPalco());
  observador.observe($("palco-de-mods-miolo"));
  observador.observe($("palco-de-mods-acrescimos"));
}

// **A saída é do produto**: ver a grade esconde o palco sem desmontá-lo, e a
// volta é do mesmo lado. Registrados uma vez, como os controles do palco da
// transmissão.
$("palco-de-mods-ver-a-grade").addEventListener("click", () => {
  palcoDosModsEscondido = true;
  desenharOPalcoDosMods(desenhado);
});
$("palco-de-mods-ver-o-palco").addEventListener("click", () => {
  palcoDosModsEscondido = false;
  desenharOPalcoDosMods(desenhado);
});

/**
 * O palco: a transmissão de tela desta sala, ou o que a tela diz sem nenhuma.
 *
 * Três coisas moram aqui e nenhuma delas é decisão:
 *
 *   1. **quem** está compartilhando, que é o consentimento da §4 da spec de
 *      22/08 aparecendo em algum lugar — no Windows a captura do sistema não
 *      pergunta nada a ninguém, e esta linha é o único aviso que existe;
 *   2. **quantas pessoas recebem**, como o servidor conta — `ScreenViewers`, o
 *      mesmo N pelo qual ele divide o teto no §5.1;
 *   3. **os controles desta transmissão**: o som dela, separado do das pessoas,
 *      e parar de assistir.
 *
 * # O que saiu daqui no R20
 *
 * O item 2 era «o que está saindo agora, ao lado do que foi pedido» (§5), e a
 * coluna da esquerda nunca teve número: nada nesta ponte mede resolução, quadros
 * ou banda. Três caixas escreviam «ainda não há medida» sobre o vídeo, para
 * sempre. Elas voltam quando houver medida de verdade, ligadas à transmissão
 * certa — ver a nota em `TelaEmCurso`.
 *
 * A contagem também mudou de fonte: era o roster desta máquina menos quem
 * compartilha, e incluía quem escolheu não assistir.
 *
 * **`snapshot.tela` é a que esta pessoa está assistindo**, e `minha_transmissao`
 * é a que ela está mandando. As duas podem existir ao mesmo tempo, e antes do
 * ADR 0054 havia um campo só, preenchido com a primeira transmissão da sala.
 */
function desenharPalco(snapshot, voice_room) {
  const palco = $("palco");
  const tela = snapshot ? snapshot.tela ?? espelhoNoPalco(snapshot) : null;

  // **«Câmera» ou «tela», pelo que a abertura do fluxo declarou** — e nenhum
  // dos dois antes de ela chegar (`palavrasDaTransmissao`, em `camera.js`).
  const palavras = palavrasDaTransmissao(tela ? tela.tela : null);
  // Todo texto daqui só é escrito quando muda (`porOTexto`, 2.0.9): esta função
  // roda várias vezes por segundo com a sala parada.
  porOTexto($("palco-titulo-tipo"), palavras.titulo ?? "");
  palco.dataset.tipo = palavras.tipo ?? "";

  if (!tela) {
    palco.dataset.transmitindo = "nao";
    porOTexto($("palco-razao"), "");
    // A sala ainda pode ter transmissões depois de parar de assistir.
    const nota = $("palco-nota");
    nota.hidden = true;
    porOTexto(nota, "");
    // **Sem transmissão, sem caixa** (0.19, pedido do dono): uma moldura preta
    // sobre uma sala em que ninguém compartilha parecia uma transmissão
    // travada, e comia o lugar dos cartões. O palco só existe enquanto há tela
    // — a que se assiste, ou a que a sala oferece e esta pessoa escolheu não
    // ver (NÃO VER): aí a caixa fica, porque é nela que o VER mora. O texto e
    // o estado continuam escritos nele (a bancada os lê), e COMPARTILHAR mora
    // na barra de baixo, e só lá.
    //
    // **Só as transmissões dos outros** (relato do dono em 05/12/2026): a
    // própria transmissão contava, e com a própria câmera ligada o palco
    // aparecia vazio com «Ninguém está compartilhando a tela» — por cima da
    // prévia da câmera, que morava dentro dele. Quem transmite não assiste a
    // si mesmo pelo servidor, e a câmera tem o quadro dela.
    palco.hidden = !(Array.isArray(snapshot?.transmissoes) &&
      snapshot.transmissoes.some((transmissao) => !transmissao.e_minha));
    //
    // **Com o palco à vista, alguém está compartilhando** (prova das janelas no
    // Mac, 21/12/2026): a frase dizia «Ninguém está compartilhando a tela»
    // também aqui — na troca de tela e enquanto a imagem não chegava. Quem e o
    // quê vêm de `fraseDoPalcoSemImagem` (`palco-imagem.js`).
    porOTexto($("palco-quem"), !snapshot ? "Desconectado"
      : !palco.hidden ? fraseDoPalcoSemImagem(snapshot, naCascaDoCelular()) ?? ""
      : "Ninguém está compartilhando a tela");
    if ("fala" in $("palco-quadro").dataset) delete $("palco-quadro").dataset.fala;
    desenharOQuadroDaTela(palco);
    $("palco-parada").hidden = true;
    $("palco-controles").hidden = true;
    $("palco-aperto").hidden = true;
    botaoDeCinema(false);
    return;
  }

  palco.dataset.transmitindo = "sim";
  palco.hidden = false;
  // **A tela de alguém entra no palco sozinha quando começa** (como no
  // Discord; pedido do dono em 05/12/2026). Uma vez por transmissão, só a tela
  // (a câmera de alguém fica na grade, ao lado das pessoas), só a dos outros
  // e só no computador. Desfaz-se com «Ver todos na sala», com o Escape ou
  // com outro clique na imagem — e ela não volta sozinha depois disso.
  if (!tela.e_minha && (palavras.tipo === "monitor" || palavras.tipo === "window") &&
      !telasQueJaEntraramNoPalco.has(tela.tela) && !naCascaDoCelular()) {
    telasQueJaEntraramNoPalco.add(tela.tela);
    destaque = "palco";
  }
  desenharOQuadroDaTela(palco);

  // `tela.de` é o identificador de quem compartilha, e o nome vem do roster da
  // sala. Sem casamento — a pessoa saiu entre dois quadros — a frase diz que
  // alguém está, e não um nome que esta janela inventaria.
  const dono = voice_room ? voice_room.people.find((pessoa) => pessoa.id === tela.de) : null;
  //
  // **«Tela de Bia»**, como o rótulo do quadro do protótipo aprovado da 2.0:
  // a tela agora é um quadro da grade, ao lado do cartão da própria Bia, e o
  // rótulo diz de quem ela é. Antes de a abertura declarar o tipo, «Bia · Ao
  // vivo» — ele não afirma tela nem câmera (`palavrasDaTransmissao`).
  // **A câmera de alguém no palco é o cartão dela** (um cartão por pessoa):
  // o rótulo é o nome, e o anel de quem fala vem junto (`desenharCartoes`
  // esconde o cartão da grade enquanto isso).
  const rosto = !tela.e_minha && palavras.tipo === "camera" && dono && !naCascaDoCelular();
  $("palco-quem").textContent = tela.e_minha
    ? palavras.sua
    : rosto ? apelidoApresentado(dono.id, dono.nickname)
    : palavras.deQuem(dono ? apelidoApresentado(dono.id, dono.nickname) : "alguém desta sala");
  const quadroDoPalco = $("palco-quadro");
  if (rosto) porODado(quadroDoPalco, "fala", dono.speaking ? "sim" : "nao");
  else if ("fala" in quadroDoPalco.dataset) delete quadroDoPalco.dataset.fala;

  // Só a contagem, e ela é a do **servidor**: `ScreenViewers` conta assinaturas
  // de verdade. A resolução saiu daqui junto com as três caixas de métrica — ela
  // nunca foi medida, e `0p` era o que a ponte mandava. Ver R20.
  //
  // A contagem que estava aqui era o roster desta máquina menos quem
  // compartilha, e incluía quem escolheu não assistir: duas contagens para a
  // mesma pergunta, discordando. Ver `TelaEmCurso::espectadores`.
  $("palco-razao").textContent = assistindo(tela.espectadores);

  // As duas frases diziam que a imagem não aparecia aqui, e diziam a verdade
  // até a imagem passar a aparecer. A de quem transmite ainda tem o que
  // explicar: o que ela vê é o espelho do que saiu, e não a própria tela sendo
  // redesenhada — a diferença aparece quando um quadro é descartado pelo teto.
  const nota = $("palco-nota");
  nota.hidden = true;
  nota.textContent = "";

  // O motivo de uma parada chega como **nome** (`TelaEmCurso::parada`), e a
  // frase é escrita aqui, como a de todo enum deste produto. O `??` cobre um
  // nome que esta janela não conhece: diz que parou, que é o que ela sabe, e
  // não inventa a causa.
  const parada = $("palco-parada");
  parada.hidden = !tela.parada;
  parada.textContent = tela.parada
    ? (palavras.tipo === "camera"
      ? FRASES_DA_CAMERA.paradas[tela.parada] ?? FRASES_DA_CAMERA.paradaDesconhecida
      : PARADAS[tela.parada] ?? "A tela compartilhada parou")
    : "";

  desenharControlesDoPalco(tela);
  desenharSomDoPalco().catch((falha) => console.warn("som do palco:", falha));
  // A TELA CHEIA é da imagem que chega pelo decodificador. A própria câmera
  // não passa por ele — é a prévia da mídia —, e o botão abriria um quadro
  // vazio em tela cheia.
  botaoDeCinema(!ehAMinhaCamera(tela.tela));
}

// ------------------------------------------------- a tela como quadro da grade

/**
 * **Se a tela está ampliada dentro da chamada** («Ver tela» do protótipo).
 *
 * A tela compartilhada é um quadro da grade, do mesmo tamanho dos cartões
 * (protótipo aprovado da 2.0, `Room.tsx`; pedido do dono em 03/12/2026: «como no
 * protótipo»). Ver em tamanho grande continua possível, e do jeito do
 * protótipo: o quadro cresce e os outros vão para uma faixa ao lado. Volta com
 * «Ver todos na sala», com outro clique na imagem ou com o Escape. A janela
 * inteira continua sendo o TELA CHEIA — e no celular, onde a tela já tem a
 * largura toda, ampliar é ela (o toque na imagem, abaixo).
 *
 * Uma variável desta janela e não do Rust: é a disposição da vista, como a
 * rolagem, e não uma escolha que sobrevive à sessão. Volta a `false` quando a
 * imagem sai (`aplicarFocoDaTela`): uma faixa de cartões em volta de nada não
 * diz a ninguém como voltar.
 */
let focoNaTela = false;

/**
 * **O que está no palco da chamada** (pedido do dono em 05/12/2026: «eu clico e
 * ele fica em evidência, como no Discord»): `"palco"` (a imagem que chega — a
 * tela ou a câmera de alguém, ou o espelho da própria tela), `"camera"` (a
 * própria câmera, no quadro dela), ou `null` (a grade).
 *
 * Uma pessoa recebe **uma** transmissão por vez (`palco-imagem.js`: uma cópia
 * na descida, um decodificador), e isso não muda aqui: pôr no palco a tela de
 * outra pessoa é trocar a imagem do palco para ela (`trocarDeTransmissao`) e
 * destacá-lo. `focoNaTela` continua dizendo se o palco da imagem está em
 * destaque, que é o que os gestos antigos («Ver tela», o clique na imagem)
 * liam.
 */
let destaque = null;

/**
 * As transmissões que já entraram no palco sozinhas, para entrarem **uma vez**:
 * a tela de alguém que começa a ser assistida vai para o palco (como no
 * Discord); quem volta à grade com «Ver todos na sala» não a vê voltar a cada
 * redesenho.
 */
const telasQueJaEntraramNoPalco = new Set();

/** Amplia ou devolve a tela à grade. */
function trocarFocoDaTela(ligado) {
  destacarQuadro(ligado ? "palco" : null);
}

/** Põe um quadro no palco da chamada (`"palco"`, `"camera"`), ou volta à grade (`null`). */
function destacarQuadro(qual) {
  destaque = qual === "palco" || qual === "camera" ? qual : null;
  aplicarFocoDaTela();
}

/**
 * Se esta casca não tem o palco da chamada (a do celular: lá a tela já tem a
 * largura toda). Quem diz é a folha (`palco-da-chamada.css`, pela variável
 * `--palco-da-chamada`), e não a marca da casca: o desktop não a lê (o guarda
 * G3, `tests/celular.rs`).
 */
function naCascaDoCelular() {
  const grade = $("chamada-grade");
  return !grade || getComputedStyle(grade).getPropertyValue("--palco-da-chamada").trim() !== "1";
}

/**
 * Escreve o destaque na grade e nos botões, só quando muda (a chamada
 * redesenha duas vezes por segundo, e a tela parada não muda o DOM —
 * `base.js`).
 */
function aplicarFocoDaTela() {
  const palco = $("palco");
  const grade = $("chamada-grade");
  const botao = $("palco-foco");
  if (!palco || !grade) return;
  const comImagem = !palco.hidden && palco.dataset.transmitindo === "sim";
  const camera = $("quadro-minha-camera");
  const comCamera = Boolean(camera) && !camera.hidden;
  if ((destaque === "palco" && !comImagem) || (destaque === "camera" && !comCamera)) destaque = null;
  focoNaTela = destaque === "palco";
  const foco = destaque === "palco" ? "tela" : destaque;
  if (foco) porODado(grade, "foco", foco);
  else if ("foco" in grade.dataset) delete grade.dataset.foco;
  // O destacado da câmera é o cartão que a leva (ou o quadro dela, solto).
  const daCamera = camera ? camera.closest(".chamada-cartao") ?? camera : null;
  const alvo = destaque === "palco" ? $("palco-quadro") : destaque === "camera" ? daCamera : null;
  for (const no of grade.children) {
    if (no === alvo) porODado(no, "destacado", "sim");
    else if ("destacado" in no.dataset) delete no.dataset.destacado;
  }
  const F = FRASES_DA_TELA_NA_GRADE;
  if (botao) {
    const ehCamera = palco.dataset.tipo === "camera";
    porOEscondido(botao, !comImagem);
    porOTexto(botao, focoNaTela ? F.verTodos : ehCamera ? F.verCamera : F.ver);
    porOTitulo(botao, focoNaTela ? F.dicaDeVerTodos : F.dicaDeVer);
    porOAtributo(botao, "aria-pressed", focoNaTela ? "true" : "false");
  }
  const botaoDaCamera = $("quadro-minha-camera-foco");
  if (botaoDaCamera) {
    const ligado = destaque === "camera";
    porOTexto(botaoDaCamera, ligado ? F.verTodos : F.verCamera);
    porOTitulo(botaoDaCamera, ligado ? F.dicaDeVerTodos : F.dicaDeVer);
    porOAtributo(botaoDaCamera, "aria-pressed", ligado ? "true" : "false");
  }
  arrumarAGrade();
}

/** O quadro do palco acompanha o palco: some com ele, e leva o foco junto. */
function desenharOQuadroDaTela(palco) {
  const quadro = $("palco-quadro");
  if (quadro) porOEscondido(quadro, palco.hidden);
  aplicarFocoDaTela();
}

// ------------------------------------------------ o arranjo da grade

/** A proporção de todo quadro da grade: a de uma tela, e a de uma câmera deitada. */
const PROPORCAO_DO_QUADRO = 16 / 9;

/**
 * **A grade usa o espaço da chamada** (relato do dono em 05/12/2026: os
 * cartões ficavam pequenos no canto, com a área inteira vazia embaixo).
 *
 * Sem tamanho fixo: para a quantidade de quadros e o espaço que a coluna do
 * meio tem agora, escolhe o número de colunas que deixa cada quadro maior,
 * sempre em 16:9 — um quadro sozinho ocupa a área; nove viram três por três.
 * Com um quadro no palco, ele fica com a altura toda e os outros descem para a
 * faixa ao lado, em trilhas do tamanho exato deles (sem esticar os vãos).
 *
 * Só no computador, e fora da ligação pessoal: o celular e a ligação têm o
 * arranjo deles (`celular-sessao.css`, `camada-sala.css`). O que este cálculo
 * decide são variáveis (`--colunas`, `--largura-do-quadro`…); quem desenha é
 * `palco-da-chamada.css`.
 */
function arrumarAGrade() {
  const grade = $("chamada-grade");
  if (!grade) return;
  const vista = $("vista-chamada");
  // No painel da sala do Ramal (2.0.7, marco 4) o desenho é o do protótipo,
  // palco e fila de nomes (`ramal.css`, seção 27), sem conta de grade.
  const noPainelDoRamal = Boolean(vista?.parentElement?.classList.contains("ramal-sala"));
  const fora = naCascaDoCelular() || naVistaPessoal() || !vista || vista.hidden || noPainelDoRamal;
  if (fora) {
    if ("arranjo" in grade.dataset) delete grade.dataset.arranjo;
    return;
  }
  const estilo = getComputedStyle(grade);
  const px = (valor) => parseFloat(valor) || 0;
  const largura = grade.clientWidth - px(estilo.paddingLeft) - px(estilo.paddingRight);
  const altura = grade.clientHeight - px(estilo.paddingTop) - px(estilo.paddingBottom);
  if (largura <= 0 || altura <= 0) return;
  const vaoColuna = px(estilo.columnGap);
  const vaoLinha = px(estilo.rowGap);
  const quadros = [...grade.children].filter((no) => !no.hidden);
  const por = (nome, valor) => {
    if (grade.style.getPropertyValue(nome) !== valor) grade.style.setProperty(nome, valor);
  };

  const destacado = quadros.find((no) => no.dataset.destacado === "sim");
  if (destacado) {
    arrumarOPalco(grade, destacado, quadros.length - 1, largura, alturaLivreDaGrade(grade, altura), vaoColuna, vaoLinha, por);
    return;
  }

  // A grade fica com a altura toda da coluna: a margem que os controles têm
  // agora é a deles, sem sobra (a conta do palco desconta só a sobra).
  margemDosControlesNaGrade = margemDeCimaDosControles();
  porODado(grade, "arranjo", "grade");
  const n = Math.max(1, quadros.length);
  let melhor = { colunas: 1, largura: 0 };
  for (let colunas = 1; colunas <= n; colunas += 1) {
    const linhas = Math.ceil(n / colunas);
    const pelaLargura = (largura - vaoColuna * (colunas - 1)) / colunas;
    const pelaAltura = ((altura - vaoLinha * (linhas - 1)) / linhas) * PROPORCAO_DO_QUADRO;
    const cabe = Math.min(pelaLargura, pelaAltura);
    if (cabe > melhor.largura) melhor = { colunas, largura: cabe };
  }
  // Numa janela baixa demais o quadro não encolhe até sumir: fica com o
  // tamanho de um cartão legível (um quinto da largura, no mínimo), e a grade
  // rola.
  const piso = Math.min(largura, Math.max(160, largura / 5));
  const final = Math.floor(Math.max(melhor.largura, piso));
  const colunas = melhor.largura >= piso ? melhor.colunas
    : Math.max(1, Math.floor((largura + vaoColuna) / (final + vaoColuna)));
  // As contagens, e não o tamanho: o quadro mede o espaço que a grade tem
  // agora (`palco-da-chamada.css`, em unidades do contêiner), e uma janela que
  // mudou antes de este cálculo rodar de novo não deixa quadros com as medidas
  // da janela anterior — no máximo, um número de colunas que não é o melhor.
  const linhas = Math.ceil(n / colunas);
  por("--colunas", String(colunas));
  por("--linhas", String(linhas));
  por("--vao-coluna", `${vaoColuna}px`);
  por("--vao-linha", `${vaoLinha}px`);
  por("--largura-do-quadro", `${final}px`);
  const alturaDosQuadros = linhas * (final / PROPORCAO_DO_QUADRO) + vaoLinha * (linhas - 1);
  if (alturaDosQuadros > altura + 1) porODado(grade, "transborda", "sim");
  else if ("transborda" in grade.dataset) delete grade.dataset.transborda;
}

/**
 * A margem de cima da bandeja de controles (`margin: auto … 16px`): ela come a
 * sobra da coluna quando a grade não a ocupa inteira.
 */
function margemDeCimaDosControles() {
  const controles = $("chamada-controles");
  return controles ? parseFloat(getComputedStyle(controles).marginTop) || 0 : 0;
}

/** A margem que a bandeja tinha com a grade ocupando a coluna inteira. */
let margemDosControlesNaGrade = 0;

/**
 * **A altura que a grade pode ter**, e não a que ela tem: com um quadro no
 * palco a grade fica do tamanho dele (`--altura-da-grade`), e a sobra da
 * coluna vai para as margens automáticas (a dela, em cima e embaixo, e a de
 * cima da bandeja). Somá-las devolve o espaço livre; sem isso, a grade que
 * encolheu nunca voltaria a crescer quando a janela cresce.
 */
function alturaLivreDaGrade(grade, altura) {
  if (!(grade.dataset.arranjo ?? "").startsWith("palco")) {
    margemDosControlesNaGrade = margemDeCimaDosControles();
    return altura;
  }
  const estilo = getComputedStyle(grade);
  const sobra = (parseFloat(estilo.marginTop) || 0) + (parseFloat(estilo.marginBottom) || 0)
    + Math.max(0, margemDeCimaDosControles() - margemDosControlesNaGrade);
  return altura + sobra;
}

/** O maior retângulo com a proporção `p` que cabe em `largura` × `altura`. */
function caberNaProporcao(largura, altura, p) {
  if (largura <= 0 || altura <= 0) return { largura: 0, altura: 0 };
  return largura / altura > p
    ? { largura: altura * p, altura }
    : { largura, altura: largura / p };
}

/**
 * **O palco com o máximo do espaço livre** (pedidos do coordenador em
 * 05/12/2026: nada de faixas vazias em cima e embaixo; a faixa não fica mais
 * alta que o palco). O destacado toma a proporção do vídeo e cresce até
 * encostar na largura ou na altura livre; os outros vão para uma faixa — ao
 * lado ou embaixo, a que deixar o palco maior. Ao lado, a faixa tem a altura
 * do palco e rola quando não cabe; embaixo, uma fileira só, com o nome
 * inteiro em cada cartão (senão, fica ao lado). A grade fica do tamanho do
 * que mostra, centrada na coluna.
 */
function arrumarOPalco(grade, destacado, naFileira, largura, altura, vaoColuna, vaoLinha, por) {
  const proporcao = proporcaoDoDestacado(destacado);
  // Larga o bastante para «Cria de GRU (você)» caber inteiro num cartão
  // da faixa (o nome só corta, com reticências, quando não cabe mesmo).
  const ladoDaFileira = Math.round(Math.min(Math.max(largura * 0.22, 180), 280));
  const aoLado = naFileira > 0
    ? caberNaProporcao(largura - ladoDaFileira - vaoColuna, altura, proporcao)
    : caberNaProporcao(largura, altura, proporcao);
  let arranjo = naFileira > 0 ? "palco" : "palco-sozinho";
  let palco = aoLado;
  let fileira = { largura: ladoDaFileira, altura: ladoDaFileira / PROPORCAO_DO_QUADRO };
  if (naFileira > 0) {
    const embaixoLargura = Math.min(280, (largura - vaoColuna * (naFileira - 1)) / naFileira);
    if (embaixoLargura >= MENOR_CARTAO_DA_FILEIRA) {
      const embaixoAltura = embaixoLargura / PROPORCAO_DO_QUADRO;
      const embaixo = caberNaProporcao(largura, altura - embaixoAltura - vaoLinha, proporcao);
      if (embaixo.largura * embaixo.altura > aoLado.largura * aoLado.altura * 1.02) {
        arranjo = "palco-embaixo";
        palco = embaixo;
        fileira = { largura: embaixoLargura, altura: embaixoAltura };
      }
    }
  }
  porODado(grade, "arranjo", arranjo);
  const alturaDoPalco = Math.floor(palco.altura);
  const alturaDaFileira = Math.round(fileira.altura);
  por("--largura-da-fileira", `${Math.floor(fileira.largura)}px`);
  por("--altura-na-fileira", `${alturaDaFileira}px`);
  por("--na-fileira", String(Math.max(1, naFileira)));
  por("--largura-do-palco", `${Math.floor(palco.largura)}px`);
  por("--altura-do-palco", `${alturaDoPalco}px`);
  const estilo = getComputedStyle(grade);
  const enchimento = (parseFloat(estilo.paddingTop) || 0) + (parseFloat(estilo.paddingBottom) || 0);
  const conteudo = arranjo === "palco-embaixo" ? alturaDoPalco + vaoLinha + alturaDaFileira : alturaDoPalco;
  por("--altura-da-grade", `${Math.ceil(conteudo + enchimento)}px`);
}

/** O cartão mais estreito da fileira de baixo: menos que isso, o nome corta. */
const MENOR_CARTAO_DA_FILEIRA = 150;

/**
 * A proporção do que está no palco: a do quadro decodificado (o canvas tem o
 * tamanho do vídeo, `palco-imagem.js`) ou a da própria câmera; 16:9 enquanto
 * o primeiro quadro não chega.
 */
function proporcaoDoDestacado(destacado) {
  const imagem = destacado.id === "palco-quadro" ? $("palco-imagem") : destacado.querySelector("#camera-previa");
  const largura = imagem ? imagem.videoWidth ?? imagem.width : 0;
  const altura = imagem ? imagem.videoHeight ?? imagem.height : 0;
  return largura > 0 && altura > 0 ? largura / altura : PROPORCAO_DO_QUADRO;
}

// A coluna do meio muda de tamanho com a janela, com o painel de pessoas e com
// a bandeja de baixo: a grade se refaz com ela. Mudar as variáveis não muda o
// tamanho da própria grade (quem o decide é a coluna), e o observador não volta.
if (typeof ResizeObserver === "function" && $("vista-chamada")) {
  // Observa a coluna, e não a grade: com um quadro no palco a grade muda a
  // própria altura, e refazer na notificação da própria grade dá o laço que o
  // WebKit acusa («ResizeObserver loop completed with undelivered
  // notifications»). A coluna só muda com a janela e com os painéis; o resto
  // (a bandeja que cresce, a faixa de aviso) o desenho da chamada refaz, duas
  // vezes por segundo.
  new ResizeObserver(() => arrumarAGrade()).observe($("vista-chamada"));
}
// E a janela que muda de tamanho refaz já no evento dela, que vem antes das
// notificações do observador: no WebKit, quem lia a grade logo depois de a
// janela mudar ainda a via com as medidas da janela anterior.
window.addEventListener("resize", () => arrumarAGrade());
// E a câmera que muda de tamanho (gira, troca de aparelho) muda o palco.
for (const evento of ["loadedmetadata", "resize"]) {
  $("camera-previa")?.addEventListener(evento, () => arrumarAGrade());
}

/** As transmissões que moram num selo do cartão de quem transmite, pelo id da pessoa. */
const transmissoesNosCartoes = new Map();

/**
 * O selo «Ao vivo · assistir» no cartão de quem transmite e ninguém assiste
 * aqui: clicar troca a imagem do palco para essa transmissão e a destaca, como
 * o clique no quadro de uma tela. Sem transmissão, o selo sai.
 */
function pintarSeloDaTransmissao(cartao, pessoa, transmissao) {
  let selo = cartao.querySelector(":scope > .chamada-cartao-selo");
  if (!transmissao) {
    if (selo) selo.remove();
    return;
  }
  if (!selo) {
    selo = elemento("button", "chamada-cartao-selo");
    selo.type = "button";
    selo.addEventListener("click", () => {
      const tela = Number(selo.dataset.tela);
      if (!naCascaDoCelular()) destacarQuadro("palco");
      trocarDeTransmissao(tela).catch((falha) => console.warn("trocar de transmissão:", falha));
    });
    cartao.append(selo);
  }
  porODado(selo, "tela", String(transmissao.tela));
  const F = FRASES_DA_TELA_NA_GRADE;
  const quem = apelidoApresentado(pessoa.id, pessoa.nickname);
  const palavras = palavrasDaTransmissao(transmissao.tela);
  porOTexto(selo, tipoDaTransmissao(transmissao.tela) === "camera" ? F.seloCamera : F.seloAoVivo);
  porOTitulo(selo, palavras.ver(quem));
  porOAtributo(selo, "aria-label", `${selo.textContent}. ${palavras.ver(quem)}`);
}

/**
 * **As transmissões que não estão no palco**, para a grade oferecer cada uma.
 *
 * É `telasForaDaImagem` (`palco-imagem.js`), com uma diferença no computador
 * quando ninguém escolheu nada nesta janela (`telaQuerida` sem valor): quem
 * diz o que está no palco é o retrato do núcleo (`snapshot.tela`, a mesma
 * transmissão que o rótulo do palco nomeia), e não a última abertura que
 * chegou. Sem isso, a abertura de outra transmissão (a câmera de alguém) que
 * chegava enquanto o retrato ainda dizia a tela de outra pessoa tirava o selo
 * do cartão: o palco dizia «Tela de bruna», a pílula dizia «Câmera ligada», e
 * não havia como pôr a câmera no palco (revisão da Hild, 2.0.7, marco 5). A
 * troca continua a do núcleo (`trocarDeTransmissao`).
 */
function telasForaDoPalco(snapshot) {
  if (typeof telasForaDaImagem !== "function") return [];
  const nadaEscolhido = typeof telaQuerida === "undefined" || telaQuerida === undefined;
  const doRetrato = snapshot?.tela && !snapshot.tela.e_minha ? snapshot.tela.tela : null;
  if (!nadaEscolhido || doRetrato === null || naCascaDoCelular()) return telasForaDaImagem(snapshot);
  const lista = Array.isArray(snapshot?.transmissoes) ? snapshot.transmissoes : [];
  return lista.filter((transmissao) => !transmissao.e_minha && transmissao.tela !== doRetrato);
}

/** Os quadros das outras telas, por número da transmissão: repintados, e não refeitos. */
const quadrosDasOutrasTelas = new Map();

/**
 * **As telas da grade**: o palco primeiro, e depois um quadro por transmissão
 * da sala que não está na imagem agora.
 *
 * Uma pessoa assiste a **uma** transmissão por vez (`palco-imagem.js`: uma
 * cópia na descida, um decodificador), e isso não muda aqui — é só interface.
 * O protótipo mostra cada tela como um quadro; a que não está na imagem vira um
 * quadro com o rótulo e o VER TELA, que troca a imagem para ela, como a
 * fileira de escolha do palco já fazia. Quem escolheu não ver nenhuma
 * (`telasForaDaImagem` devolve vazio) continua escolhendo pela fileira do
 * próprio palco, onde mora o PARAR DE VER.
 */
function quadrosDasTelas(snapshot, voice_room) {
  const palco = $("palco-quadro");
  const fora = telasForaDoPalco(snapshot);
  const F = FRASES_DA_TELA_NA_GRADE;
  const vistos = new Set();
  // **Só a tela é um quadro a mais** (um cartão por pessoa): a transmissão de
  // alguém da sala cujo tipo ainda não chegou — ele vem com a abertura, que só
  // quem assiste recebe — ou que é a câmera dele vira um selo no cartão da
  // pessoa (`pintarSeloDaTransmissao`), e não um quadro vazio ao lado dele.
  // No celular, onde não há palco, todas seguem quadros.
  transmissoesNosCartoes.clear();
  const separadas = fora.filter((transmissao) => {
    const tipo = tipoDaTransmissao(transmissao.tela);
    const daSala = voice_room?.people.some((pessoa) => pessoa.id === transmissao.de);
    if (naCascaDoCelular() || !daSala || tipo === "monitor" || tipo === "window") return true;
    transmissoesNosCartoes.set(transmissao.de, transmissao);
    return false;
  });
  const outras = separadas.map((transmissao) => {
    const chave = String(transmissao.tela);
    vistos.add(chave);
    let quadro = quadrosDasOutrasTelas.get(chave);
    if (!quadro) {
      quadro = elemento("li", "chamada-quadro-tela chamada-quadro-outra");
      quadro.dataset.tela = chave;
      const botao = elemento("button", "chamada-quadro-outra-ver");
      botao.type = "button";
      botao.append(elemento("span", "chamada-quadro-rotulo"), " ", elemento("span", "chamada-quadro-acao"));
      // **Clicar põe no palco** (pedido do dono em 05/12/2026): troca a imagem
      // para esta transmissão e a destaca, como o clique num quadro do
      // Discord. No celular não há palco: só a troca.
      botao.addEventListener("click", () => {
        if (!naCascaDoCelular()) destacarQuadro("palco");
        trocarDeTransmissao(transmissao.tela).catch((falha) => console.warn("trocar de transmissão:", falha));
      });
      quadro.append(botao);
      quadrosDasOutrasTelas.set(chave, quadro);
    }
    const pessoa = voice_room?.people.find((uma) => uma.id === transmissao.de);
    const quem = pessoa
      ? apelidoApresentado(pessoa.id, pessoa.nickname)
      : typeof nomeDeQuem === "function" ? nomeDeQuem(snapshot, transmissao.de) : "—";
    const palavras = palavrasDaTransmissao(transmissao.tela);
    const rotulo = palavras.deQuem(quem);
    const botao = quadro.firstChild;
    porOTexto(botao.firstChild, rotulo);
    porOTexto(botao.lastChild, F.verOutra);
    porOTitulo(botao, palavras.ver(quem));
    porOAtributo(botao, "aria-label", `${F.nomeDaOutra(rotulo + " " + F.verOutra)}. ${palavras.ver(quem)}`);
    return quadro;
  });
  for (const chave of [...quadrosDasOutrasTelas.keys()]) {
    if (!vistos.has(chave)) quadrosDasOutrasTelas.delete(chave);
  }
  // A própria câmera não é uma tela: ela é o vídeo do cartão de quem a ligou
  // (`desenharCartoes`).
  return [palco, ...outras].filter(Boolean);
}

/**
 * **A própria câmera fora de um cartão**: um quadro dela, logo depois do palco.
 * É o caso da casca do celular (lá a câmera continua sendo um quadro próprio) e
 * o de quando ainda não há cartão de quem usa. O quadro nunca sai do documento:
 * `camera.js` e `palco-imagem.js` o acham pelo id.
 */
function cameraSolta(camera) {
  if (!camera) return [];
  porOAtributo(camera, "role", "listitem");
  return [camera];
}

/**
 * Quem tem a câmera no palco agora (o id), quando é a câmera de outra pessoa:
 * o palco é o cartão dela enquanto isso, e o cartão da grade sai de cena.
 */
function rostoNoPalco(snapshot) {
  const tela = snapshot?.tela;
  if (!tela || tela.e_minha || naCascaDoCelular()) return null;
  return tipoDaTransmissao(tela.tela) === "camera" ? tela.de : null;
}

/**
 * **A própria transmissão, quando é ela que está no palco.**
 *
 * Quem transmite não assiste a si mesmo pelo servidor: o retrato dele tem
 * `tela: null` e `minha_transmissao` preenchida, e a imagem que ele vê é o
 * espelho local, que abre pelo mesmo `ScreenOpened` de qualquer transmissão.
 * O palco lia só `tela`, e por isso dizia «SEM COMPARTILHAMENTO» em cima da
 * própria imagem, escondia o TELA CHEIA e mandava o cinema sair no redesenho
 * seguinte: o duplo clique entrava e saía sozinho (relato do dono na 1.0.0,
 * `bancada/tela-cheia-da-propria-transmissao.cjs`).
 *
 * Só quando o espelho está de fato aberto (`telaEmCurso`, de `palco-imagem.js`):
 * a câmera desta janela não passa pelo decodificador, e uma tela anunciada
 * cujo espelho ainda não abriu não tem imagem a mostrar.
 */
function espelhoNoPalco(snapshot) {
  const minha = snapshot.minha_transmissao;
  if (!minha || typeof telaEmCurso === "undefined" || telaEmCurso !== minha.tela) return null;
  return { ...minha, e_minha: true };
}

/**
 * A barra compacta do palco: o som desta transmissão, e parar de assistir.
 *
 * # O que saiu daqui, e por quê
 *
 * `desenharNumerosDoPalco` escrevia três caixas — resolução, quadros, banda —
 * com o que está saindo ao lado do que foi pedido. **A coluna da esquerda nunca
 * teve número**: `medida` chegava `false` em toda transmissão, porque nada nesta
 * ponte alcança o codificador de quem transmite nem a recepção de quem assiste.
 * As três diziam «ainda não há medida desta transmissão», para sempre, numa área
 * própria sobre o vídeo. R20 da revisão da v15, e a decisão é a dela: tirar o
 * espaço vazio enquanto não há medição.
 *
 * O que fica é o que se sabe e o que se controla.
 */
function desenharControlesDoPalco(tela) {
  const controles = $("palco-controles");
  if (!controles) return;
  // Quem transmite não assiste a si mesmo pelo servidor: não há som chegando
  // para silenciar nem assinatura para largar. A barra some, e o palco vira só
  // o espelho do que está saindo.
  controles.hidden = Boolean(tela.e_minha);
}

/**
 * O volume e o mudo desta transmissão, lidos do Rust.
 *
 * Lidos e não guardados aqui: a escolha vive do lado que sobrevive à janela, e
 * duas cópias da mesma escolha são duas cópias que discordam depois de uma
 * recarga. Ver o ADR 0054.
 */
async function desenharSomDoPalco() {
  const mudo = $("palco-mudo");
  const volume = $("palco-volume");
  if (!mudo || !volume) return;
  let som = null;
  try {
    som = await invoke("som_da_tela");
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("som da tela:", falha);
  }
  if (!som) return;
  mudo.setAttribute("aria-pressed", som.calada ? "true" : "false");
  mudo.textContent = som.calada ? "Ouvir" : "Silenciar";
  mudo.title = som.calada
    ? "Voltar a ouvir o som desta tela. As vozes continuam como estão."
    : "Silenciar só o som desta tela. Você continua ouvindo as pessoas.";
  // O controle só é reescrito quando não está sendo arrastado: escrever nele a
  // cada volta de telemetria tiraria o polegar do dedo de quem o move.
  if (document.activeElement !== volume) {
    volume.value = String(Math.round(som.volume * 100));
  }
}

/** `6 pessoas assistindo`, e as duas contagens que não pluralizam assim. */
function assistindo(quantos) {
  if (quantos === 0) return "ninguém assistindo";
  if (quantos === 1) return "1 pessoa assistindo";
  return `${quantos} pessoas assistindo`;
}

/** A barra de cima: o nome da sala, o enlace e o relógio da sessão. */
function desenharBarraDaChamada(snapshot, voice_room) {
  // `SALA DE VOZ · CASA`, como o canvas 0.19: o rótulo acima do nome diz de que
  // servidor é a sala. O nome vem do mesmo `snapshot.server` do cabeçalho.
  const placa = document.querySelector("#vista-chamada .chamada-placa");
  if (placa) {
    // O servidor acima do nome da sala, como no protótipo aprovado da 2.0
    // (o ícone de alto-falante, no computador, diz que é sala de voz). Na
    // chamada do servidor ela não aparece desde a 2.0.2, como no canal de
    // texto: o alto da coluna de canais já diz o servidor (`fidelidade-2.css`
    // e `celular-sessao.css`). Fica escrita para a ligação pessoal.
    const fraseDaPlaca = snapshot?.server || "Sala de voz";
    if (placa.textContent !== fraseDaPlaca) placa.textContent = fraseDaPlaca;
  }
  const nome = $("chamada-nome");
  if (voice_room) {
    medido(nome, voice_room.name);
  } else {
    naoMedido(nome, snapshot ? "Fora das salas de voz" : "Desconectado");
  }

  const caixa = $("chamada-enlace");
  const palavra = $("chamada-conexao");
  if (!snapshot) {
    caixa.dataset.enlace = "nenhum";
    porOTexto(palavra, "Desconectado");
  } else {
    // `link` chega decidido: `"Online"` ou a bateria interna com os segundos
    // que restam. Quem conta os cinco minutos é a camada da bateria, sobre a
    // tela de operação; aqui só se diz em qual dos dois estados o enlace está.
    const naBateria = snapshot.link && snapshot.link !== "Online";
    caixa.dataset.enlace = naBateria ? "bateria" : "no-ar";
    porOTexto(palavra, naBateria ? "Conexão perdida" : "Conectado");
  }
  desenharPorOnde(snapshot);
  desenharANuvemDeQuemHospeda(snapshot);

  const situacao = $("chamada-situacao");
  if (situacao) {
    const S = FRASES_DA_SITUACAO_DA_CHAMADA;
    const pessoas = voice_room?.people ?? [];
    const falando = pessoas
      .filter((pessoa) => pessoa.speaking && !pessoa.muted)
      .map((pessoa) => apelidoApresentado(pessoa.id, pessoa.nickname));
    const frase = pessoas.length === 0 ? "" : [S.quantos(pessoas.length), ...(falando.length ? [S.falando(falando)] : [])].join(" · ");
    if (situacao.textContent !== frase) situacao.textContent = frase;
  }
  if (caixa.getAttribute("aria-controls") !== "telemetria" && detalhesNoEnlace()) {
    // O estado do enlace abre os detalhes técnicos (`alternarDetalhesTecnicos`),
    // onde a folha diz que eles existem.
    caixa.setAttribute("role", "button");
    caixa.tabIndex = 0;
    caixa.setAttribute("aria-controls", "telemetria");
    caixa.setAttribute("aria-expanded", $("telemetria")?.hasAttribute("data-aberta") ? "true" : "false");
    caixa.title = FRASES_DA_SITUACAO_DA_CHAMADA.detalhes;
  }

  // `duracao` no comp é o tempo de chamada. O protocolo não carrega quando a
  // pessoa entrou na sala, e um cronômetro que começasse a contar ao abrir esta
  // tela diria que ela entrou agora — que é pior que não dizer nada. O que existe é
  // o relógio local desde o primeiro quadro da sessão, e é o mesmo valor que a
  // tela de operação mostra como `UPTIME`: lido do mesmo lugar, os dois nunca
  // discordam. O rótulo na marcação diz `EM SESSÃO` justamente porque é isto
  // que ele está contando.
  const tempo = $("chamada-duracao");
  if (!tempo) return;
  if (comecoDaSessao === null) {
    naoMedido(tempo, "Carregando a imagem…");
  } else {
    medido(tempo, duracao(comecoDaSessao));
  }
}

// REDE-RELAY-INICIO — por onde a ligação anda (alcance, onda 4, parte C). Só
// diz, a partir do retrato; não oferece nem configura relay nenhum.

/**
 * **«Pela ponte de Maria», «pelo seu relay», «pelo relay de quem hospeda»**,
 * discreto, dentro do estado da ligação, ao lado de CONEXÃO NO AR.
 *
 * Quem decide é o núcleo (`relay_do_caminho` no retrato); o texto é de
 * `frases.js`. **Direto não diz nada**, como o caminho no rodapé: inventar um
 * «DIRETO» apagaria a distinção que importa. Na bateria também não: o caminho
 * de antes caiu, e o da volta ainda não existe.
 *
 * Só reescreve quando muda: a tela redesenha duas vezes por segundo.
 */
function desenharPorOnde(snapshot) {
  const alvo = $("chamada-por-onde");
  if (!alvo) return;
  const naBateria = Boolean(snapshot?.link) && snapshot.link !== "Online";
  // Pela nuvem (NUVEM-CHAMADA), a voz e a tela não andam por este caminho:
  // a frase é a da nuvem.
  const frase =
    !snapshot || naBateria
      ? ""
      : fraseDaNuvemNaChamada(snapshot) || fraseDoRelayDoCaminho(snapshot.relay_do_caminho, snapshot.server);
  if (alvo.textContent !== frase) alvo.textContent = frase;
  if (alvo.hidden !== !frase) alvo.hidden = !frase;
}
// REDE-RELAY-FIM

// NUVEM-CHAMADA-INICIO — a linha de quem hospeda (N6, ADR 0075).

/** O que a linha mostrou da última vez, e quando perguntou ao Rust. */
const nuvemDeQuemHospeda = { pelaNuvem: null, perguntouEm: 0, pedindo: false };

/** De quanto em quanto a linha relê o estado da nuvem (a cota muda devagar). */
const RELEITURA_DA_NUVEM_MS = 15_000;

/**
 * **A linha do servidor, só para quem hospeda a ligação**: «a voz e a tela
 * deste servidor saem pela nuvem» ou «a cota da nuvem acabou: saindo do seu
 * PC». Pergunta ao Rust quando o `pela_nuvem` muda e a cada
 * `RELEITURA_DA_NUVEM_MS`, e não a cada retrato: a tela redesenha duas vezes
 * por segundo. No navegador, que não hospeda, a ponte recusa `onde_estou`, e
 * a linha fica escondida.
 */
function desenharANuvemDeQuemHospeda(snapshot) {
  const alvo = $("chamada-nuvem-do-servidor");
  if (!alvo || nuvemDeQuemHospeda.pedindo) return;
  const pelaNuvem = snapshot?.pela_nuvem === true;
  const agora = Date.now();
  if (pelaNuvem === nuvemDeQuemHospeda.pelaNuvem && agora - nuvemDeQuemHospeda.perguntouEm < RELEITURA_DA_NUVEM_MS) {
    return;
  }
  nuvemDeQuemHospeda.pelaNuvem = pelaNuvem;
  nuvemDeQuemHospeda.perguntouEm = agora;
  nuvemDeQuemHospeda.pedindo = true;
  (async () => {
    let linha = "";
    if (snapshot && (await invoke("onde_estou").catch(() => null)) === "Guardado") {
      const estado = await invoke("nuvem_cloudflare").catch(() => null);
      linha = linhaDaNuvemDeQuemHospeda(pelaNuvem, estado);
    }
    if (alvo.textContent !== linha) alvo.textContent = linha;
    if (alvo.hidden !== !linha) alvo.hidden = !linha;
  })()
    .catch((falha) => console.warn("a linha da nuvem:", falha))
    .finally(() => {
      nuvemDeQuemHospeda.pedindo = false;
    });
}
// NUVEM-CHAMADA-FIM

/**
 * Um cartão por pessoa, ou a frase do vazio.
 *
 * Os cartões são **repintados**, e não refeitos, quando já existem. Não é
 * economia: esta tela redesenha duas vezes por segundo e o cartão agora tem
 * botões dentro. Refazer os nós a cada volta tiraria o foco de quem navega por
 * teclado a cada meio segundo, e um clique que atravessasse a troca sumiria sem
 * erro nenhum — o `mouseup` cairia num nó que não é mais o do `mousedown`.
 */
function desenharCartoes(snapshot, voice_room) {
  const grade = $("chamada-grade");
  // As telas vêm primeiro, como no protótipo: o palco e as outras da sala.
  const telas = quadrosDasTelas(snapshot, voice_room);
  const camera = $("quadro-minha-camera");

  if (!voice_room || voice_room.people.length === 0) {
    const frase = !snapshot
      ? "Desconectado"
      : voice_room
        ? "Esta sala está vazia"
        : "Você não está em nenhuma sala";
    let vazio = [...grade.children].find((no) => no.classList.contains("chamada-vazio"));
    if (!vazio || vazio.textContent !== frase) vazio = elemento("li", "chamada-vazio", frase);
    repovoar(grade, [...telas, ...cameraSolta(camera), vazio]);
    return;
  }

  const existentes = new Map();
  for (const cartao of grade.children) {
    if (cartao.dataset.pessoa) existentes.set(cartao.dataset.pessoa, cartao);
  }

  // As barras de cada pessoa, decididas no núcleo (`snapshot.qualidade`).
  // Sem elas (fora de sala, sozinho, ou uma casca cujo núcleo não as manda), o
  // cartão fica sem barras, e não com barras inventadas.
  const barras = new Map((snapshot?.qualidade?.pessoas ?? []).map((b) => [b.id, b]));
  // O que cada pessoa transmite, pelo tipo (`tipoDaTransmissao`, em
  // `camera.js`): «câmera ligada» não é «compartilhando a tela».
  const transmitindo = new Map(
    (Array.isArray(snapshot?.transmissoes) ? snapshot.transmissoes : [])
      .map((t) => [String(t.de), (t.e_minha && ehAMinhaCamera(t.tela)) ? "camera" : tipoDaTransmissao(t.tela) ?? "ao-vivo"]),
  );
  const rosto = rostoNoPalco(snapshot);
  const celular = naCascaDoCelular();
  let meu = null;
  const cartoes = voice_room.people.map((pessoa) => {
    const cartao = existentes.get(pessoa.nickname) ?? cartaoDoPersono(pessoa);
    pintarCartao(cartao, pessoa, barras.get(pessoa.id) ?? null, transmitindo.get(String(pessoa.id)) ?? null);
    // A câmera de outra pessoa no palco: o palco é o cartão dela.
    porOEscondido(cartao, rosto !== null && pessoa.id === rosto);
    pintarSeloDaTransmissao(cartao, pessoa, transmissoesNosCartoes.get(pessoa.id) ?? null);
    if (pessoa.is_self && !celular) meu = cartao;
    return cartao;
  });

  // **Um cartão por pessoa** (como no Discord; pedido do coordenador em
  // 05/12/2026: «você aparece duas vezes»): a própria câmera é o vídeo do
  // cartão de quem usa, e não um quadro ao lado dele. A tela compartilhada é
  // que é um quadro a mais.
  let soltas = [];
  if (camera && meu) {
    if (camera.parentElement !== meu) meu.prepend(camera);
    if (camera.hasAttribute("role")) camera.removeAttribute("role");
  } else {
    soltas = cameraSolta(camera);
  }
  for (const cartao of cartoes) {
    if (cartao === meu && camera && !camera.hidden) porODado(cartao, "video", "camera");
    else if ("video" in cartao.dataset) delete cartao.dataset.video;
  }

  repovoar(grade, [...telas.slice(0, 1), ...soltas, ...telas.slice(1), ...cartoes]);
  // Quantos quadros vão para a faixa quando a tela é ampliada: a grade do foco
  // tem uma linha por quadro da faixa e a última com o resto da altura, que é
  // onde a tela se estica (`tela-chamada.css`).
  const naFaixa = String(Math.max(1, telas.length - 1 + cartoes.length));
  if (grade.style.getPropertyValue("--quadros-na-faixa") !== naFaixa) grade.style.setProperty("--quadros-na-faixa", naFaixa);
  arrumarAGrade();
}

/**
 * O esqueleto de um cartão, sem valor nenhum dentro.
 *
 * Só a forma mora aqui; o que ela mostra é `pintarCartao`. A divisão é o que
 * permite repintar sem refazer, e é ela que mantém o foco e o clique de pé
 * entre dois quadros.
 *
 * **O cartão é simples** (0.19, pedido do dono: «tem que ficar bem simples o
 * card»): o fundo (a capa ou a cor do perfil), o retrato e o nome. Saíram as
 * pastilhas de estado, a barra de sinal e o controle de volume. O que cada uma
 * dizia continua dito, noutra forma: quem fala, pelo anel verde do cartão; o
 * mudo e o sem som, por um ícone no canto do retrato; as três coisas, por
 * extenso, no nome acessível do cartão; e o volume de cada pessoa, na ficha
 * dela — o cartão inteiro é o botão que a abre.
 */
function cartaoDoPersono(pessoa) {
  const cartao = elemento("li", "chamada-cartao");
  cartao.dataset.pessoa = pessoa.nickname;

  const abrir = elemento("button", "chamada-cartao-abrir");
  abrir.type = "button";
  abrir.setAttribute("aria-haspopup", "dialog");

  // O retrato leva o canto dos ícones de estado. As iniciais são decoração: o
  // nome está logo abaixo, e anunciá-las seria ler o nome duas vezes.
  const caixa = elemento("span", "chamada-avatar-caixa");
  const avatar = elemento("span", "chamada-avatar");
  avatar.setAttribute("aria-hidden", "true");
  // Os ícones são desenho; quem não os vê lê o estado no nome acessível.
  const estados = elemento("span", "chamada-avatar-estados");
  estados.setAttribute("aria-hidden", "true");
  caixa.append(avatar, estados);

  // **As barras da conexão** (o aviso de qualidade): três, duas ou uma, no
  // canto do cartão. Voltam ao cartão sem a régua de número que a 0.19 tirou:
  // é um desenho pequeno, que só muda de cor quando a ligação piora. Desenho;
  // a faixa em palavra vai no nome acessível do cartão.
  const sinal = elemento("span", "chamada-barras");
  sinal.setAttribute("aria-hidden", "true");
  sinal.append(elemento("i"), elemento("i"), elemento("i"));
  sinal.hidden = true;

  // O estado embaixo do nome (protótipo aprovado da 2.0: «falando»,
  // «compartilhando a tela», «microfone silenciado»), à vista só no computador.
  const estado = elemento("span", "chamada-cartao-estado");
  estado.setAttribute("aria-hidden", "true");
  abrir.append(sinal, caixa, " ", elemento("span", "chamada-cartao-nome"), " ", estado);
  cartao.append(abrir);
  return cartao;
}

/**
 * Os valores de um cartão, escritos por cima do esqueleto.
 *
 * A faixa do sinal e a decisão de qual é a banda continuam do core: esta
 * função já não as desenha, e uma casca que soubesse que 85 é nominal
 * discordaria do terminal no dia em que um dos dois fosse atualizado.
 */
function pintarCartao(cartao, pessoa, barras = null, transmite = null) {
  cartao.dataset.fala = pessoa.speaking ? "sim" : "nao";

  // As iniciais **e** o retrato: as primeiras são o que se vê de quem não pôs
  // imagem, e `vestirAvatar` as substitui quando há uma.
  const avatar = cartao.querySelector(".chamada-avatar");
  // Quem não tem nome não tem iniciais: «PS» de «Pessoa sem nome» seriam as
  // iniciais de um nome que ninguém escolheu.
  const apelidoDoAvatar = apelidoApresentado(pessoa.id, pessoa.nickname);
  const iniciais = apelidoDoAvatar === NOME_DE_QUEM_NAO_TEM_NOME ? "?" : iniciaisDoCartao(apelidoDoAvatar);
  vestirAvatar(avatar, pessoa.id, iniciais);
  // A moldura do efeito do perfil oficial em volta da foto (0.19, §5.2 e
  // §5.3): a animação é do produto (`perfis.css`) e para com o movimento
  // reduzido; sem perfil, ou com o avatar de outro MOD, nada.
  if (typeof vestirMolduraDoPerfil === "function") vestirMolduraDoPerfil(avatar, pessoa.id);
  // A capa da pessoa — de outro MOD ou do perfil oficial, pela precedência de
  // `aplicarCapa` (rascunho da API 6, §4; 0.19, §5.2). Quem fala vai à frente
  // na escolha das capas que animam.
  if (pessoa.speaking) anotarQuemFala(pessoa.id);
  vestirCapa(cartao, pessoa.id);

  // O nome exibido do perfil, quando há; o apelido segue no `title`. **O nome
  // inteiro, com o «(você)»**: ele quebra em duas linhas antes de cortar
  // (`tela-chamada.css`), e quem corta o nome do dono do cartão diz o nome de
  // outra pessoa.
  const exibido = typeof perfilOficial === "function" ? perfilOficial(pessoa.id)?.nome_exibido?.trim() : "";
  const apelidoDoCartao = apelidoApresentado(pessoa.id, pessoa.nickname);
  const nome = (exibido || apelidoDoCartao) + (pessoa.is_self ? " (você)" : "");
  const nomeDoCartao = cartao.querySelector(".chamada-cartao-nome");
  if (nomeDoCartao.textContent !== nome) nomeDoCartao.textContent = nome;
  const estadoDoCartao = cartao.querySelector(".chamada-cartao-estado");
  if (estadoDoCartao) {
    const S = FRASES_DA_SITUACAO_DA_CHAMADA;
    const frase = transmite === "camera" ? S.camera
      : transmite === "monitor" || transmite === "window" ? S.compartilhando
      : transmite ? S.aoVivo
      : pessoa.muted ? S.mudo
      : pessoa.speaking ? S.fala
      : pessoa.total_isolation ? S.semSom : "";
    if (estadoDoCartao.textContent !== frase) estadoDoCartao.textContent = frase;
  }

  // **O estado, em palavra, para quem não vê o anel nem os ícones**:
  // `specs/06-clientes-gui.md` proíbe informação que só a cor carregue, e quem
  // fala, quem calou o microfone e quem ficou sem som é informação. O nome
  // acessível do cartão diz os três — «Cria de GRU, falando» — e o `title`
  // diz o que o toque faz.
  const abrir = cartao.querySelector(".chamada-cartao-abrir");
  abrir.dataset.fichaPessoa = String(pessoa.id);
  const conexao = barras
    ? `, ${barras.instavel ? FRASES_DA_QUALIDADE.instavel : FRASES_DA_QUALIDADE.barras[barras.faixa] ?? ""}`
    : "";
  // Dizer primeiro o nome e o estado escritos. Quando há transmissão,
  // conservar também a informação do microfone e da escuta.
  const atual = estadoDoCartao?.textContent;
  const complemento = transmite ? ", " + estadoEmPalavras(pessoa)
    : pessoa.muted && pessoa.total_isolation ? ", " + FRASES_DA_SITUACAO_DA_CHAMADA.semSom : "";
  const situacao = atual ? " " + atual + complemento : ", " + estadoEmPalavras(pessoa);
  porOAtributo(abrir, "aria-label", nome + situacao + conexao);

  // As barras: a faixa que o núcleo decidiu, e a marca de instável, que é a
  // mesma pessoa que a frase do aviso pode nomear.
  const sinal = cartao.querySelector(".chamada-barras");
  if (sinal) {
    const faixa = barras?.faixa ?? "";
    if ((sinal.dataset.faixa ?? "") !== faixa) sinal.dataset.faixa = faixa;
    const instavel = barras?.instavel ? "sim" : "nao";
    if (sinal.dataset.instavel !== instavel) sinal.dataset.instavel = instavel;
    if (sinal.hidden !== !barras) sinal.hidden = !barras;
  }
  abrir.title = exibido ? `${apelidoDoCartao} · ver perfil` : `Ver o perfil de ${nome}`;

  // Mudo e sem som: o ícone cortado no canto do retrato, e só quando for o caso.
  const estados = cartao.querySelector(".chamada-avatar-estados");
  const faltas = [];
  if (pessoa.muted) faltas.push(["microfone", "mudo"]);
  if (pessoa.total_isolation) faltas.push(["fone", "sem som"]);
  const chave = faltas.map(([desenho]) => desenho).join();
  if (estados.dataset.chave !== chave) {
    estados.dataset.chave = chave;
    estados.replaceChildren(...faltas.map(([desenho, rotulo]) => {
      const icone = elemento("span", "chamada-estado-icone");
      icone.dataset.estado = desenho === "microfone" ? "mudo" : "surdo";
      icone.append(glifoComEstado(desenho, true, rotulo));
      return icone;
    }));
  }
  estados.hidden = faltas.length === 0;
}

/**
 * As iniciais de um apelido, para o avatar do cartão.
 *
 * `NUNES.S` vira `IS`, `Daniel` vira `MI`. Separado por ponto, espaço, traço ou
 * sublinhado, que é como um apelido se divide em partes neste produto.
 */
function iniciaisDoCartao(apelido) {
  const partes = apelido.split(/[\s._-]+/).filter((parte) => parte.length > 0);
  if (partes.length === 0) return "";
  if (partes.length === 1) return partes[0].slice(0, 2).toUpperCase();
  return (partes[0][0] + partes[1][0]).toUpperCase();
}

/**
 * O estado de uma pessoa, em palavras curtas, para o nome acessível do cartão.
 *
 * O mesmo fato que o anel verde (quem fala) e os ícones do retrato (mudo, sem
 * som) mostram, na língua de quem nunca os viu. O microfone vem antes porque
 * calar é o que impede alguém de ser ouvido; o isolamento entra na mesma frase
 * porque são dois fatos ao mesmo tempo e escolher um esconderia o outro.
 */
function estadoEmPalavras(pessoa) {
  const ouvido = pessoa.total_isolation ? "sem som" : null;
  if (pessoa.muted) return ouvido ? "microfone desligado, sem som" : "microfone desligado";
  if (pessoa.speaking) return ouvido ? "falando, sem som" : "falando";
  return ouvido ?? "ouvindo";
}

/* `desenharMonitor` saiu com a tela.
 *
 * Ela escrevia `QUEM FALA` numa coluna própria da chamada. A coluna de pessoas
 * — que a comp mantém à direita e que agora fica visível **junto** com a grade,
 * porque a grade deixou de tomar a janela — já marca quem está falando, por
 * pessoa e não numa lista à parte. */

// -------------------------------------------------------------------- eventos


/* `desenharEventosDaChamada` e `registrarEventoDaChamada` saíram com a tela.
 *
 * Elas mantinham um `EVENTOS` que dizia de si mesmo «desde que esta janela
 * abriu; não há registro anterior» — uma lista que nascia vazia toda vez e não
 * sobrevivia a um recarregar. A comp não a traz, e o que ela mostrava de útil
 * (as quedas, os avisos do núcleo) chega pela faixa de alerta, que é anunciada
 * e não precisa de uma tela aberta para ser vista. */

/* `desenharAcoesDaChamada` saiu na 0.9.0.
 *
 * Ela pintava `chamada-at`, `chamada-surdez`, `chamada-compartilhar` e
 * `chamada-ejetar` — microfone, isolamento, compartilhar e sair do servidor —
 * numa fileira própria da tela de chamada. A comp dissolve aquela tela e põe
 * microfone e isolamento no **operador**, que já os tinha; sair do servidor já
 * era o `+` da trilha, que confirma antes; e o compartilhar deu duas voltas —
 * a comp não o desenha em lugar nenhum. Parou primeiro na fileira do operador,
 * onde ficava na tela o tempo todo, inclusive fora de sala; foi para o cabeçalho
 * do palco, onde só existia com a grade aberta; e voltou ao operador
 * **condicionado à sala**, que é a forma que faltava — ver `desenharORodapeDoOperador`.
 *
 * Quatro botões que existiam em dois lugares viraram quatro em um. */

// ---------------------------------------------------------------- navegação

/**
 * Mostra a grade da sala **no lugar da conversa**.
 *
 * # O que mudou na 0.9.0, e por quê
 *
 * Isto era `abrirChamada`, e abria uma **tela**: `tela-sessao` sumia inteira e
 * `tela-chamada` tomava a janela, com barra, ações e registro próprios. A comp
 * dissolve aquela tela — a grade é uma das duas vistas da coluna do meio, e as
 * outras três colunas continuam onde estavam.
 *
 * O ganho não é de arrumação. Trocar de tela apagava a lista de canais, o
 * roster e a telemetria; quem entrava na chamada perdia de vista quem estava
 * em que sala, que é exatamente o que se quer saber ao entrar numa. E o
 * caminho de volta era um botão que existia só porque a ida tinha sido larga
 * demais.
 */
async function abrirChamada() {
  // **Amarrada à vista que a pediu**: a abertura é assíncrona, e uma troca de
  // sessão no meio dela (a época sobe a cada `ver_sessao`) não pode deixar a
  // grade desta sessão desenhada na vista da outra.
  const epoca = epocaDaVista;
  const sessao = vistaDaJanela.sessao;
  mostrarDestinoNativo();
  // Na ligação pessoal o chat (a conversa sobreposta) não se fecha por abrir a grade.
  if (!naVistaPessoal()) $("vista-conversa").hidden = $("tela-sessao")?.dataset?.ramalChamadaAoLado !== "sim";
  $("vista-ligacao-fora").hidden = true;
  $("vista-chamada").hidden = false;
  // Antes do desenho, porque é ela que decide se o botão de compartilhar
  // existe: desenhar primeiro e esconder depois é um botão que ninguém viu
  // chegar nem sair.
  await conferirPermissaoDeTela();
  if (epoca !== epocaDaVista || sessao !== vistaDaJanela.sessao) return;
  await atualizarChamada();
}

/** A vista pessoal (a ligação) está na tela? Quem escolhe é `camada-sessoes.js`. */
function naVistaPessoal() {
  return $("tela-sessao").dataset.vista === "ligacao";
}

/**
 * Para onde vai o miolo quando a grade fecha. Numa conversa de servidor, para a
 * conversa. Na ligação pessoal a conversa não existe, e o miolo mostra o estado
 * FORA DA SALA (ENTRAR, ENCERRAR, VOLTAR): nunca os dois painéis escondidos.
 */
function mostrarOQueFicaForaDaGrade() {
  $("vista-chamada").hidden = true;
  const pessoal = naVistaPessoal();
  // Na ligação pessoal a conversa é o painel do CHAT, que quem o abre controla.
  if (!pessoal) $("vista-conversa").hidden = false;
  $("vista-ligacao-fora").hidden = !pessoal;
  if (pessoal && typeof desenharForaDaSala === "function") desenharForaDaSala();
}

/**
 * Volta para a conversa **sem sair da sala**.
 *
 * Metade da distinção que o v3 traz (inventário §7.1) e que a comp mantém:
 * trocar de vista não é sair da sala. Um alterna o que a coluna mostra, o
 * outro chama `leave_voice_room`, e a nota de cada um diz qual é qual.
 */
function fecharChamada() {
  mostrarDestinoNativo();
  mostrarOQueFicaForaDaGrade();
  if (naVistaPessoal()) return;
  // O registro não foi redesenhado enquanto esteve escondido —
  // `desenharMensagens` sai cedo quando a lista está sem layout, porque ali não
  // dá para saber se a pessoa estava lendo o histórico ou acompanhando o fim.
  // Redesenhar agora é o outro lado desse acordo, e sem ele o canal volta
  // parado no instante em que a grade abriu.
  atualizar().catch((falha) => console.warn("voltar da grade:", falha));
}

/**
 * Volta à conversa sem devolver foco a ninguém.
 *
 * A sessão pode acabar com a grade aberta — um operador derruba, o enlace
 * descarrega — e `mostrarFim` escolhe a tela seguinte por conta própria.
 * Deixar a grade de pé faria a sessão seguinte abrir mostrando a sala da
 * anterior.
 */
function abandonarChamada() {
  mostrarOQueFicaForaDaGrade();
}

/**
 * Puxa o snapshot e redesenha.
 *
 * Sem sessão isto falha, e falhar não é aviso de nada: a tela desenha o vazio e
 * espera o `mostrarFim` que já está a caminho.
 */
async function atualizarChamada() {
  const epoca = epocaDaVista;
  let snapshot = null;
  try {
    snapshot = await invoke("snapshot");
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("snapshot:", falha);
  }
  // Os volumes do Rust antes de pintar os cartões: o controle desenha o que a
  // conexão guardou, e não o que esta janela lembra. Ver `volumesLidos`.
  await lerVolumes();
  // Uma troca de sessão enquanto o retrato vinha: o desenho seria o da outra.
  if (epoca !== epocaDaVista) return;
  desenharChamada(snapshot);
}

// ------------------------------------------------------------------- ligação


/**
 * Os dois botões do rodapé do operador, e os dois mudam de ofício com a sala.
 *
 * ---- o que eram ----
 *
 * `SAIR DA SALA` e um alternador `CONVERSA`/`CHAMADA`, sempre os dois, sempre
 * iguais. O alternador existia porque a coluna do meio mostra uma coisa de cada
 * vez, e não havia outro jeito de escolher qual.
 *
 * ---- por que mudaram ----
 *
 * Agora há: a navegação passou para as listas da esquerda — clicar numa sala
 * mostra a grade dela, clicar num canal mostra a conversa. Com isso o alternador
 * virou um terceiro caminho para o que dois cliques já faziam, e o pior dos
 * três, porque não diz **de qual** sala nem **de qual** canal está falando.
 *
 * No lugar dele, dentro de uma sala, vai `COMPARTILHAR`. Ele existia só no
 * cabeçalho da grade, que é visível apenas quando já se está olhando a grade —
 * então quem estivesse lendo um canal, dentro de uma sala, não tinha por onde
 * começar a compartilhar sem antes trocar de vista.
 *
 * E fora de sala nenhuma os dois somem ou trocam: não há sala de onde sair, e a
 * saída que existe ali é do servidor. Um botão que nomeia um lugar onde não se
 * está é um botão que promete não fazer nada — foi o argumento que tirou
 * `CHAMADA` de cima da chamada, e ele vale igual aqui.
 *
 * ---- o estado mora no botão ----
 *
 * Os ouvintes são registrados uma vez, no carregamento, e o que decide o que
 * eles fazem é o `dataset` que este desenho escreve. É o mesmo idioma do rótulo
 * lido da tela que o alternador já usava: um estado guardado em variável de
 * módulo fica velho sempre que alguma outra coisa muda a sala, e há caminhos que
 * mudam — entrar por um clique na lista, ser expulso, o servidor cair.
 */
function desenharORodapeDoOperador(voice_room, transmissao = null) {
  const dentro = voice_room != null;

  const sair = $("operador-sair");
  porODado(sair, "alvo", dentro ? "sala" : "servidor");
  // «Sair da chamada», como a bandeja da 2.0 escreve na tela: o nome
  // acessível e a palavra à vista dizem o mesmo (a bandeja espelha este). Na
  // moldura do Ramal, na tela do servidor, é «Sair da sala», a palavra do
  // protótipo (2.0.7, marco 3); a ligação pessoal continua com a de sempre.
  const noRamal = $("tela-sessao").dataset.moldura === "ramal" && !naVistaPessoal();
  const rotuloDaSaida = dentro ? (noRamal ? FRASES_DO_RAMAL.sairDaSala : "Sair da chamada") : "Sair do servidor";
  // **Ícone, e o rótulo em palavras para quem não vê** (0.19, pedido do dono):
  // por extenso, os dois botões ficavam fora de proporção ao lado do microfone
  // e do fone. A porta com seta sai do servidor; o × sai da sala.
  // No WebKit, trocar o nó entre down e up perde o clique, e o snapshot repinta
  // este rodapé mesmo quando a sala não mudou: só troca quando o ofício muda.
  if (sair.getAttribute("aria-label") !== rotuloDaSaida || !sair.firstElementChild) {
    sair.setAttribute("aria-label", rotuloDaSaida);
    sair.replaceChildren(glifo(dentro ? "xis" : "porta"));
  }
  porOTitulo(sair, dentro
    ? `Sair de ${voice_room.name}: você para de ouvir e de falar nesta sala`
    : "Sair do servidor e voltar à tela inicial");

  // **A câmera é uma transmissão, e não é a tela.** O que está no ar pela
  // câmera desta janela não acende o COMPARTILHAR nem o TROCAR TELA: quem a
  // desliga é o controle dela, ao lado. Com a câmera ligada o COMPARTILHAR
  // volta a oferecer a tela — que entra no lugar da câmera.
  desenharACamera(voice_room, transmissao);
  // A queda dita fica até a pessoa recomeçar ou sair da sala: com a
  // transmissão do retrato, antes de a câmera a tirar da conta do botão.
  desenharAQuedaDaTela(voice_room, transmissao);
  if (cameraLigada()) transmissao = null;
  const trocar = $("operador-trocar-tela");
  porOEscondido(trocar, !dentro || !transmissao);
  const outro = $("operador-vista");
  porODado(outro, "modo", transmissao ? "parar" : "compartilhar");
  porOAtributo(outro, "aria-pressed", transmissao ? "true" : "false");
  // `hidden`, e não um estilo: fora de sala este botão não tem ofício nenhum, e
  // um botão desabilitado prometeria que existe um jeito de habilitá-lo aqui.
  porOEscondido(outro, !dentro);
  if (dentro) {
    // **Ícone também** (0.19, pedido do dono): a fileira do operador é uma
    // linha só de ícones iguais, e «COMPARTILHAR» por extenso a quebrava. A
    // palavra fica no nome acessível, como a das saídas.
    const rotulo = transmissao ? "Parar de compartilhar" : "Compartilhar tela";
    if (outro.getAttribute("aria-label") !== rotulo || !outro.firstElementChild) {
      outro.setAttribute("aria-label", rotulo);
      outro.replaceChildren(glifo("tela"));
    }
    // **Indisponível, e dito** (caso 12): sem a captura (o navegador que não
    // a tem), o botão fica à vista, apagado, com o porquê; o clique abre a
    // caixa, que diz o mesmo — nada começa e quebra no meio.
    const semTela = transmissao ? null : porQueNaoHaTela();
    porOAtributo(outro, "aria-disabled", semTela ? "true" : "false");
    porODado(outro, "indisponivel", semTela ? "sim" : "nao");
    porOTitulo(outro, transmissao ? "Parar de compartilhar a tela" : semTela ?? `Mostrar uma tela ou uma janela para quem está em ${voice_room.name}`);
  }
}

// **Uma porta, um comando** — U28, decidido de novo pelo dono na 0.19.
//
// A U28 pedia o botão perto do estado vazio e deixou duas portas para o mesmo
// ato: o rodapé do operador e um botão dentro do palco. O dono ficou com uma:
// COMPARTILHAR é um ícone na barra da chamada (que aperta este mesmo botão do
// operador), e o palco vazio nem aparece. O que a U28 protegia continua: o
// compartilhar se alcança de dentro da chamada, e o «indisponível, e dito»
// (`desenharORodapeDoOperador`) chega à barra com o `aria-disabled` e o `title`.
$("operador-vista").addEventListener("click", async () => {
  if ($("operador-vista").dataset.modo !== "parar") {
    // **No app de Android, o aviso do sistema no lugar da caixa**
    // (botao-tela-android): recusar no aviso volta ao estado de antes, calado;
    // só uma falha de verdade é dita, e pela casca (`CASCA.dizerFalhaDaTela`).
    if (telaPeloCelular()) {
      try { await mostrarATelaDoCelular(); }
      catch (falha) { CASCA.dizerFalhaDaTela(fraseDeErro(falha)); }
      await atualizarChamada();
      return;
    }
    abrirCompartilhar().catch((falha) => console.warn("compartilhar:", falha));
    return;
  }
  try { await naFilaDeTela(() => invoke("parar_de_compartilhar")); }
  catch (falha) { anunciar(fraseDeErro(falha)); }
  await atualizarChamada();
});
$("operador-trocar-tela").addEventListener("click", () => {
  abrirCompartilhar().catch(falha => anunciar(fraseDeErro(falha)));
});

/**
 * Sair — da sala, ou do servidor, conforme onde se está.
 *
 * **Sem caixa de confirmação para o caso comum, e com ela para um só.** A regra
 * está escrita em `pedirTrocaDeServidor`: uma caixa que repete o rótulo do botão
 * é a caixa que treina a apertar duas vezes sem ler. `SAIR DA SALA` e
 * `SAIR DO SERVIDOR` dizem o que fazem, e o que se perde nos dois se recupera
 * entrando de novo.
 *
 * O caso que não se recupera é hospedar: o servidor que este computador põe no
 * ar cai junto com quem o hospeda, e todo mundo que estiver dentro sai. Isso o
 * rótulo não diz, e é exatamente a parte que a caixa existe para escrever.
 */
$("operador-sair").addEventListener("click", async () => {
  if ($("operador-sair").dataset.alvo === "sala") {
    try {
      await invoke("leave_voice_room");
    } catch (falha) {
      console.warn("leave_voice_room:", falha);
    }
    // **E a grade fecha.** Fora da sala esta vista não tem o que desenhar, e
    // ficar nela mostraria «VOCÊ NÃO ESTÁ EM NENHUMA SALA» depois de a pessoa
    // ter saído de propósito. A promessa estava escrita no comentário de um
    // `SAIR DA SALA` próprio da grade; o botão foi fundido neste, e a volta
    // não veio junto — o simulador do iOS a achou em 05/10/2026.
    if (!$("vista-chamada").hidden) fecharChamada();
    await atualizar();
    return;
  }

  // **SAIR DO SERVIDOR não pergunta** (tarefa 19 da F7). A caixa existia para
  // dizer a parte que o rótulo não dizia — que o servidor hospedado neste
  // computador caía junto, com todo mundo dentro. Sair não derruba mais nada:
  // o rótulo conta tudo, e uma caixa que o repete treina a apertar duas vezes
  // sem ler. Quem sai do próprio servidor encontra, na entrada, que ele
  // continua no ar, com o VOLTAR AO MEU SERVIDOR (`camada-hospedagem.js`).
  await sairDoServidorParaAEntrada();
});





/**
 * O cartão abre a ficha da pessoa, que é onde o volume dela mora.
 *
 * Um ouvinte na grade e não um por cartão: os cartões são repintados a cada
 * meio segundo. O volume por pessoa saiu do cartão (0.19, «bem simples») e é o
 * mesmo deslizante da ficha que a lista de pessoas abre — uma escolha, uma
 * leitura do Rust (`marcarVolume`, em `tela-sessao.js`).
 */
$("chamada-grade").addEventListener("click", (evento) => {
  const alvo = evento.target.closest("[data-ficha-pessoa]");
  if (alvo) abrirFichaDaPessoa(alvo.dataset.fichaPessoa);
});

// Escape fecha, que é o que uma tela alcançada de dentro de outra faz. Só com
// ela na frente, ou engoliria a tecla de quem está fechando uma busca.
window.addEventListener("keydown", (evento) => {
  if (evento.defaultPrevented) return;
  // E só com nada por cima. Toda caixa desta janela fecha no Escape, e as duas
  // que se abrem daqui — a ajuda e o compartilhamento — registram o ouvinte
  // delas no mesmo `window`: sem esta conferência, um Escape fecharia a caixa
  // **e** a chamada por baixo dela, e quem só queria voltar da caixa acabaria
  // nos canais de texto. `role="dialog"` e não uma lista de `id`: uma terceira
  // caixa amanhã já entra coberta.
  const porCima = document.querySelector('[role="dialog"]:not([hidden])');
  // **Na vista pessoal o Escape só fecha as sobreposições** (acima): fechar a
  // grade não tira ninguém da sala, e o painel «fora da sala» só aparece depois
  // de uma saída confirmada.
  // **Com a tela ampliada, o Escape volta à grade** (protótipo: «Ver todos na
  // sala»), e não fecha a chamada: quem amplia e aperta Esc quer a grade de
  // volta, e não os canais de texto. Vale também na vista pessoal.
  if (evento.key === "Escape" && destaque && !$("vista-chamada").hidden && !porCima) {
    evento.preventDefault();
    destacarQuadro(null);
    return;
  }
  if (evento.key === "Escape" && !$("vista-chamada").hidden && !porCima && !naVistaPessoal()) {
    evento.preventDefault();
    fecharChamada();
  }
});

/**
 * Os avisos do core, guardados enquanto passam.
 *
 * Segundo ouvinte do mesmo canal, e de propósito: a sessão redesenha com o
 * evento, e isto **lembra** dele. O aviso é a única coisa que o core levanta
 * com sujeito e motivo — os outros quatro eventos dizem que algo mudou e não o
 * quê —, então é o único que vira linha de histórico sem ser inventado.
 *
 * Registrado no topo do arquivo e não ao abrir a tela: a lista tem que valer
 * para a sessão inteira, ou o painel só saberia do que aconteceu enquanto
 * alguém estava olhando para ele.
 */
listen("seele://event", (evento) => {
  const payload = evento.payload;
  // Alguém começou ou parou de falar chega por este aviso, um por mudança.
  if (payload === "TelemetryChanged") atualizarChamadaNoProximoQuadro();
  if (!payload || typeof payload !== "object" || !payload.NoticeRaised) return;

  const aviso = payload.NoticeRaised.notice;
});

/**
 * **A marca de quem fala acende junto com a voz**, no quadro seguinte ao aviso,
 * e não no próximo tique de meio segundo. Uma por quadro, como o
 * `atualizarNoProximoQuadro` da sessão, e só com a grade na frente.
 */
let quadroDaChamada = 0;
function atualizarChamadaNoProximoQuadro() {
  if (quadroDaChamada || $("vista-chamada").hidden) return;
  quadroDaChamada = requestAnimationFrame(() => {
    quadroDaChamada = 0;
    atualizarChamada();
  });
}

// Quem fala muda a cada instante, e é a coisa viva desta tela. Meio segundo, o
// mesmo da telemetria da operação, e só com a tela na frente — a operação
// desliga o laço dela pela mesma condição, então as duas nunca puxam o snapshot
// ao mesmo tempo.
setInterval(() => {
  if (!$("vista-chamada").hidden) atualizarChamada();
}, 500);

// --------------------------------------------- ampliar a tela dentro da grade

$("palco-foco").addEventListener("click", () => destacarQuadro(destaque === "palco" ? null : "palco"));
$("quadro-minha-camera-foco")?.addEventListener("click", () => destacarQuadro(destaque === "camera" ? null : "camera"));

// **Clicar na imagem amplia, e clicar de novo volta** (o gesto do protótipo).
// Espera o tempo de um duplo clique antes de agir: o duplo clique na imagem é
// o TELA CHEIA (`palco-imagem.js`), e sem a espera ele ampliaria e voltaria
// por baixo da tela cheia. Só a imagem conta: os botões do palco (a escolha,
// o som, parar de assistir) fazem o que dizem e nada mais.
let cliqueNaImagem = null;
$("palco-quadro").addEventListener("click", (evento) => {
  if (evento.target.closest("button, input, label, a, select")) return;
  if (!evento.target.closest(".chamada-palco-corpo")) return;
  if ($("palco").dataset.transmitindo !== "sim" || document.body.dataset.cinema === "sim") return;
  // **Onde o «Ver tela» não aparece** (a casca do celular o esconde: lá a tela
  // já tem a largura inteira), ampliar é a tela cheia — o visualizador do
  // protótipo (`celular-tela`). Agora, e não depois da espera: o navegador só
  // abre a tela cheia dentro do gesto. Sem TELA CHEIA (a própria câmera, que
  // não passa pelo decodificador), não há o que abrir.
  // (Pelo sinal da folha, e não pela caixa do «Ver tela»: na faixa do palco a
  // cabeça do quadro some, e o clique ali troca o que está no palco.)
  if (naCascaDoCelular()) {
    if (!$("palco-cheia").hidden) trocarCinema(true).catch((falha) => console.warn("cinema:", falha));
    return;
  }
  clearTimeout(cliqueNaImagem);
  cliqueNaImagem = setTimeout(() => {
    cliqueNaImagem = null;
    destacarQuadro(destaque === "palco" ? null : "palco");
  }, 260);
});
$("palco-quadro").addEventListener("dblclick", () => {
  clearTimeout(cliqueNaImagem);
  cliqueNaImagem = null;
});

// **A própria câmera, pelos mesmos gestos**: um clique a põe no palco (ou a
// devolve à grade; na faixa, troca o que está no palco por ela), o duplo
// clique e o TELA CHEIA a abrem na tela inteira (`palco-imagem.js`).
$("quadro-minha-camera")?.addEventListener("click", (evento) => {
  if (evento.target.closest("button, input, label, a, select")) return;
  if (document.body.dataset.cinema === "sim") return;
  if (naCascaDoCelular()) {
    trocarCinema(true, "camera-previa").catch((falha) => console.warn("cinema:", falha));
    return;
  }
  clearTimeout(cliqueNaImagem);
  cliqueNaImagem = setTimeout(() => {
    cliqueNaImagem = null;
    destacarQuadro(destaque === "camera" ? null : "camera");
  }, 260);
});
$("quadro-minha-camera")?.addEventListener("dblclick", () => {
  clearTimeout(cliqueNaImagem);
  cliqueNaImagem = null;
});

// ---------------------------------------------------- os controles do palco
//
// R17 e R20. Registrados uma vez, no carregamento: o palco é redesenhado duas
// vezes por segundo, e um ouvinte por desenho seria um ouvinte jogado fora a
// cada volta.

$("palco-mudo").addEventListener("click", async () => {
  const botao = $("palco-mudo");
  const calada = botao.getAttribute("aria-pressed") !== "true";
  try {
    await invoke("calar_a_tela", { calada });
  } catch (falha) {
    console.warn("calar a tela:", falha);
  }
  await desenharSomDoPalco();
});

// `input` e não `change`: o volume é um controle contínuo, e esperar a soltura
// faria a pessoa arrastar no escuro.
$("palco-volume").addEventListener("input", (evento) => {
  const volume = Number(evento.target.value) / 100;
  invoke("ajustar_volume_da_tela", { volume }).catch((falha) =>
    console.warn("volume da tela:", falha),
  );
  // Mexer no volume desfaz o mudo: é o gesto dizendo «quero ouvir isto». Sem
  // isto, arrastar o volume com o som calado não faria nada e a pessoa leria
  // o controle como quebrado.
  if (volume > 0 && $("palco-mudo").getAttribute("aria-pressed") === "true") {
    invoke("calar_a_tela", { calada: false })
      .then(desenharSomDoPalco)
      .catch((falha) => console.warn("calar a tela:", falha));
  }
});

// **«Parar de assistir», e o nome é a decisão.** Encerra vídeo e áudio daquela
// transmissão; a conversa de voz continua. Quem chama é `palco-imagem.js`, que
// é quem guarda a intenção — ver `pararDeVer`.
$("palco-parar-de-assistir").addEventListener("click", () => {
  window.dispatchEvent(new CustomEvent("seele:parar-de-assistir"));
});
