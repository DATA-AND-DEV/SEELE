// SEELE — a entrada no servidor, e a espera da portaria (`#tela-auth`).
//
// Um trabalho só com tela, o `data-modo="espera"` da `<section>`.
//
// A entrada em si não tem tela (`entrarNaAutenticacao`): o `connect`
// bem-sucedido de `tela-boot.js` segue direto para `#tela-sessao`. Até
// 04/12/2026 havia aqui um segundo modo, `aperto` — a tela «Entrar no
// servidor», com o nome, o endereço, a cartela da conexão e um botão ENTRAR —,
// que o dono mandou tirar «pra todo mundo» depois de parar nela ao criar um
// servidor na VPS do SEELE. O diagnóstico que ela mostrava mora em
// CONFIGURAÇÕES › ESTE SERVIDOR › CONEXÃO.
//
// `espera` — chega pelo `connect` **derrubado** com `AdmissionPending`, a
// portaria do ADR 0030. Nasceu de um teste de verdade: um amigo bateu, leu a
// frase certa numa linha de erro da tela de entrada, e ficou sem saber o que
// fazer com ela. Aqui a mesma frase tem tela, e a tela responde as três
// perguntas de quem espera — o que aconteceu, o que fazer agora, e o que não
// adianta fazer.
//
// ---- e a espera passou a esperar sozinha ----
//
// Aqui estava escrito, em negrito, que **nada tenta de novo sozinho**: um
// relógio batendo na porta de outra pessoa seria o «nada espera» do ADR 0030
// virando espera com outro nome, e ainda gastaria os baldes de fichas do
// ADR 0025.
//
// A metade do argumento que era sobre o servidor continua de pé, e é ela que
// escolhe o intervalo lá embaixo. A metade que era sobre a pessoa não estava:
// a recusa por falta de permissão é a **primeira** resposta que toda pessoa
// nova recebe, e o preço de não ter relógio era ela ficar apertando um botão às
// cegas até acertar o momento. Trocar o dedo dela por um intervalo escolhido
// contra o balde não bate mais na porta — bate menos, e em ritmo constante.
//
// O que o ADR 0030 decide continua intacto: a conexão cai no mesmo instante,
// nada fica pendurado do lado do servidor, e a decisão é durável. O que mudou é
// de quem é o dedo, e por quanto tempo: enquanto esta tela estiver aberta.
// Fechou, parou — e o pedido continua guardado lá, que é o ponto do ADR.
//
// ---- o registro ----
//
// O carimbo de hora das linhas do `#auth-registro` é o relógio local no
// instante em que **esta janela** observou o fato. Não é um tempo que veio do
// servidor, e não pretende ser: é estado da casca, da mesma natureza do relógio
// do cabeçalho. Na espera ele guarda o histórico das tentativas; numa entrada
// direta, o que a entrada fez — e CONFIGURAÇÕES › CONEXÃO o mostra.

"use strict";

/** O que o `connect` devolveu, entre a chegada nesta tela e a saída dela. */
let aperto = null;

/**
 * De quantos em quantos segundos a espera bate de novo.
 *
 * O número sai do balde de fichas do servidor, e não do gosto de ninguém.
 * `crates/seele-server/src/taxa.rs` guarda trinta apertos de mão de rajada por
 * endereço de origem, repostos a trinta por minuto — meio aperto por segundo,
 * sustentados, para **tudo** que vier daquele endereço. Quinze segundos são
 * quatro batidas por minuto: um oitavo da reposição, o que deixa sete pessoas
 * esperando atrás do mesmo endereço ainda dentro do orçamento, e sem comer as
 * tentativas de reconexão de quem já está dentro.
 *
 * Quinze também não é número inventado aqui: é o teto da espera exponencial da
 * bateria de reconexão (`crates/seele-core/src/battery.rs`, `MAX_BACKOFF`).
 * Este mesmo servidor já recebe batidas nesse ritmo de todo cliente que caiu da
 * rede, e ninguém chamou isso de inundação. Esta tela não bate mais forte do
 * que a reconexão que já existe ao lado dela.
 *
 * Mais rápido é inundar o servidor de outra pessoa, e é exatamente o que o
 * balde freia — quem é freado fica de fora **por tempo**, por ter insistido, e
 * a tela que o freou teria produzido o dano que ela existe para evitar. Mais
 * devagar e a espera parece travada: meio minuto olhando para uma tela parada é
 * indistinguível de um app morto, e a pessoa volta a procurar botão, que é o
 * defeito que isto existe para tirar. A contagem regressiva sob o botão é a
 * outra metade dessa escolha — quinze segundos que se veem passar não são
 * espera, são andamento.
 */
const SEGUNDOS_ENTRE_BATIDAS = 15;

/**
 * As três frases do estado da conexão.
 *
 * `Snapshot.link_state` já é exatamente `Offline` / `Unverified` / `Verified`, decidido no
 * core — a casca não classifica nada aqui, só escolhe como dizer. A chave
 * continua sendo a do protocolo; o que mudou é a palavra que sai na tela.
 *
 * Os três rótulos dizem a mesma coisa que os `PADRÃO: …` do comp diziam, sem
 * pedir que se aprenda uma cor antes: o que interessa a quem lê é se a
 * identidade do outro lado foi conferida.
 */
const PADROES = {
  Offline: {
    rotulo: "Sem conexão",
    nota: "Esperando o servidor responder.",
  },
  Unverified: {
    rotulo: "Servidor ainda não confirmado",
    nota: "Ainda não confirmamos que este é o servidor certo.",
  },
  Verified: {
    rotulo: "Conexão protegida",
    nota: "Confirmamos que este é o servidor certo. Microfone e tela liberados.",
  },
};

/** O travessão duplo: a moldura está desenhada e o valor não existe. */
const AUSENTE = "——";

/**
 * Quantas linhas o `#auth-registro` guarda antes de esquecer as mais velhas.
 *
 * A lista era curta por construção enquanto cada linha custava um aperto de
 * botão. Agora a espera escreve duas linhas por batida, sozinha, enquanto esta
 * janela estiver aberta — uma tarde inteira são milhares de nós num painel que
 * ninguém está lendo, e o topo dele é o instante mais inútil da espera.
 *
 * Duzentas são cerca de vinte e cinco minutos de espera no intervalo escolhido
 * acima: mais do que alguém rola para trás, e pouco o bastante para o painel
 * não crescer sem fim.
 */
const LINHAS_DO_REGISTRO = 200;

/**
 * Entra no servidor com o que o `connect` acabou de devolver, **sem tela no
 * meio**.
 *
 * Chamada de `tela-boot.js`, de dentro do manipulador do formulário — que é
 * sempre depois de os sete arquivos terem rodado, e é o que permite a uma tela
 * chamar a outra sem `import` (ADR 0019). Também chamada **de dentro desta
 * tela**, quando uma batida da espera enfim passou (`liberado`).
 *
 * ---- a tela «Entrar no servidor» saiu (teste do dono, 04/12/2026) ----
 *
 * Aqui havia o modo `aperto`: o nome do servidor em letras grandes, o endereço,
 * a cartela «Conexão protegida», a ficha com as salas e os canais, os «Detalhes
 * da conexão» e um botão ENTRAR. O dono criou um servidor na VPS do SEELE e
 * parou nela: «essa tela quando cria server não dá, tem que ser removida, pra
 * todo mundo, não faz sentido nenhum ela existir ainda.» Ela já era pulada para
 * o servidor desta máquina e, no celular, para o veredito conferido; o que
 * sobrava era um pedágio que não decidia nada: a conferência da chave acontece
 * dentro do `connect` (ADR 0003), e o que pede decisão antes de entrar — a
 * chave trocada (`PinChanged`), o convite que aponta para outra chave
 * (`InviteMismatch`), a senha, o aceite de MODs, o apelido tomado, a espera da
 * portaria — chega como **recusa** do `connect`, com a tela ou a pergunta dela,
 * e nunca passou por aqui.
 *
 * Então toda entrada segue direto: o passo de entrar roda igual
 * (`entrarNoServidor`), e só a ESPERA da portaria continua tendo tela, porque
 * nela há o que esperar. O que a tela mostrava e é diagnóstico (o endereço, o
 * estado da conexão, o veredito e o registro da entrada) não sumiu: mora em
 * CONFIGURAÇÕES › ESTE SERVIDOR › CONEXÃO (`desenharDetalhesDaConexao`). O
 * veredito que tem frase continua indo à faixa da sessão (`mostrarVeredito`).
 *
 * `deOnde` diz de onde veio a impressão que o `connect` conferiu, e se a lista
 * a guardou (`deOndeVeio`, em `tela-boot.js`). Ele fica no `aperto` junto do
 * veredito, porque as frases do veredito dependem dele: uma impressão que veio
 * da lista não tem link nenhum a acusar.
 */
function entrarNaAutenticacao(snapshot, veredito, endereco, nossoServidor = false, deOnde = null) {
  const tela = $("tela-auth");
  // `liberado` — a portaria acabou de conceder a permissão pela qual a espera
  // estava esperando. A tela da espera fica na frente até a sessão abrir.
  const liberado = !tela.hidden && tela.dataset.modo === "espera";
  // As frases da casca para a entrada (P11, D-celular-3): o celular diz que a
  // conferência foi feita onde a pessoa decidiu entrar. No desktop, `null`.
  const daCasca = liberado ? null : CASCA.entradaDireta(veredito, deOnde);
  esperando = false;
  pararDeBater();

  aperto = { snapshot, veredito, deOnde };
  // **Se a sessão que entrou é uma ligação pessoal** (pedido do dono: a
  // ligação entra direto na chamada). Lido do metadado do Rust, como a vista
  // pessoal o lê, e não do endereço: `{ sessao }`, ou `null`. Quem usa é o
  // `inserirPlug`, que pede a entrada sozinha na sala.
  aperto.ligacao = lerALigacaoDaEntrada(vistaDaJanela.sessao);
  // E o alvo discado: só a entrada de um LIGAR ou ATENDER para ele entra sozinha
  // na sala de voz (`entradaEstaArmada`, em `camada-sessoes.js`).
  aperto.endereco = endereco;
  // O que CONFIGURAÇÕES › CONEXÃO mostra desta entrada.
  conexaoDaEntrada = { endereco: endereco || null, snapshot, veredito, deOnde };

  // Só faz sentido vindo da entrada. Numa liberação o foco já está na espera.
  if (!liberado) guardarFoco("tela-boot");
  // A sessão precisa do mesmo endereço para a porta do cabeçalho, e este é o
  // último ponto do caminho que ainda o tem: o `Snapshot` não o carrega.
  guardarAlvoDoServer(endereco);

  // A entrada fica escrita mesmo sem tela. O registro é o que alguém lê depois
  // (em CONEXÃO) para entender por onde a janela andou, e um degrau que não
  // deixa rastro é um degrau que ninguém consegue investigar.
  if (liberado) {
    // O registro da espera **não** é limpo aqui: ele é o histórico das
    // tentativas, e a última linha dele é a boa notícia. Dito em voz alta
    // antes de a sessão se anunciar: quem esperava não estava olhando.
    registrar("Entrada aprovada. Entrando…", "azul");
    anunciar("Entrada aprovada. Entrando no servidor.");
  } else {
    repovoar($("auth-registro"), []);
    registrar(`Procurando ${endereco || AUSENTE}…`, "apagado");
    registrar(daCasca?.registro ?? (nossoServidor ? "Entrando no seu servidor…" : "Entrando…"), "azul");
    anunciar(daCasca?.anuncio ?? (nossoServidor ? "Servidor deste computador. Entrando." : "Entrando no servidor."));
  }
  entrarNoServidor().catch((falha) => console.warn("entrada:", falha));
}

/**
 * A sessão `sessao` (o `SessaoId` da entrada) é uma ligação pessoal? Pela lista
 * das sessões: `ligacao` (feita daqui) ou `onde: "Pessoal"` (atendida na minha
 * sala), a mesma regra de `vistaDaSessao`. `{ sessao }`, ou `null` quando não
 * é (uma ponte sem o contrato das sessões responde `null`, como antes). Se a
 * pergunta falhou, `{ sessao, semLeitura: true }`: ninguém entra sozinho, e
 * quem fez o gesto ouve por quê (`inserirPlug`).
 */
async function lerALigacaoDaEntrada(sessao) {
  if (typeof sessao !== "number") return null;
  let lidas;
  try {
    lidas = await invoke("sessoes");
  } catch {
    return { sessao, semLeitura: true };
  }
  const esta = Array.isArray(lidas) ? lidas.find((s) => s?.carimbo?.sessao === sessao) : null;
  return esta && vistaDaSessao(esta) === "ligacao" ? { sessao } : null;
}

/**
 * **O que CONFIGURAÇÕES › CONEXÃO mostra da entrada desta janela**:
 * `{ endereco, snapshot, veredito, deOnde }`, ou `null` antes de entrar.
 *
 * Era a tela «Entrar no servidor» que mostrava isto, no caminho de toda
 * entrada; ela saiu (teste do dono, 04/12/2026), e o diagnóstico mudou de
 * lugar em vez de sumir: quem quer saber por onde a janela andou abre a seção,
 * e quem só quer entrar não para em nada.
 */
let conexaoDaEntrada = null;

/**
 * Desenha CONFIGURAÇÕES › ESTE SERVIDOR › CONEXÃO: o endereço, o estado da
 * conexão (a cartela que a tela de entrada mostrava, com o retrato de agora,
 * e não o do aperto de mão) e o registro da entrada, que é o mesmo `#auth-registro`
 * que a espera da portaria escreve, copiado na hora de olhar.
 */
function desenharDetalhesDaConexao(snapshot = null) {
  const agora = snapshot ?? conexaoDaEntrada?.snapshot ?? null;
  const padrao = PADROES[agora?.link_state] ?? PADROES.Offline;
  // O endereço da sessão que a janela mostra agora (`alvoDaSessao`, o mesmo
  // da porta do cabeçalho), e o da última entrada quando ele ainda não há.
  const endereco = (typeof alvoDaSessao === "function" && alvoDaSessao()) || conexaoDaEntrada?.endereco;
  $("conexao-endereco").textContent = endereco || AUSENTE;
  $("conexao-padrao").dataset.padrao = agora?.link_state ?? "Offline";
  $("conexao-padrao-rotulo").textContent = padrao.rotulo;
  $("conexao-padrao-nota").textContent = padrao.nota;
  const linhas = [...$("auth-registro").children].map((linha) => linha.cloneNode(true));
  repovoar($("conexao-registro"), linhas);
  $("conexao-registro-vazio").hidden = linhas.length > 0;
}

/**
 * Uma linha no `#auth-registro`, com o relógio local do instante em que ela foi observada.
 *
 * `tom` escolhe a cor, e nunca é o que carrega a informação: o texto da linha
 * diz o que aconteceu por escrito (`specs/06-clientes-gui.md`).
 */
function registrar(texto, tom) {
  const linha = elemento("li", "registro-linha");
  const hora = new Date().toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
  const corpo = elemento("span", "registro-texto", texto);
  if (tom) corpo.dataset.tom = tom;
  linha.append(elemento("span", "registro-hora", hora), corpo);
  const lista = $("auth-registro");
  lista.append(linha);
  // As mais velhas saem por cima: numa espera longa o que interessa é o fim da
  // lista, e o começo dela é o instante em que ainda não havia o que contar.
  while (lista.childElementCount > LINHAS_DO_REGISTRO) lista.firstElementChild.remove();
}

/**
 * Conferir e entrar, num movimento só, e sem botão: era o ENTRAR da tela que
 * saiu. A conferência continua acontecendo dentro do `connect` e continua
 * escrita no registro; entrar é a sessão abrir.
 */
async function entrarNoServidor() {
  await verificarIdentidade();
  await inserirPlug();
}

/**
 * A primeira metade do movimento: escrever no registro o que o aperto de mão
 * decidiu.
 *
 * Nenhuma comparação acontece aqui — ela já aconteceu, em Rust, dentro do
 * `connect` (ADR 0003). O resultado não é cobrado como um clique: ele é escrito
 * no caminho, e quem quiser lê-lo abre CONFIGURAÇÕES › CONEXÃO.
 */
async function verificarIdentidade() {
  const frase = fraseDoVeredito(aperto?.veredito, aperto?.deOnde);
  if (frase) {
    registrar(frase, "atencao");
  } else if (aperto?.veredito === "Known") {
    // `Known` não vira frase de propósito (`tela-sessao.js`): repetir "a chave é
    // a mesma de sempre" a cada entrada é ensinar a não ler a linha no dia em
    // que ela não for. O que se diz é que a conferência aconteceu.
    registrar("É o mesmo servidor da última vez");
  }
  // O primeiro contato (`FirstContact`, `FirstContactVerified`) não escreve
  // nada aqui: este registro repetia a faixa da sessão, que saiu por decisão
  // do dono em 30/11/2026 (`fraseDoVeredito`). E «nada mudou desde a última
  // entrada» seria falso numa primeira entrada.

  // O estado da conexão pode ter mudado entre o `connect` e agora; o valor
  // volta a ser lido em vez de deduzido. `atualizar()` não serve porque desenha a sessão.
  try {
    const snapshot = await invoke("snapshot");
    aperto.snapshot = snapshot;
    if (conexaoDaEntrada) conexaoDaEntrada.snapshot = snapshot;
    registrar(PADROES[snapshot.link_state]?.rotulo ?? PADROES.Offline.rotulo, tomDoPadrao(snapshot));
  } catch (falha) {
    console.warn("snapshot:", falha);
  }
}

function tomDoPadrao(snapshot) {
  if (snapshot.link_state === "Verified") return "azul";
  if (snapshot.link_state === "Unverified") return "atencao";
  return "apagado";
}

/**
 * A segunda metade do movimento: a sessão começa.
 *
 * **O canal de texto abre sozinho; a sala de voz não.** As duas coisas já foram
 * automáticas
 * juntas, com um motivo bom — chegar numa tela vazia é chegar sem saber o que
 * fazer. O motivo continua bom para uma delas e nunca foi bom para a outra.
 *
 * Texto é passivo: ninguém te ouve por você estar lendo, então abrir o primeiro
 * canal resolve a tela vazia sem te comprometer com nada.
 *
 * Entrar numa sala de voz não é passivo. É ocupar uma das quinze vagas,
 * aparecer na lista como presente, e pôr um microfone à disposição de uma
 * conversa que você não escolheu. Quem chegou num servidor para ler o que
 * perdeu acordava dentro de
 * uma sala de voz sem ter apertado nada — foi o relato de quem usou: «não dá
 * para você ficar fora de uma sala».
 *
 * As duas coisas eram uma só aqui e são duas no modelo mental de quem usa.
 * Agora são duas aqui também.
 *
 * É o que torna seguro entrar sozinho quando a espera é liberada: o que
 * acontece sem clique nenhum é passivo do começo ao fim.
 *
 * **A exceção é a ligação pessoal** (pedido do dono: «A partir do momento que
 * você atendeu, já deveria entrar na chamada automaticamente»). Ali a conversa
 * foi escolhida: o clique de LIGAR para aquele contato, ou o de ATENDER, é o
 * gesto de entrar nela, e a sala da ligação é só dela. Então a sessão que
 * acabou de conectar como ligação pede à vista pessoal a entrada sozinha na
 * sala de voz (`marcarAEntradaSozinha`, em `camada-sessoes.js`). Num servidor
 * comum, de qualquer pessoa, a regra acima continua: nenhuma sala sem clique.
 */
async function inserirPlug() {
  // O aperto desta entrada: uma entrada nova o troca enquanto esta espera.
  const esteAperto = aperto;
  try {
    // **Lido agora, e não o do aperto de mão.** `aperto.snapshot` é o retrato
    // de quando a conexão foi feita, e a lista de Linhas chega do servidor
    // *depois* dele. Quando esta função corria com aquele retrato ainda vazio,
    // nenhuma Linha era aberta — e o servidor **só entrega mensagem a quem
    // entrou no canal** (`session.rs`, `channels.contains`). O resultado em
    // campo foi uma conversa que não chegava, até a pessoa clicar numa Linha
    // para digitar: o clique entra no canal e busca o histórico, e tudo aparecia
    // de uma vez.
    //
    // Ler agora fecha o caso comum. O caso em que a lista ainda não chegou nem
    // agora é fechado do outro lado, em `tela-sessao.js`: ver `abrirLinhaSozinho`.
    let snapshot = aperto?.snapshot;
    try {
      snapshot = await invoke("snapshot");
    } catch (falha) {
      console.warn("snapshot ao entrar:", falha);
    }
    // **Abrir o canal não decide se a sessão abre.** Com a tela «Entrar no
    // servidor» fora, uma falha aqui ficava numa tela escondida, com a janela
    // parada na entrada e a sessão já de pé. O canal que não abriu agora é
    // aberto do outro lado (`abrirLinhaSozinho`, em `tela-sessao.js`), e a
    // falha fica no registro de CONEXÃO.
    if (snapshot?.channels?.length > 0) {
      try {
        await invoke("open_channel", { channel: snapshot.channels[0].id });
      } catch (falha) {
        console.warn("open_channel ao entrar:", falha);
        registrar(fraseDeErro(falha), "atencao");
      }
    }

    // A tela que estava na frente sai (a entrada ou a espera), e a sessão entra.
    $("tela-auth").hidden = true;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    // O veredito continua indo para a faixa da sessão. Ele foi lido aqui por
    // quem estava olhando esta tela; a faixa é onde ele fica disponível para
    // quem chegou depois, e é `role="status"`, que esta lista não é.
    mostrarVeredito(aperto?.veredito ?? null, aperto?.deOnde ?? null);
    // A imagem do servidor, uma vez, aqui.
    //
    // Ela **não** vem por evento nesta hora, e essa é a razão de esta linha
    // existir: o servidor manda `ServerIconChanged` logo depois do aperto de mão, a
    // ponte dobra a mensagem e emite `ServerChanged` — e ninguém está ouvindo
    // ainda. A casca só se inscreve depois de `Connection::connect` voltar, e a
    // travessia inteira já aconteceu quando ela volta. O único evento que
    // atravessa essa janela é `ConnectStageChanged`, e ele existe justamente
    // porque foi entregue **antes** do bloqueio.
    //
    // O sintoma era um cabeçalho sem distintivo em todo servidor que já tinha
    // imagem escolhida — inclusive o próprio, ao hospedar. Abrir a tela de
    // configuração consertava por acidente, porque lá o ícone é sincronizado
    // no desenho.
    await seguirOServidor();
    // E o que se acabou de aprender fica anotado para a próxima vez: a lista de
    // servidores salvos passa a mostrar o nome e o distintivo em vez de um
    // endereço IP, que é o que ninguém decora.
    invoke("lembrar_aparencia_do_servidor").catch((falha) =>
      console.warn("lembrar_aparencia_do_servidor:", falha),
    );
    await atualizar();
    // Depois do desenho, e sem `data-foco`: a operação recebe o foco na própria
    // `<section>`. Ver a marcação dela — focar o compositor aqui desligaria o
    // push-to-talk no primeiro segundo de sessão.
    abrirTela("tela-sessao");
    // A casca diz o que se vê primeiro nesta entrada (`CASCA.entrouNoServidor`):
    // no computador, nada muda; no celular, a tela do servidor.
    CASCA.entrouNoServidor();
    // **A ligação pessoal entra direto na chamada** (pedido do dono): o
    // pedido vai à vista pessoal, que entra na sala de voz da ligação e abre a
    // grade, ou mostra a falha no painel de fora. Um servidor comum não chega
    // aqui com `ligacao`, e continua sem sala de voz nenhuma.
    // Só a entrada de um LIGAR ou ATENDER (a armada, gasta aqui) pede: a ligação
    // aberta por uma linha da lista, ou pela trilha, mostra o painel com o
    // ENTRAR, como antes.
    let ligacao = await esteAperto?.ligacao;
    const armada = typeof gastarAEntradaArmada === "function" && gastarAEntradaArmada(esteAperto?.endereco);
    // A pergunta falhou: mais uma vez, agora; se falhar de novo, a frase.
    if (armada && ligacao?.semLeitura) ligacao = await lerALigacaoDaEntrada(ligacao.sessao);
    // **Só com a chave conferida** (`Known`, ou o primeiro contato que o
    // código conferiu): era o que a tela «Entrar no servidor» garantia, com um
    // clique humano antes do microfone. Ela saiu (04/12/2026); a garantia
    // fica aqui, e a ligação de chave não lida abre no painel com o ENTRAR.
    const veredito = esteAperto?.veredito;
    const conferida = veredito === "Known" || Boolean(veredito?.FirstContactVerified);
    if (armada && ligacao?.semLeitura) avisarQueNaoEntrouSozinho(ligacao.sessao, FRASES_DAS_SESSOES.naoEntrouSozinho.semConfirmar);
    else if (armada && ligacao && !conferida) avisarQueNaoEntrouSozinho(ligacao.sessao, FRASES_DAS_SESSOES.naoEntrouSozinho.chaveNaoConferida);
    else if (armada && ligacao) marcarAEntradaSozinha(ligacao.sessao);
  } catch (falha) {
    registrar(fraseDeErro(falha), "atencao");
  }
}

// ---------------------------------------------------- a espera pela portaria
//
// ADR 0030. Quem bate num servidor com portaria é derrubado **no instante**, de
// propósito: segurar a conexão obrigaria a um prazo, e um prazo fabrica
// «ninguém atendeu», que é uma resposta sobre a qual não se pode agir. O que o
// desenho não tinha era o outro lado disso — a pessoa caía de volta na tela de
// entrada com uma linha de erro, e uma linha de erro não diz que voltar amanhã
// funciona.
//
// A conexão continua caindo. O que muda é que ela cai numa tela, e que a tela
// bate de novo por conta própria, no intervalo escolhido em
// `SEGUNDOS_ENTRE_BATIDAS`, até a permissão sair ou até esta janela sair da
// frente.

/** A primeira linha de uma frase de duas — o que houve, sem o que fazer. */
function tituloDaFrase(frase) {
  return frase.split("\n")[0];
}

/**
 * Leva quem está esperando aprovação para esta tela, ou atualiza a espera que
 * já está na frente. Devolve se tratou a falha.
 *
 * Chamada do `catch` do `connect`, e é ela que decide de quem é a falha. Duas
 * condições, e a segunda é a que não é óbvia:
 *
 * - `AdmissionPending` **sempre** vem para cá, venha de onde vier. É a resposta
 *   que tem o que dizer e não cabe numa linha.
 * - Qualquer falha vem para cá **se esta tela já estiver na frente em espera**.
 *   Uma batida desta tela que não alcançou o servidor precisa ser lida aqui:
 *   `#boot-erro` está atrás desta tela, e uma mensagem escrita numa tela
 *   escondida é uma mensagem que ninguém recebe. A contagem recomeça, porque
 *   um servidor fora do ar é motivo para insistir e não para desistir.
 *
 * `AdmissionDenied` chegando da tela de entrada **não** vem para cá, e a
 * assimetria é deliberada: uma recusa não é uma espera, não há o que
 * acompanhar, e a tela de entrada é onde se escolhe outro servidor. Chegando aqui,
 * numa batida feita de dentro da espera, ela é o fim desta espera e é dita
 * aqui — mudar de tela para dar uma resposta que a pessoa está esperando seria
 * arrancá-la do lugar em que ela perguntou.
 *
 * **Só a falha da tentativa mais nova chega aqui** (lote W2 da F5). A de uma
 * tentativa que outra já substituiu é calada antes, no `catch` de `conectar`,
 * e vai ao `seele.log`: com a espera na frente, ela tomava o lugar da frase
 * desta espera, e um `AdmissionPending` dela abria esta tela por cima da
 * sessão em que a pessoa já estava. «Venha de onde vier», acima, é de onde
 * vier a tentativa mais nova.
 *
 * `tentativa` é o número da tentativa desta falha (`esta`, em `conectar`):
 * é ele que diz se a falha é da batida desta tela. Ver `batendoDaEspera`.
 */
function levarParaAEspera(falha, endereco, tentativa) {
  const tela = $("tela-auth");
  // Quem saiu pela porta enquanto uma batida estava no ar levou a espera junto.
  // Reabrir esta tela por cima da entrada seria arrancar a pessoa do lugar em
  // que ela acabou de escolher ficar — e a linha vermelha da entrada também não
  // tem o que dizer sobre uma espera abandonada. A falha morre aqui, tratada.
  //
  // A corrida existia antes e era preciso apertar dois botões seguidos para
  // vê-la. Agora a batida parte de um relógio, então ela pode acontecer com a
  // pessoa apertando um botão só, e a culpa deixou de poder ser dela.
  //
  // **Só a falha da própria batida** (lote W2, rodada 2 da revisão, M1). A
  // bandeira era um sim, e calava qualquer falha que chegasse com uma batida no
  // ar: quem saía pela porta e apertava HOSPEDAR AQUI, que não fica apagado,
  // tinha a recusa da entrada nova calada, sem tela e sem registro (medido
  // pela revisão, e igual na base). Agora ela guarda o número da tentativa da
  // batida, e a falha de outra tentativa segue para a linha vermelha. **E a da
  // batida não some sem rastro**: vai ao `seele.log`, como aviso.
  if (aBatidaFoiLargada(tentativa)) {
    const dito = falha instanceof Error ? String(falha) : JSON.stringify(falha);
    registrarNoAnfitriao(
      "espera",
      `a batida da espera a ${endereco || AUSENTE} voltou depois que a pessoa saiu da espera, e a tela não a mostra: ${dito}`,
      "aviso",
    );
    return true;
  }

  const naEspera = !tela.hidden && tela.dataset.modo === "espera";
  const razao = falha?.Refused?.reason;
  if (razao !== "AdmissionPending" && !naEspera) return false;

  const chegando = tela.hidden;
  const frase = fraseDeErro(falha);
  // Não há aperto de mão nenhum: o `connect` não devolveu snapshot nem veredito,
  // e deixar os de uma conexão anterior aqui seria mostrar a ficha de um
  // servidor em que esta pessoa não entrou.
  aperto = null;
  tela.dataset.modo = "espera";
  $("auth-endereco").textContent = endereco || AUSENTE;
  $("auth-espera-frase").textContent = frase;

  // O botão continua desenhado — um botão que some é um botão que a pessoa
  // procura — e aqui ele deixou de ser um caminho: é o estado. Quem espera não
  // tem o que apertar, porque esta tela bate por ele; quem foi recusado não tem
  // o que apertar porque a resposta já saiu. Nos dois casos o único caminho vivo
  // é a saída, e é para lá que o foco vai.
  const recusado = razao === "AdmissionDenied";
  // **Três estados, e não dois.** O rótulo dizia `AGUARDANDO PERMISSÃO` para
  // tudo o que não fosse uma recusa decidida — inclusive para um servidor fora
  // do ar e para uma credencial recusada de verdade. Quem lia via uma espera
  // correndo normalmente, e o que estava acontecendo era outra coisa; o texto
  // logo abaixo dizia a verdade, e o rótulo grande a contradizia.
  //
  // Continuar batendo está certo nos três casos — um servidor que caiu volta —,
  // e o que muda aqui é só parar de afirmar o que não se sabe.
  const esperandoMesmo = razao === "AdmissionPending";
  // O estado, também para quem pergunta antes de sair (`camada-sair-da-espera.js`):
  // só a espera de verdade pede o aviso de que nada deu errado.
  tela.dataset.espera = recusado ? "recusada" : esperandoMesmo ? "pendente" : "tentando";
  const botao = $("auth-botao");
  botao.textContent = recusado
    ? "O dono do servidor não aprovou sua entrada"
    : esperandoMesmo
      ? "Esperando o dono do servidor aprovar"
      : "Tentando de novo…";
  // O botão veste o estado da conexão, e aqui não há sessão nenhuma. Sem isto
  // ele guardaria o azul da última que houve — um `CONEXÃO SEGURA` pintado num
  // botão que existe porque a entrada não aconteceu.
  botao.dataset.padrao = "Offline";
  botao.disabled = true;
  tela.dataset.foco = "auth-voltar";
  $("auth-parede").hidden = !recusado;
  $("auth-parede").textContent = recusado
    ? "Só o dono do servidor pode mudar essa decisão. Se achar que foi engano, fale com ele."
    : "";
  // **O diálogo diz a recusa no mesmo lugar** (2.0.7): o título muda, e a
  // saída deixa de ser «sair da espera», porque não há mais o que esperar.
  $("auth-espera-titulo").textContent = recusado ? FRASES_DA_ESPERA.tituloRecusada : FRASES_DA_ESPERA.titulo;
  $("auth-voltar").textContent = recusado ? FRASES_DA_ESPERA.fecharRecusada : FRASES_DA_ESPERA.sairDaEspera;

  if (chegando) {
    // **Um diálogo por cima da entrada** (2.0.7, pedido do dono: «deveria
    // aparecer um modal explicando que está aguardando liberação»), e não mais
    // uma tela inteira no lugar dela: a entrada continua atrás, apagada pelo
    // véu, e o foco dela fica guardado para a volta.
    guardarFoco("tela-boot");
    // Escrito por `$("tela-auth")` e não pela variável acima, para o guarda que
    // conta transições enxergar esta: ele procura um id de tela seguido de
    // `.hidden = false`, e uma transição que ele não lê é uma transição que
    // pode perder o foco do teclado sem que nada reporte.
    $("tela-auth").hidden = false;
    repovoar($("auth-registro"), []);
    registrar(`Procurando ${endereco || AUSENTE}…`, "apagado");
  }
  registrar(tituloDaFrase(frase), "atencao");

  // Uma recusa decidida é o fim: continuar contando seria bater numa porta que
  // já respondeu, e é a única batida que o balde do servidor cobra de graça.
  esperando = !recusado;
  if (recusado) pararDeBater();
  else contarParaBater();

  // `abrirTela` só na chegada. Numa batida feita daqui o teclado já está nesta
  // tela, e devolvê-lo arrancaria de quem tivesse tabulado até a saída — a
  // notícia, essa, é anunciada nas duas.
  if (chegando) abrirTela("tela-auth", frase);
  else anunciar(frase);
  return true;
}

/**
 * O tique de um segundo da espera, ou `null` quando nada está contando.
 *
 * Um só relógio para as duas coisas — mostrar quanto falta e bater quando
 * acabar. Dois relógios seriam duas verdades sobre o mesmo instante, e a que a
 * pessoa lê é a que erraria.
 */
let contagem = null;

/** Quantos segundos faltam para a próxima batida. */
let faltam = 0;

/**
 * Se esta tela está esperando ser liberada.
 *
 * Distinta de `contagem !== null`, e a diferença é o ponto: o relógio para
 * quando ninguém está olhando, e a espera **não** acaba por isso. Sem esta
 * bandeira, minimizar a janela seria indistinguível de desistir, e voltar a ela
 * não teria o que retomar.
 */
let esperando = false;

/**
 * O número da tentativa que esta tela mandou bater, enquanto ela está no ar,
 * ou `null`.
 *
 * Só serve para uma coisa: saber, quando a resposta chega, se a tela que a
 * pediu ainda está na frente. **Um número, e não um sim** (lote W2, rodada 2
 * da revisão): com um sim, a falha de qualquer outra tentativa que voltasse
 * com a batida no ar era tomada por ela e calada. Ver `levarParaAEspera`.
 */
let batendoDaEspera = null;

/**
 * **A batida desta espera, largada**: a tentativa `tentativa` é a batida que
 * esta tela mandou, e a pessoa já saiu da espera pela porta.
 *
 * Nenhuma das duas voltas dela fala por cima da entrada que a pessoa escolheu:
 * a falha é calada em `levarParaAEspera` (lote W2), e a entrada é largada em
 * `conectar` (lote E54 da F5). A entrada largada era a que faltava: sair da
 * espera não começa outra tentativa, então a batida continuava sendo a mais
 * nova, e, admitida depois, entrava por cima da entrada que a pessoa escolheu (medido na `ajustes-v013.cjs`, `aEntradaVelhaNaoTomaATela`, passo 3).
 */
function aBatidaFoiLargada(tentativa) {
  return $("tela-auth").hidden && batendoDaEspera !== null && batendoDaEspera === tentativa;
}

/**
 * Para de contar e apaga a contagem da tela.
 *
 * Chamada de todo lugar por onde esta espera acaba — liberação, recusa e saída
 * pela porta —, porque um relógio que sobrevive à tela que o justificava bate
 * na porta de outra pessoa sem ninguém para ler a resposta.
 */
function pararDeBater() {
  if (contagem !== null) clearInterval(contagem);
  contagem = null;
  $("auth-repique").textContent = "";
}

/**
 * Recomeça a contagem para a próxima batida.
 *
 * A contagem é escrita antes do primeiro tique: um campo que nasce vazio e só
 * ganha número um segundo depois pisca a cada tentativa.
 */
function contarParaBater() {
  pararDeBater();
  if (!alguemOlhando()) {
    // Sem ninguém olhando não há batida, e a tela diz por quê em vez de ficar
    // muda: quem volta precisa saber que a espera não morreu, só parou.
    $("auth-repique").textContent = "Espera pausada. Volte para esta janela para continuar.";
    return;
  }
  faltam = SEGUNDOS_ENTRE_BATIDAS;
  escreverContagem();
  contagem = setInterval(() => {
    faltam -= 1;
    if (faltam > 0) {
      escreverContagem();
      return;
    }
    // O relógio morre antes da batida, e quem a responde é que decide se ele
    // volta: `levarParaAEspera` recomeça a contagem, `entrarNaAutenticacao` não.
    // Sem isto, uma batida lenta se sobreporia à seguinte.
    pararDeBater();
    $("auth-repique").textContent = "Entrando…";
    baterDeNovo().catch((falha) => console.warn("espera:", falha));
  }, 1000);
}

function escreverContagem() {
  $("auth-repique").textContent = `Tentando de novo em ${faltam} s`;
}

/**
 * Se esta janela está sendo olhada por alguém.
 *
 * A condição inteira desta espera automática, e o motivo é o ADR 0030. Ele
 * recusou segurar a conexão enquanto quem hospeda decide, e listou três razões;
 * a terceira é literalmente **«o caso que importa, o da janela minimizada»**.
 *
 * Bater de tempo em tempo não é o que aquele ADR recusou — cada batida conecta,
 * é recusada e desconecta, sem segurar recurso nenhum do outro lado. Mas uma
 * janela minimizada batendo na porta de um estranho a cada quinze segundos, por
 * horas, com ninguém na frente da tela para ver a resposta, é a versão de
 * cliente do mesmo defeito: gasto no servidor de outra pessoa por uma espera que
 * ninguém está esperando.
 *
 * Então a espera acompanha o olho. Quem está olhando entra sem apertar nada;
 * quem minimizou para de bater e volta a bater ao voltar.
 */
function alguemOlhando() {
  return document.visibilityState === "visible";
}

/**
 * Bate de novo, uma vez.
 *
 * Reaproveita o `conectar` da tela de entrada inteiro — mesmo endereço e mesmo
 * apelido —, e é ele quem decide para onde isto vai: admitido,
 * `entrarNaAutenticacao` segue direto para a sessão; ainda não, `levarParaAEspera` a reescreve como espera e
 * recomeça a contagem.
 *
 * **Sem credencial própria.** Este comentário dizia «mesmo convite», e a batida
 * nunca o levou: ela não passa credencial a `conectar()`. A única que
 * `conectar` anexa sozinho é a que uma recusa por apelido tomado deixou para a
 * tentativa seguinte ao mesmo alvo (`recusaDoApelido`, em `tela-boot.js`, lote
 * W da F5), que nunca é um convite gasto; a da pergunta dos MODs (lote R) só
 * vai à volta que aceita. Quem está na fila não precisa de nenhuma: o servidor
 * perdoa o segredo ausente de uma chave que já espera decisão
 * (`portaria::pedido_pendente`) ou que já foi admitida (`portaria::ja_admitido`).
 *
 * Uma batida por vez: quem a chama já parou o relógio, e só as duas saídas
 * acima o religam.
 */
async function baterDeNovo() {
  registrar("Pedindo para entrar de novo…", "apagado");
  // **O número da batida** é o que `conectar` conta antes da primeira espera
  // (`++tentativas`, cobrado pelo guarda da credencial): ele já está em
  // `tentativas` quando a chamada devolve a promessa, e a resposta só chega
  // depois. Sem alvo, `conectar` volta sem contar, e não há batida a seguir.
  const antes = tentativas;
  const batida = conectar();
  const esta = tentativas !== antes ? tentativas : null;
  batendoDaEspera = esta;
  try {
    await batida;
  } finally {
    if (batendoDaEspera === esta) batendoDaEspera = null;
  }
}

/**
 * Sai da espera pela porta por onde se entrou.
 *
 * Existe só em `espera`, e existe porque ali não há sessão: quem espera pode
 * querer outro servidor, outro apelido, ou só fechar o assunto.
 *
 * Sair para de bater. A espera é desta tela, e não do app: o pedido continua
 * guardado no servidor, que é o que o ADR 0030 garante.
 */
function voltarParaAEntrada() {
  // A bandeira antes do relógio: sair pela porta encerra a espera, e não a
  // pausa. Sem isto, voltar à janela depois de desistir recomeçaria a bater.
  esperando = false;
  pararDeBater();
  guardarFoco("tela-auth");
  $("tela-auth").hidden = true;
  $("tela-boot").hidden = false;
  voltarParaTela("tela-boot");
  esvaziarBarraDoServidor();
}

// ------------------------------------------------------------------- ligação
//
// O `#auth-botao` não tem mais ouvinte: era o ENTRAR da tela que saiu, e na
// espera ele é só o estado, desabilitado (`levarParaAEspera`).

/**
 * Se a `#tela-auth` está na frente com um pedido esperando a decisão de quem
 * hospeda — o último `connect` voltou `AdmissionPending`. É o único estado em
 * que sair pergunta antes: recusado, não há o que esperar; tentando de novo
 * (o servidor não respondeu), «nada deu errado» seria mentira.
 */
function esperaPendenteNaTela() {
  const tela = $("tela-auth");
  return !tela.hidden && tela.dataset.modo === "espera" && tela.dataset.espera === "pendente" && esperando;
}

/**
 * Sair da espera, perguntando antes quando há pedido esperando (0.19): quem
 * sai precisa saber que nada deu errado e que o pedido continua guardado.
 */
function sairDaEspera() {
  if (esperaPendenteNaTela()) perguntarAntesDeSairDaEspera("sair", voltarParaAEntrada);
  else voltarParaAEntrada();
}

$("auth-voltar").addEventListener("click", sairDaEspera);
// Apertar fora do diálogo da espera (2.0.7) é o mesmo que o botão dele: com
// pedido esperando, pergunta antes; recusada, fecha.
fecharAoClicarFora("tela-auth", () => {
  if (esperaNaTela()) sairDaEspera();
});

// Esc numa espera pendente também é tentar sair, e ganha a mesma pergunta. Fora
// dela não faz nada, como antes: a recusa sai pelo botão.
/** Se o diálogo da espera está na frente, em qualquer estado (2.0.7). */
function esperaNaTela() {
  const tela = $("tela-auth");
  return !tela.hidden && tela.dataset.modo === "espera";
}

document.addEventListener("keydown", (evento) => {
  if (evento.key !== "Escape" || evento.defaultPrevented || !esperaNaTela()) return;
  if (!$("tela-auth").contains(document.activeElement) && document.activeElement !== document.body) return;
  evento.preventDefault();
  sairDaEspera();
});

// **O foco não sai do diálogo da espera** (`aria-modal`, 2.0.7): a entrada
// continua atrás dele, e o Tab não pode cair nela.
document.addEventListener("keydown", (evento) => {
  if (evento.key !== "Tab" || !esperaNaTela()) return;
  const tela = $("tela-auth");
  const lista = [...tela.querySelectorAll("button, summary")].filter((no) => focavel(no));
  if (lista.length === 0) return;
  const primeiro = lista[0];
  const ultimo = lista[lista.length - 1];
  const ativo = document.activeElement;
  if (!tela.contains(ativo) || (evento.shiftKey && (ativo === primeiro || ativo === tela)) || (!evento.shiftKey && ativo === ultimo)) {
    evento.preventDefault();
    (evento.shiftKey ? ultimo : primeiro).focus();
  }
});

// A cabeça da sala de espera: só falta a aprovação de quem hospeda. Escrita uma
// vez; quem a mostra ou esconde é o `data-espera` (`tela-auth.css`).
$("auth-espera-rotulo").textContent = FRASES_DA_ESPERA.rotulo;
$("auth-espera-titulo").textContent = FRASES_DA_ESPERA.titulo;
$("auth-espera-nao-e-erro").textContent = FRASES_DA_ESPERA.naoEErro;

/*
 * A espera segue o olho.
 *
 * Sair da janela para a contagem; voltar a ela recomeça. `esperando` e não
 * `#auth-espera` escondido: a mesma tela serve à entrada e à espera, e só a
 * segunda tem o que retomar.
 */
document.addEventListener("visibilitychange", () => {
  if (!esperando) return;
  if (alguemOlhando()) contarParaBater();
  else pararDeBater();
});
