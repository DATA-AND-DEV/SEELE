// SEELE · a tela de entrada (`#tela-boot`).
//
// Onde você já esteve, o convite colado, e a conexão — mais hospedar aqui
// dentro, que é a mesma conexão com um servidor que este processo acabou de
// subir. Sai daqui para `#tela-auth`, que é onde o veredito da chave é lido
// antes de se entrar em sala de voz nenhuma.
//
// A coluna da esquerda é a apresentação do produto e não tem código: marca,
// três fatos, glossário. Tudo o que este arquivo move está na direita, mais a
// linha de CONEXÃO embaixo da marca. Do que o comp v2 animava nesta tela, nada
// tinha dado por trás — o `bootPct` que subia de 7 em 7 era um cronômetro de
// protótipo, e o registro de dez linhas carimbadas descrevia um stream de
// progresso que o protocolo não tem. O que esta tela move é o que ela sabe: a
// tentativa de conexão, pelo tempo real dela.

"use strict";

// Compatibilidade com o lançamento por outra versão; não é um campo da entrada.
let nomePublicoDoPedido = null;

/* `subsistemas` saiu com a sequência de boot animada da tela antiga.
 *
 * Ela acendia uma marca por subsistema enquanto a conexão andava. A leitura de
 * boot da 0.9.0 é fixa e verdadeira — diz o que o produto é, e não o que está
 * acontecendo agora —, e o andamento da conexão continua sendo dito pelo
 * `boot-etapa`, que é uma frase e não um enfeite. */

/* `convitePendente` saiu na 0.9.0.
 *
 * Ele guardava o convite lido do campo da entrada até o momento de conectar — e
 * um convite guardado é um convite que pode ser aplicado ao servidor errado, que
 * é o que o `nenhum_convite_sobrevive_a_troca_de_servidor` cobrava em cada
 * caminho de troca.
 *
 * Agora o token viaja como argumento de `conectar`, dentro da mesma chamada em
 * que foi lido. Não há o que sobreviver a nada.
 *
 * **Com duas exceções, e nenhuma troca de servidor.** A batida que para na
 * pergunta dos MODs entrega a credencial à pergunta, que a guarda só na
 * memória enquanto está aberta e a devolve à volta que aceita — para o mesmo
 * alvo (lote R da F5; ver `aceitePendente`, em `camada-mods.js`). E a recusa
 * por apelido tomado a deixa para a tentativa seguinte ao mesmo alvo (lote W;
 * ver `recusaDoApelido`, logo abaixo). */

/* `desenharVisitados` saiu com o formulário da entrada.
 *
 * A lista de visitados virou o diálogo `ONDE VOCÊ JÁ ESTEVE`, em
 * `camada-servidores.js`, e lá ela ganhou o que não tinha: o nome de quando se
 * esteve no servidor, há quanto tempo foi, e uma frase para quando está vazia. */

/* `lerConvite` e `limparConvite` saíram com o campo que liam.
 *
 * O `seele://` passou a ser aceito pelo mesmo campo que aceita o endereço, no
 * diálogo de servidores — porque as duas coisas respondem à mesma pergunta, e
 * duas caixas para ela eram duas chances de colar na errada. */


/**
 * Onde e como se entrou por último.
 *
 * `conectar()` sem argumento significa **de novo, no mesmo lugar** — é o que a
 * reconexão depois de uma queda pede, e o que a tela de fim chama. Sem esta
 * memória, aqueles caminhos teriam de carregar o endereço por conta própria, e
 * seriam três lugares guardando a mesma coisa.
 */
let ultimoAlvo = null;
let ultimoApelido = null;

/**
 * **A ligação da tentativa mais nova**, ou `null` (tarefa 28 da F7): `{ nome }`,
 * o nome de quem é chamado, como a agenda o dá, ou o código. É dele que saem o
 * «CHAMANDO ALICE…», o CANCELAR e as frases de quem liga. Da tentativa mais
 * nova, como o CONECTAR: a que outra substituiu não fala na tela.
 */
let ligacaoEmCurso = null;

/**
 * **A credencial de uma tentativa recusada pelo apelido, e o alvo dela** — lote
 * W da F5. `{ alvo, credencial }`, ou `null`.
 *
 * `NicknameTaken` vem antes de o servidor gastar o convite («o convite ficou
 * intacto», em `seele-server/src/session.rs`), e a frase manda escolher outro
 * apelido e entrar de novo. A tentativa seguinte ia sem ele: num servidor
 * fechado por convite e sem portaria, a tela dizia CREDENCIAL RECUSADA sobre um
 * convite válido, e a pessoa tinha de colar o link outra vez.
 *
 * Vive da recusa até a tentativa seguinte, **qualquer que seja**: `conectar` a
 * lê e a esquece na primeira linha que sabe o alvo, e só a leva quando o alvo é
 * o mesmo e a tentativa não trouxe credencial própria. Entrar, ser recusado de
 * novo por outro motivo, tentar outro servidor e hospedar aqui (quando o
 * servidor daqui sobe) passam todos por ali, e é isso que a esquece ao entrar,
 * ao desistir e ao trocar de alvo. Não há pergunta aberta a fechar: o que fica
 * na tela é a linha vermelha da entrada. Se a tentativa seguinte para na
 * pergunta dos MODs, a credencial passa à pergunta e morre com ela (lote R).
 * Ao fechar, vai junto com a memória da página.
 *
 * Só memória: nunca disco, nunca `localStorage`, nunca o console. O guarda
 * `a_credencial_da_tentativa_so_vai_ao_connect_e_morre_com_a_pergunta` confere
 * cada linha que a toca, e a `ajustes-v013.cjs` a procura onde ela não pode
 * estar.
 */
let recusaDoApelido = null;

/**
 * Esquece a credencial que um apelido tomado deixou. É para quem segura o
 * fechar da janela (a 21 da F7, `camada-hospedagem.js`): a página fica viva até
 * o sim, e a credencial não pode ficar com ela. Este é o único jeito de outro
 * script a esquecer sem nomeá-la, e por isso o guarda
 * `a_credencial_da_tentativa_so_vai_ao_connect_e_morre_com_a_pergunta` exige
 * que o corpo só esqueça.
 */
function esquecerARecusaDoApelido() {
  recusaDoApelido = null;
}

/**
 * **Quantas tentativas esta janela já começou** (lote W, rodada 1).
 *
 * Uma recusa por apelido só guarda a credencial se a tentativa dela ainda for
 * a mais nova. Sem isto, uma tentativa lenta recusada **depois** de outra ter
 * começado — `hospedar()` entrando no servidor daqui no meio dela, medido pela
 * revisão — guardava a credencial para uma «tentativa seguinte» que já tinha
 * acontecido, e ela ficava na memória da janela durante a sessão inteira. A
 * mesma ideia da identidade da pergunta, em `aceitarOsMods`.
 *
 * E a recusa de uma tentativa que já não é a mais nova não vai à tela (lote
 * W2): nem à pergunta dos MODs, nem à espera da portaria, nem à linha
 * vermelha. Vai ao `seele.log`. Ver o `catch` de `conectar`.
 */
let tentativas = 0;

/**
 * Se a entrada já perguntou o nome nesta execução.
 *
 * Por execução, e não por servidor: a pergunta é sobre esta máquina não ter
 * nome, e quem a fechou sem responder já decidiu. Perguntar de novo a cada
 * reconexão seria parar a reconexão atrás de uma caixa.
 */
let jaPergunteiONome = false;

/**
 * **Os passos do sucesso de uma entrada**: a geração, o desenho e a tela de
 * entrada, nesta ordem, com a resposta do `connect`.
 *
 * Um lugar só para os dois que entram: o `conectar` daqui e a «ENTRAR EM» do
 * celular, que entra pela identidade do navegador (`identidade-web.js`, da F4)
 * e recebe a resposta do mesmo `connect` em `{ ok: true, resposta }`. A
 * identidade não chama a casca, e a casca não repete estes passos (fronteira
 * fechada pela orquestradora em 10/10). **Quem chama decide se a entrada ainda
 * vale**: a tentativa que outra substituiu fica no `conectar`, antes desta
 * chamada, e aqui ela só entra.
 *
 * `nossoServidor` é do desktop: o servidor que esta janela subiu entra sem o
 * aperto. A «ENTRAR EM» não hospeda, e não o passa.
 */
function depoisDeConectar(resposta, alvo, nossoServidor = false) {
  const { snapshot, veredito, geracao } = resposta;
  // **A vista da janela é a sessão que entrou**, também quando a entrada não
  // passou pelo `invoke("connect")` desta casca (a identidade do navegador):
  // antes de desenhar, para nenhum comando de T sair carimbado para S.
  porNaVistaAEntrada(resposta);
  // Daqui em diante quem manda é `#tela-auth`: o veredito da chave é lido
  // numa tela antes de se entrar em sala de voz nenhuma, e a entrada mudou de
  // lugar junto com ele. Enquanto isso não acontece, a sessão continua
  // desenhada com o que o `connect` já devolveu — quem chegar nela não espera
  // o primeiro tique do laço de snapshot.
  // **Antes de desenhar qualquer coisa** — etapa E2. Daqui em diante todo
  // trabalho desta janela carrega este número e é recusado se ele não for
  // mais o de pé. Desenhar primeiro deixaria um instante em que a tela é da
  // sessão nova e a geração ainda é a de ninguém.
  entrarNaGeracao(geracao);
  desenhar(snapshot);
  // E de onde veio a impressão conferida, para a faixa do veredito dizer a
  // frase da origem certa. Ver `deOndeVeio`.
  const entrar = () => entrarNaAutenticacao(snapshot, veredito, alvo, nossoServidor, deOndeVeio(resposta));
  // O servidor que acabou de nascer recebe o nome, a imagem e o banner
  // escolhidos **antes** de a sessão abrir (`aparenciaDoNovo`).
  const aparencia = tomarAAparenciaDoNovo(alvo, nossoServidor);
  if (aparencia === null) {
    entrar();
    return;
  }
  aplicarAAparenciaDoNovo(aparencia).finally(entrar);
}

/**
 * De onde veio a impressão que o `connect` conferiu, e se a lista a guardou.
 *
 * O `connect` diz as duas coisas no topo da resposta, dê a entrada certo ou
 * não (`DeOndeVeio`, em `main.rs`). A conferência é a mesma para as duas
 * origens, e a frase não pode ser: uma impressão que veio do link colado
 * acusa o link quando não confere, e uma que veio da lista de servidores não
 * tem link nenhum a acusar. Quem decide a origem é o Rust, pela mesma regra da
 * impressão conferida; aqui ela só é lida.
 *
 * `aListaGuardou` é falso numa falha, em que nada é gravado.
 */
function deOndeVeio(resposta) {
  return {
    origem: resposta?.origem_da_impressao ?? null,
    aListaGuardou: resposta?.a_lista_guardou === true,
  };
}

/**
 * **A entrada de uma tentativa que outra substituiu, largada** (pendência 58,
 * item 54; lote E54 da F5).
 *
 * Uma tentativa lenta que **entra** depois de outra começar tomava a tela da
 * mais nova: a revisão do lote W2 mediu a velha voltando 1,2 s depois de o
 * `hospedar()` ter entrado, e reabrindo `#tela-auth` com o endereço dela por
 * cima da sessão, com a geração da sessão de volta à dela. Agora ela não toca
 * na tela: nem a geração, nem o desenho, nem a autenticação.
 *
 * **E a sessão dela é solta no Rust**, pela geração que o `connect` devolveu
 * (`soltar_a_entrada`, em `main.rs`). Quando a mais nova já chegou ao
 * `connect`, o Rust nem deixa a velha entrar: ela volta recusada como
 * substituída, e cai no ramo dela no `catch`. Mas a nova pode estar entre o
 * começo (`++tentativas`) e o `connect` dela — no `conferir_esta_versao`, por
 * exemplo —, e aí a velha entra com a geração ainda de pé. Sem soltá-la, a
 * conexão dela ficava no slot sem tela, e a nova recebia `AlreadyConnected`.
 * O Rust só solta se aquela geração ainda é a de pé: um pedido atrasado não
 * derruba a sessão de ninguém.
 *
 * **E a batida de uma espera que a pessoa largou** (`aBatidaFoiLargada`):
 * sair da espera não começa outra tentativa, e a batida admitida depois
 * reabria `#tela-auth` em aperto de mão por cima da entrada que a pessoa
 * escolheu. `porque` diz qual das duas, no registro.
 *
 * Vai ao `seele.log` como aviso, com o alvo e a geração, e **sem a
 * credencial**: o alvo é o desta chamada, e a credencial não passa por aqui.
 */
function largarAEntrada(alvo, geracao, porque) {
  registrarNoAnfitriao(
    "entrada",
    `a tentativa a ${alvo} entrou depois de largada (${porque}), e a tela não a mostra: a sessão dela (geração ${geracao}) é solta`,
    "aviso",
  );
  invoke("soltar_a_entrada", { geracao }).catch((falha) =>
    console.warn("soltar_a_entrada:", falha),
  );
}

async function conectar(alvo, apelido, credencial, linkColado = null, ligacao = null, pelaJanela = null) {
  // `pelaJanela`: os ganchos do modal do `+` da trilha (`ganchosDoModal`, em
  // `camada-servidores.js`), quando a tentativa saiu de lá, por cima de uma
  // sessão. Ele é avisado antes de a sessão nova tomar a tela, e diz a recusa
  // simples dentro dele; o resto desta função não muda.
  // O `seele://` colado, quando esta tentativa veio de um. Como a credencial,
  // **não** é lembrado: ele pode levar o convite de uso único, e só serve à
  // recusa por versão desta tentativa (`entrarPelaRecusa`).
  ultimoAlvo = alvo ?? ultimoAlvo;
  ultimoApelido = apelido ?? ultimoApelido;
  // A credencial — o token do convite, ou a senha do servidor: as duas viajam
  // no mesmo `join_secret` — **não** é lembrada aqui: um convite de uso único
  // vale uma vez, e reenviá-lo numa reconexão seria gastar de novo o que já foi
  // gasto.
  //
  // **A volta da mesma tentativa não é uma reconexão** (lote R da F5). Quando
  // a batida para na pergunta dos MODs, o servidor recusou **antes** de gastar
  // o convite (`d0b98b9c`, da F1), e a volta que aceita precisa dele: sem ele,
  // num servidor fechado por convite e sem portaria, ela recebia CREDENCIAL
  // RECUSADA. Por isso a credencial desta chamada vai para a pergunta, e só
  // para ela, no `catch` abaixo — e quem a devolve é `aceitarOsMods`.
  if (!ultimoAlvo) {
    // Sem lugar nenhum a que voltar: quem chegou aqui apertou reconectar antes
    // de ter entrado em algum lugar, e o diálogo é onde se escolhe.
    abrirServidores().catch((falha) => console.warn("abrir servidores:", falha));
    return;
  }
  alvo = ultimoAlvo;
  // **A credencial que um apelido tomado deixou** (lote W da F5): só a uma
  // tentativa ao mesmo alvo e sem credencial própria, e esquecida aqui, antes
  // de qualquer espera, para toda tentativa. Ver `recusaDoApelido`.
  if (recusaDoApelido?.alvo === alvo) credencial ??= recusaDoApelido.credencial;
  recusaDoApelido = null;
  const esta = ++tentativas;
  ligacaoEmCurso = ligacao;
  mostrarCancelar();
  // **O apelido desta máquina, quando esta chamada não trouxe um.**
  //
  // Ele era `ultimoApelido ?? ""`, e o `ultimoApelido` só existe depois de
  // alguém ter conectado a algum lugar nesta execução. Quem escreve o nome no
  // perfil da tela inicial e aperta `HOSPEDAR AQUI` não passou por lugar
  // nenhum: `hospedar` chama `conectar()` sem argumento, e o servidor recebia
  // vazio. «Coloquei meu nome no Windows na tela inicial e hospedei, o server
  // não puxou meu nome.»
  //
  // Aqui e não em `hospedar` porque aqui é o único lugar por onde **toda**
  // conexão passa — hospedar, reconectar, a trilha, o diálogo de conhecidos. O
  // diálogo já fazia esta leitura sozinho, e era a única porta que a fazia.
  apelido = (ultimoApelido ?? "").trim();
  if (apelido === "") {
    try {
      apelido = ((await invoke("apelido_local")) ?? "").trim();
    } catch (falha) {
      console.warn("apelido_local:", falha);
    }
  }
  // **Uma tentativa que outra já substituiu desiste aqui, antes de mexer no
  // CONECTAR** (lote W2, rodada 2 da revisão). Daqui até o `connect` a entrada
  // apaga o botão duas vezes — para a pergunta do nome e para a travessia —,
  // e só a tentativa mais nova o devolve. Uma velha que apagasse o botão
  // depois de a nova o ter devolvido o deixava apagado para sempre (medido
  // pela revisão: a velha parada na pergunta do nome, a nova entrando pelo
  // HOSPEDAR AQUI). E ela não pergunta o nome por cima da nova, nem chama um
  // `connect` que voltaria `AlreadyConnected` ou revogaria a geração da nova.
  // A conferência vem depois de cada espera e antes de cada apagar: entre as
  // duas, nada mais roda. Vai ao `seele.log`, como a recusa dela no `catch`.
  if (esta !== tentativas) {
    registrarNoAnfitriao(
      "entrada",
      `a tentativa a ${alvo} desistiu antes da pergunta do nome: outra começou enquanto ela lia o apelido desta máquina`,
      "aviso",
    );
    return;
  }
  // **Sem nome nenhum, a primeira entrada desta execução pergunta antes.**
  //
  // Quem nunca se nomeou entrava calado com o nome tirado da chave, e só o
  // descobria na lista dos outros. Quem chega por link é o caso comum: o app
  // abre e conecta sem passar pela tela inicial, onde mora o perfil.
  //
  // Só aqui, com os dois vazios — o desta visita e o desta máquina —, e só uma
  // vez por execução: a reconexão depois de uma queda e a batida automática da
  // espera também passam por aqui, e não podem parar atrás de uma caixa. Quem
  // fecha sem responder entra com o nome tirado da chave, como antes — e a
  // caixa diz isso enquanto ainda está aberta (`perguntarONome`).
  //
  // **CONECTAR apagado enquanto ela está aberta.** Com Tab e Enter ele abria uma
  // segunda entrada por baixo da caixa — que já não perguntava, porque a marca
  // estava posta, e entrava com o nome vazio. Volta a valer no `finally`, e logo
  // abaixo, sem `await` no meio, a entrada o apaga de novo até o `connect`
  // responder. **Só se esta tentativa ainda é a mais nova** (lote W2, rodada 2
  // da revisão): o HOSPEDAR AQUI continua alcançável por baixo da caixa, e uma
  // nova que começou com ela aberta e ainda anda é a dona do botão — reacendê-lo
  // aqui seria abrir uma terceira entrada por baixo dela.
  if (apelido === "" && !jaPergunteiONome) {
    jaPergunteiONome = true;
    $("botao-conectar").disabled = true;
    try {
      apelido = await perguntarONome();
    } finally {
      if (esta === tentativas) $("botao-conectar").disabled = false;
    }
  }
  // A mesma conferência depois da pergunta do nome: a caixa espera a pessoa,
  // e a nova pode ter começado e terminado enquanto ela estava aberta.
  if (esta !== tentativas) {
    registrarNoAnfitriao(
      "entrada",
      `a tentativa a ${alvo} desistiu depois da pergunta do nome: outra começou enquanto a caixa estava aberta`,
      "aviso",
    );
    return;
  }
  // **Lembrado só quando é escolha de alguém**, e esta ordem é o conserto de
  // um defeito de campo que não tinha saída.
  //
  // A linha morava depois do recurso logo abaixo, e guardava o recurso junto.
  // O efeito: quem chegava sem nome escolhido tentava entrar como `pessoa`,
  // era recusada porque o nome já era de outra chave, ia ao perfil, escrevia o
  // nome de verdade e gravava — e a tentativa seguinte lia este cache, achava
  // `pessoa` guardado aqui, e **nunca mais consultava o perfil**. O nome novo
  // ficava gravado no disco sem nunca sair da máquina. A pessoa trocava de
  // apelido quantas vezes quisesse e recebia sempre a mesma recusa, num
  // servidor com cinco nomes — e a única saída era fechar o app, porque este
  // `let` só morre com ele.
  //
  // Um recurso não é escolha de ninguém e não tem o que fazer aqui. O cache
  // continua guardando o que **veio** de escolha: o apelido daquela visita que
  // o diálogo de conhecidos passa, e o da sessão que a troca de servidor passa.
  if (apelido !== "") ultimoApelido = apelido;
  // **O vazio segue para o Rust, que é quem sabe derivar um nome desta
  // máquina.** Ver `connect` no `main.rs`: o recurso deixou de ser a palavra
  // `pessoa`, igual para todo mundo e por isso garantida de colidir com a
  // segunda pessoa sem nome, e passou a ser `pessoa-` mais quatro caracteres da
  // impressão da chave daqui. A casca não tem essa impressão, e pedi-la por IPC
  // só para montar uma palavra seria uma volta a mais para chegar no mesmo.
  // **Os valores chegam por argumento desde a 0.9.0.**
  //
  // Eles vinham de dois campos desta tela, e a comp tirou os dois: o endereço
  // foi para o diálogo de servidores conhecidos, e o apelido para o perfil, que
  // o grava nesta máquina. Manter os campos escondidos só para carregá-los
  // seria guardar estado numa marcação que ninguém vê — e um campo invisível é
  // onde um valor errado sobrevive sem ser notado.
  const botao = $("botao-conectar");
  const erro = $("boot-erro");

  botao.disabled = true;
  erro.hidden = true;
  // A linha de CONEXÃO reporta enquanto a conexão acontece. Dura o tempo real
  // dela: `specs/06-clientes-gui.md` chama animação decorativa que atrasa o
  // usuário de falha de design.
  // A linha de etapa nasce vazia a cada tentativa: a de uma conexão anterior
  // descreveria uma travessia que já acabou.
  mostrarEtapa(null);

  try {
    // ADR 0046: entrar é um ato, e a lista de revogação vale para esta versão
    // também. À parte porque o erro do `connect` é o da FFI; a recusa cai no
    // mesmo `catch` de baixo, com a frase dela.
    await invoke("conferir_esta_versao");
    // A entrada traz duas coisas: a tela, e o que a chave deste servidor acabou
    // de ser. A segunda vem do mesmo `connect` porque é lá que ela é decidida —
    // um ouvinte inscrito depois chegaria sempre tarde.
    const resposta = await invoke("connect", {
      server: alvo,
      nickname: apelido,
      // Sempre com áudio. A caixa de «entrar com áudio» saiu com a tela antiga,
      // e quem não quer falar tem o microfone mudo no operador — que é
      // reversível, e é o que se procura quando se muda de ideia. Uma sessão
      // aberta sem áudio não ganha voz sem sair e entrar de novo.
      audio: true,
      // O token do convite, quando o link trouxe um. `join_secret` do outro
      // lado: a ponte do Tauri converte para camelCase. A confirmação de
      // identidade do mesmo link não passa por aqui: ela ficou no Rust, que é
      // quem confere.
      joinSecret: credencial ?? null,
      // A senha do diálogo, e se é para guardá-la depois de entrar; `null` num
      // convite. Quem guarda, e onde, é o outro lado.
      lembrarSenha: credencial != null && lembrarASenha?.alvo === alvo ? lembrarASenha.sim : null,
      // Qual tentativa desta janela é esta. O Rust a devolve em cada etapa da
      // chegada (`ConnectStageChanged.tentativa`), e o ouvinte de baixo mostra
      // só as da mais nova (item 52 da pendência 58).
      tentativa: esta,
    });
    // **A tentativa que outra substituiu não entra na tela** (pendência 58,
    // item 54; lote E54 da F5), nem a batida de uma espera que a pessoa largou
    // (`aBatidaFoiLargada`, em `tela-auth.js`). Num lugar só, antes do
    // primeiro passo do sucesso: ver `largarAEntrada`.
    if (esta !== tentativas || aBatidaFoiLargada(esta)) {
      largarAEntrada(alvo, resposta?.geracao, esta !== tentativas ? "outra a substituiu" : "a pessoa saiu da espera");
      return;
    }
    // **Este `connect` é para o servidor que esta janela hospeda?** (tarefa 18
    // da F7). Se for, a `#tela-auth` não para ninguém: ela existe para o
    // momento TOFU do ADR 0003 — quem chega ao servidor de outra pessoa olha a
    // impressão antes de entrar —, e aqui a chave a conferir é a nossa contra a
    // nossa. «Se eu vou hospedar o server, por que preciso ir pra tela onde
    // mostra entrar no servidor?» Um pedágio que não decide nada ensina a
    // atravessar sem ler.
    //
    // **Quem responde é a chave, e não o endereço.** Foi um sim solto, que
    // vazava para a conexão seguinte; depois, o endereço que esta janela subiu,
    // que um dia volta a ser de outra máquina na mesma rede. O `onde_estou`
    // compara a impressão que este aperto de mão conferiu com a do servidor
    // guardado: o mesmo endereço com outra chave confere, e uma tentativa de
    // hospedar que falhou não dispensa nada na seguinte, que pergunta de novo.
    // No navegador, que não hospeda, a ponte recusa, e a resposta é «não».
    const nossoServidor = (await invoke("onde_estou").catch(() => null)) === "Guardado";
    // **A mesma conferência depois da pergunta**, como depois de cada espera
    // desta entrada (lote W2): uma tentativa nova pode ter começado enquanto
    // ela voltava, e entre esta conferência e o `depoisDeConectar` não há
    // espera nenhuma (F5 e F8).
    if (esta !== tentativas || aBatidaFoiLargada(esta)) {
      largarAEntrada(alvo, resposta?.geracao, esta !== tentativas ? "outra a substituiu" : "a pessoa saiu da espera");
      return;
    }
    pelaJanela?.entrou();
    lembrarASenha = null;
    // Entrou: o diálogo da senha, se esta entrada saiu dele, terminou.
    fecharAPortaDaSenha();
    depoisDeConectar(resposta, alvo, nossoServidor);
  } catch (falha) {
    // `connect` responde por `FalhaDaEntrada` (em `main.rs`): o erro de sempre
    // **mais a trilha**, e mais de onde veio a impressão conferida. Quem escreve
    // a frase quer o erro e a origem; a trilha vai para o console, que é onde
    // alguém que está investigando a procura — «o primeiro deu prazo esgotado
    // em 4 s, o quarto recusou» é o dado que faltou quando o teste de campo das
    // duas casas falhou.
    //
    // O `?? falha` não é zelo: `analisar_convite` e o `AlreadyConnected` deste
    // mesmo comando respondem com o enum cru, e a mesma função lê os dois.
    // **O servidor já tem sessão aberta nesta janela** (2.0.3, defeito do dono
    // de 04/12: cada clique no cartão de um servidor conectado abria mais uma
    // conexão a ele). O Rust não abre outra e diz qual é a aberta (`ja_aberta`,
    // em `main.rs`), pela identidade do servidor e não pelo texto: o cartão, o
    // `seele://`, o campo e o convite chegam todos aqui. A janela volta para
    // ela, como o VOLTAR, sem frase de recusa; o `finally` devolve o CONECTAR.
    // Só a tentativa mais nova mexe na vista.
    if (falha?.ja_aberta != null) {
      if (esta === tentativas) voltarASessaoAberta(falha.ja_aberta, alvo, pelaJanela);
      return;
    }
    const motivo = falha?.error ?? falha;
    if (Array.isArray(falha?.trail) && falha.trail.length > 0) {
      console.warn("chegada:", falha.trail);
    }
    // **Um apelido que o servidor recusou não é lembrado** (lote W da F5).
    // A frase manda escolher outro e entrar de novo, e o lugar de escolher é o
    // perfil. Com o recusado em `ultimoApelido`, a tentativa seguinte não lia
    // mais o perfil, e o nome novo ficava gravado sem sair da máquina — o
    // relato do `d084cfb4`, agora com um nome que alguém escolheu. E o
    // apelido grande demais, que a FFI recusa antes de discar (lote C55).
    if (motivo?.Refused?.reason === "NicknameTaken" || motivo?.ApelidoGrandeDemais) {
      ultimoApelido = null;
      // E a credencial desta tentativa fica para a seguinte a este alvo — o
      // `alvo` desta chamada, e não o `ultimoAlvo`, pela razão do lote R logo
      // abaixo —, se a seguinte ainda não começou. Ver `recusaDoApelido` e
      // `tentativas`.
      if (credencial != null && esta === tentativas) recusaDoApelido = { alvo, credencial };
    }
    // Uma batida que ficou pendente na portaria tem tela própria (ADR 0030), e
    // uma falha da tentativa mais nova que chega enquanto essa tela está na
    // frente pertence a ela: `#boot-erro` estaria escondido atrás.
    // `levarParaAEspera` responde se tratou a falha, e só o que sobra vira a
    // linha vermelha daqui. A de uma tentativa que outra já substituiu não vai
    // a nenhuma das duas: ver o ramo dela, logo abaixo.
    // A pergunta dos MODs tem tela própria — ADR 0045 —, e ela é uma pergunta
    // e não uma falha: a lista chega inteira no erro, e o que falta é a pessoa
    // ler e responder. Antes desta linha o que acontecia era uma frase
    // vermelha terminando em «a tela ainda não existe neste app», e o servidor
    // ficava inentrável. A frase sobreviveu à tela e só deixou de mentir no
    // lote W2 da F5; hoje nenhuma recusa da tentativa mais nova chega a ela,
    // porque toda `ModsNaoAceitos` dela vem para cá. Ver `fraseDeErro`.
    //
    // A credencial desta tentativa vai junto, e é o único lugar para onde ela
    // vai: a pergunta a guarda enquanto está aberta e a esquece ao fechar.
    //
    // **Com o `alvo` desta chamada, e não com o `ultimoAlvo`** (lote R, rodada
    // 1). O `ultimoAlvo` é da janela: `hospedar()` o reescreve, e HOSPEDAR
    // AQUI não fica apagado enquanto este `connect` anda. A revisão mediu a
    // troca no meio da batida: a pergunta guardava o alvo novo, e a volta
    // levava o convite deste servidor a outro.
    //
    // **E só a tentativa mais nova abre a pergunta** (lote W, re-revisão da
    // rodada 1). Uma que outra já substituiu — o `hospedar()` entrando no
    // servidor daqui enquanto ela andava — abria a pergunta por cima da sessão,
    // com o convite deste servidor dentro, e aceitar o mandaria a um servidor
    // que a pessoa já deixou. Abrir sem a credencial seria o mesmo modal por
    // cima da sessão, para um sim que não entra.
    //
    // **E a tentativa que outra substituiu não fala em lugar nenhum da tela**
    // (lote W2 da F5). A mais nova está em curso, ou já entrou, e é ela que
    // fala. A recusa da velha caía na linha vermelha da entrada — a pelos MODs
    // com a frase que dizia que a tela de aceite não existe, visível enquanto
    // a nova andava, e lida por quem desconectava da sessão em que a nova
    // entrou — e, com a espera da portaria na frente, tomava o lugar da frase
    // dela. A pela portaria abria a espera por cima da sessão. Vale para toda
    // recusa, e não só para a dos MODs: nenhuma é sobre o lugar em que a
    // pessoa está agora.
    //
    // **E ela não some sem rastro**: vai ao `seele.log`, com o alvo e o
    // motivo, pela mesma porta que a janela usa para o que ela sabe e a tela
    // não mostra (`registrarNoAnfitriao`, em `base.js`). Como aviso, que é o
    // nível que o filtro de produção escreve. O motivo é o erro como a ponte o
    // mandou: o `connect` nunca devolve a credencial nele.
    if (esta !== tentativas) {
      const dito = motivo instanceof Error ? String(motivo) : JSON.stringify(motivo);
      registrarNoAnfitriao(
        "entrada",
        `a tentativa a ${alvo} voltou recusada depois que outra a substituiu, e a tela não a mostra: ${dito}`,
        "aviso",
      );
    } else if (pelaJanela?.recusou(motivo, () => fraseDeErro(motivo, apelido, deOndeVeio(falha)))) {
      // A frase ficou no modal, e a sessão de onde ele abriu continua na
      // frente. Quando o modal responde `false`, ele já levou à entrada (sem
      // sair de sessão nenhuma), e a recusa segue pelos ramos de baixo.
    } else if (levarParaOAceiteDeMods(motivo, alvo, credencial ?? null)) {
      // Nada de linha vermelha: quem manda agora é o diálogo. A senha passou,
      // e o diálogo dela, se estava aberto, deu a vez.
      fecharAPortaDaSenha();
    } else if (levarParaAEspera(motivo, ultimoAlvo ?? "", esta)) {
      // A espera tem diálogo próprio; a senha, se foi ela que levou até lá,
      // passou.
      fecharAPortaDaSenha();
    } else {
      const dizerAFalha = () => {
        erro.hidden = false;
        // O apelido que esta tentativa mandou, para a recusa por nome tomado
        // poder dizer **qual** nome foi recusado, e de onde veio a impressão,
        // para a recusa por ela acusar o link ou a lista. Ver `fraseDeErro`.
        erro.textContent = fraseDeErro(motivo, apelido, deOndeVeio(falha));
        // **Numa ligação, a frase de quem liga**, com o nome de quem foi chamado
        // (tarefa 28 da F7; spec de 23/09, «Erros e frases»). O que não é dela
        // fica com a frase de sempre, logo acima.
        if (ligacao) {
          erro.textContent =
            fraseDaLigacao(motivo, ligacao.nome, falha?.trail) ?? erro.textContent;
        }
      };
      // **Um código sem sala recua para a conversa direta** (ADR 0068), e só
      // se ela também não achar ninguém a frase da sala aparece: a de uma
      // tentativa que outra já substituiu, não.
      const recuou = recuarParaAConversaDireta(alvo, apelido, motivo, () => {
        if (esta === tentativas) dizerAFalha();
      });
      if (!recuou && !ligacao && motivo?.Refused?.reason === "CredentialRejected") {
        // **A credencial recusada abre o diálogo da senha** (1.1.1; diálogo
        // desde a 2.0.7), e não a linha vermelha: pedir senha não é erro de
        // quem entrou. Numa ligação pelo código não: a sala pessoal não tem
        // senha. O começo do diálogo depende do que esta entrada levou.
        pedirASenhaNaEntrada({ alvo, apelido }, levouSegredo(falha, credencial), falha?.porta);
      } else if (!recuou) {
        // A recusa é outra: o diálogo da senha, se estava aberto, sai, e a
        // frase dela fala na entrada.
        fecharAPortaDaSenha();
        dizerAFalha();
        // **O caminho de quem não conectou por causa de rede** (lacuna 8 da
        // análise para a 1.0): debaixo da frase, o TESTAR A CONEXÃO. Depois de a
        // frase estar escrita, porque a oferta guarda a frase com que nasceu.
        // Numa ligação pelo código não há oferta: o teste mede pelo convite de
        // um servidor, e quem liga por código não tem um para colar lá.
        oferecerOTesteNaEntrada(ligacao ? null : motivo);
        // **O servidor fala outra versão, e o launcher a abre** (tarefa 13 da
        // F6, passo 5). A frase fica, porque diz o que houve; a pergunta vem
        // junto, porque diz o que dá para fazer. Sem esperar: a pergunta é da
        // pessoa, e esta tentativa termina agora, devolvendo o CONECTAR.
        entrarPelaRecusa(motivo, linkColado).catch((f) => console.warn("entrar pela recusa:", f));
      }
    }
  } finally {
    // **Só a tentativa mais nova devolve o CONECTAR** (lote W2 da F5). A que
    // outra já substituiu terminava e o reacendia com a nova ainda andando, e
    // um clique ali abria uma terceira entrada por baixo dela.
    //
    // **E só a mais nova o apaga** (rodada 2 da revisão): a velha desiste
    // antes de cada apagar, logo depois de cada espera. Com as duas regras, o
    // botão só fica apagado enquanto a tentativa mais nova anda, e a última a
    // começar sempre termina por um caminho que o devolve — este `finally`, ou
    // o da pergunta do nome quando ela falha ali. Até a primeira rodada, a
    // velha ainda o apagava depois de a nova o ter devolvido, e ele ficava
    // apagado sem dono: a revisão mediu, com a velha parada na pergunta do nome.
    if (esta === tentativas) botao.disabled = false;
    // A ligação acabou com a tentativa, de um jeito ou de outro.
    if (esta === tentativas) {
      ligacaoEmCurso = null;
      mostrarCancelar();
    }
    // A travessia acabou, de um jeito ou de outro. O que sobra na tela é o
    // veredito ou o erro, e não o último candidato tentado.
    //
    // **E só a mais nova apaga a linha** (item 52 da pendência 58): a da velha
    // apagava a etapa da nova enquanto ela andava. Um mecanismo só, pela
    // identidade da tentativa (`0975f08a`): esta linha, e o filtro do ouvinte
    // de baixo, que mostra só as etapas que voltam com a tentativa mais nova.
    // Provas: `tools/roteiros/etapa-da-tentativa.js` e os três casos de
    // `aLinhaDeEtapaEDaMaisNova`, na `ajustes-v013.cjs`.
    if (esta === tentativas) mostrarEtapa(null);
  }
}

/**
 * **Volta para a sessão que já é do servidor pedido** (`ja_aberta` do
 * `connect`), em vez de abrir outra. O modal do `+` fecha como numa entrada.
 */
function voltarASessaoAberta(sessao, alvo, pelaJanela) {
  registrarNoAnfitriao("entrada", `${alvo} já tem sessão aberta nesta janela: a vista voltou para ela`, "info");
  pelaJanela?.entrou();
  if (typeof verSessao === "function") {
    verSessao(sessao).catch((falha) => console.warn("ver sessão:", falha));
  }
}

/**
 * Escreve onde a chegada está, ou apaga a linha.
 *
 * `null` esconde: uma linha vazia e visível empurra o formulário para baixo a
 * cada tentativa, e um `role="status"` vazio é anunciado como nada.
 */
function mostrarEtapa(frase) {
  const linha = $("boot-etapa");
  if (frase === null) {
    linha.hidden = true;
    linha.textContent = "";
    return;
  }
  // Visível primeiro, escrita depois: um `role="status"` escondido no instante
  // em que o texto muda não é anunciado. É a mesma ordem da faixa de veredito.
  linha.hidden = false;
  linha.textContent = frase;
  // E no segundo passo da caixa de hospedando, quando ela está na frente.
  etapaDeHospedar(frase);
}

// As etapas da chegada, enquanto ela acontece.
//
// Chegam pelo mesmo canal de sempre, e são o único evento da lista que existe
// **antes** de haver sessão: a FFI recebe a ponte antes de bloquear no aperto
// de mão (`Connection::connect_watching`). Sem isto o spinner desta tela era mudo, e
// quando o teste de campo das duas casas falhou ninguém soube dizer em que
// ponto — quatro candidatos eram tentados em série atrás dos três blocos.
listen("seele://event", (evento) => {
  const payload = evento.payload;
  if (!payload || typeof payload !== "object" || !payload.ConnectStageChanged) return;
  // Só com a tela de entrada na frente. Uma reconexão futura que publicasse
  // etapas escreveria numa tela escondida atrás da sessão.
  if ($("tela-boot").hidden) return;
  // **Só as da tentativa mais nova** (item 52 da pendência 58). A geração, no
  // Rust, descarta as da velha só a partir do `connect` da nova; antes dele —
  // o apelido, a pergunta do nome, o `conferir_esta_versao` — elas ainda
  // chegavam, e a tela as dizia como se fossem da nova. A etapa traz a
  // tentativa que o `connect` recebeu; a que vem sem ela é de quem não passou
  // por `conectar`, e aparece como antes. A velha que só chega ao `connect`
  // depois de a nova começar leva a ele a tentativa dela, e cai aqui também.
  const { tentativa } = payload.ConnectStageChanged;
  if (tentativa != null && tentativa !== tentativas) return;
  // Numa ligação, o `Tocando` diz quem está sendo chamado (tarefa 28 da F7).
  mostrarEtapa(
    (ligacaoEmCurso
      ? fraseDaEtapaDaLigacao(payload.ConnectStageChanged.stage, ligacaoEmCurso.nome)
      : null) ?? fraseDeEtapa(payload.ConnectStageChanged.stage),
  );
});

/**
 * **O CANCELAR de quem está chamando alguém** (tarefa 28 da F7; spec de 23/09,
 * «Do lado de quem liga», 5): à vista enquanto uma ligação anda, desde a
 * pergunta ao ponto de encontro até alguém atender. Ele larga a chegada inteira
 * (`cancelar_ligacao`), e quem toca do outro lado vê a ligação cancelada.
 */
function mostrarCancelar() {
  const botao = $("boot-cancelar-ligacao");
  botao.hidden = ligacaoEmCurso === null;
  botao.disabled = false;
}

$("boot-cancelar-ligacao").addEventListener("click", () => {
  $("boot-cancelar-ligacao").disabled = true;
  invoke("cancelar_ligacao").catch((falha) => console.warn("cancelar_ligacao:", falha));
});

/**
 * Diz até onde o link recém-criado chega, embaixo dele.
 *
 * O `alcance` é o degrau da escada do ADR 0022 em que o servidor parou, como
 * nome estável — `PortaNoRoteador`, `FuroDeNat`, `Ipv6Direto`, `RedeLocalOuVpn`
 * ou `SoRedeLocal` —, e a frase mora no `FRASES`, que é onde moram todas.
 *
 * Só os degraus que **não** alcançam de fora ganham destaque, e são os únicos
 * que precisam: os outros são boas notícias, e uma boa notícia gritada vira
 * ruído que se aprende a ignorar — inclusive no dia em que a notícia for ruim.
 *
 * `RedeLocalOuVpn` conta como perto: quem hospeda com uma VPN de navegação
 * ligada tem um endereço que parece alcançar o mundo e não aceita ninguém.
 */
/** O degrau do último convite, para o link do navegador dizer o mesmo. */
let alcanceDoConvite = null;

function mostrarAlcance(
  alcance,
  portaRecusada,
  encontroRecusado,
  firewall,
  portaNaoCanonica,
) {
  const onde = $("convite-alcance");
  const frase = fraseDeErro(alcance);
  // O link do navegador vem do mesmo servidor: com ele só em 127.0.0.1, a
  // frase do link também diz «nesta máquina» (`camada-portaria.js`).
  alcanceDoConvite = alcance;
  const soPerto = alcance === "SoRedeLocal" || alcance === "RedeLocalOuVpn" || alcance === "SoEstaMaquina";

  // **O resumo num nó próprio, e não num texto solto ao lado dos detalhes** —
  // U13.
  //
  // «O resumo concatena frases ("outro.o roteador…").» Visualmente as partes
  // estavam separadas — os detalhes são `display: block` —, mas o `<p>` tinha
  // um nó de texto e três `<span>` irmãos, e o nome acessível de um elemento é
  // a concatenação do texto dele. Quem lê por leitor de tela ouvia as quatro
  // frases coladas, sem pausa entre a última palavra de uma e a primeira da
  // seguinte.
  //
  // Com o resumo num `<span>` de bloco como os outros, cada parte é um nó, e a
  // árvore de acessibilidade tem a mesma divisão que a tela.
  onde.replaceChildren();
  const resumo = document.createElement("span");
  resumo.className = "convite-alcance-resumo";
  resumo.textContent = frase;
  onde.append(resumo);
  onde.classList.toggle("convite-alcance-curto", soPerto);
  onde.classList.toggle("convite-alcance-longe", !soPerto);

  // Por que cada degrau de cima não deu, quando chegou a ser tentado. Vai
  // embaixo e menor: é a pista de quem for investigar, não a mensagem de quem
  // só quer mandar o link. São duas linhas e não uma porque numa casa em que
  // nem o roteador abriu a porta nem o ponto de encontro respondeu são **duas**
  // informações, e quem for investigar precisa das duas.
  //
  // **Sem rótulo colado na frente**, e isto foi conserto: cada frase já se
  // nomeia — as quatro do roteador dizem «roteador» e as do encontro dizem
  // «ponto de encontro». Um `o roteador respondeu:` aqui produziu, numa tela de
  // verdade, «o roteador respondeu: o roteador respondeu, e o endereço dele…».
  // O rótulo só parecia necessário porque quem o escreveu não estava lendo a
  // frase que ele ia prefixar.
  // **A parede vem antes, e não é detalhe.**
  //
  // Os dois motivos abaixo explicam por que o link não chega tão longe quanto
  // poderia. Este explica por que ele não chega a lugar nenhum: a regra de
  // firewall desta máquina nomeia um programa que não é o que está escutando,
  // então nem quem está na mesma rede entra.
  //
  // Medido numa máquina de verdade: o anfitrião subia anunciando furo de NAT, e
  // quem estava na mesma LAN batia três vezes sem entrar. A escada dizia até
  // onde o link ia; nada dizia que a porta estava fechada atrás dela. O relato
  // foi «teste em LAN não funciona».
  //
  // Desde a D-sala-1 (15/10) ela vem do leitor do Rust com o motivo: a frase diz
  // o que fazer, e o botão só aparece quando resolve (`abrir_resolve`).
  if (firewall) {
    const parede = document.createElement("span");
    parede.className = "convite-alcance-parede";
    parede.textContent = firewall.frase;
    onde.append(parede);

    // **E o botão que resolve — só quando resolve.**
    //
    // O instalador cria a regra por padrão (a caixa nasce marcada); este botão
    // é para o que sobra dele: quem a desmarcou, a regra que alguém apagou. Ele
    // libera o SEELE **instalado**, e por isso não aparece na cópia portátil
    // nem no bloqueio do Windows, onde não muda nada — a frase diz o que fazer
    // no lugar dele. O Windows pergunta uma vez, e a regra nasce.
    if (firewall.abrir_resolve) {
      const abrir = document.createElement("button");
      abrir.type = "button";
      abrir.className = "convite-alcance-conserto";
      abrir.textContent = "Permitir conexões de fora";
      abrir.title = "O Windows vai pedir sua permissão uma vez.";
      abrir.addEventListener("click", async () => {
        abrir.disabled = true;
        abrir.textContent = "Esperando o Windows…";
        try {
          await invoke("abrir_a_porta_no_firewall");
          // Relido e não presumido: quem responde se a regra existe é o Windows,
          // e o botão que se declara vitorioso é o mesmo defeito do atualizador
          // que fechava o app sem saber se instalou.
          parede.textContent =
            "Pronto. Mande o convite de novo: agora as pessoas conseguem entrar.";
          abrir.remove();
        } catch (falha) {
          abrir.disabled = false;
          abrir.textContent = "Permitir conexões de fora";
          parede.textContent = fraseDeErro(falha);
        }
      });
      onde.append(abrir);
    }
  }

  for (const motivo of [portaRecusada, encontroRecusado, portaNaoCanonica]) {
    if (!motivo) continue;
    const detalhe = document.createElement("span");
    detalhe.className = "convite-alcance-detalhe";
    detalhe.textContent = "\n" + motivo;
    onde.append(detalhe);
  }

  onde.hidden = false;
}

/**
 * Vira anfitrião: sobe o servidor dentro deste app e entra nele.
 *
 * Duas etapas de propósito. `hospedar` põe o servidor de pé e devolve o link;
 * conectar é o caminho de sempre, com o endereço que ele devolveu. Um servidor
 * hospedado aqui e um do outro lado do mundo entram pela mesma porta.
 */
/**
 * Se um `hospedar()` está em curso. **Um por vez** (0.19): o HOSPEDAR AQUI fica
 * apagado, mas a tela ANTES DE HOSPEDAR, a lista de servidores e o pedido do
 * lançador também chegam aqui, e um segundo clique no HOSPEDAR do fim da tela
 * subia um segundo servidor na mesma porta enquanto o primeiro subia. O segundo
 * não some calado: vai ao `seele.log`.
 */
let hospedandoAgora = false;

/**
 * A frase de `#boot-erro` com que a oferta do teste de conexão nasceu, ou
 * `null` sem oferta na tela.
 */
let fraseDaOfertaNaEntrada = null;

/**
 * **O TESTAR A CONEXÃO debaixo da frase vermelha da entrada**, para `erro`; com
 * `null`, ou com uma falha que não é de rede, a oferta sai.
 */
function oferecerOTesteNaEntrada(erro) {
  const ofereceu = oferecerOTesteDeConexao($("boot-teste-de-conexao"), erro);
  fraseDaOfertaNaEntrada = ofereceu ? $("boot-erro").textContent : null;
}

/**
 * A tentativa recusada a que a senha digitada volta, `{ alvo, apelido,
 * enviada }`, com o diálogo `#entrada-senha` aberto; `null` com ele fechado.
 * `enviada` diz que a tentativa em curso saiu deste diálogo: a recusa dela é a
 * da senha digitada, e é dita dentro dele. **Não guarda segredo nenhum**: a
 * senha é lida do campo no envio.
 */
let recusaPelaSenha = null;

/**
 * Se a senha que o diálogo mandou é para lembrar, e de que servidor. Fica até a
 * entrada seguinte: a pergunta dos MODs leva a mesma senha a outra tentativa.
 */
let lembrarASenha = null;

/** Quem tinha o foco antes de o diálogo da senha abrir, para o CANCELAR devolver. */
let focoAntesDaSenha = null;

/**
 * **Se esta tentativa levou algum segredo ao servidor** (2.0.7; a observação do
 * back-end sobre a recusa uniforme da `specs/08`). O servidor responde
 * CREDENCIAL RECUSADA igual para tudo, mas quem bateu sabe o que mandou: sem
 * segredo nenhum, só um servidor fechado recusa assim, e o diálogo pode dizer
 * isso. Na página, quem decide o segredo é a identidade (`identidade-web.js`),
 * e a ponte o diz ao lado do erro (`levou_segredo`); no app, é o que esta
 * janela passou ao `connect`, que o manda como veio (vazio não vai).
 */
function levouSegredo(falha, enviado) {
  if (typeof falha?.levou_segredo === "boolean") return falha.levou_segredo;
  return typeof enviado === "string" && enviado.trim() !== "";
}

/**
 * O título e o texto do diálogo. `porta` diz o que se sabe de quem já entrou
 * aqui: `"guardada"`, a senha deste aparelho não abriu; `"conhecida"`, o
 * servidor deixava entrar sem senha. O resto depende do que a entrada levou.
 */
function comecoDoPedidoDaSenha(comSegredo, porta) {
  const f = FRASES_DA_SENHA_NA_ENTRADA;
  return porta === "guardada" ? f.guardada : porta === "conhecida" ? f.conhecida : comSegredo ? f.comSegredo : f.semSegredo;
}

/** O ENTRAR do diálogo enquanto a senha digitada está indo, e de volta. */
function mostrarQueASenhaVai(indo) {
  const f = FRASES_DA_SENHA_NA_ENTRADA;
  const entrar = $("entrada-senha-entrar");
  entrar.disabled = indo;
  entrar.textContent = indo ? f.entrando : f.entrar;
  $("entrada-senha-cancelar").disabled = indo;
  $("entrada-senha-valor").disabled = indo;
  $("entrada-senha-lembrar").disabled = indo;
  $("entrada-senha").setAttribute("aria-busy", indo ? "true" : "false");
}

/**
 * **O diálogo da senha do servidor** (1.1.1; diálogo desde a 2.0.7), para a
 * tentativa `{ alvo, apelido }` que o servidor acabou de recusar com CREDENCIAL
 * RECUSADA.
 *
 * Era a linha vermelha da entrada com o campo embaixo, e o dono a leu como
 * erro: quem cola o link de um servidor com senha não errou nada. Agora abre
 * este diálogo, por cima de onde a pessoa estiver, sem tom de erro na primeira
 * vez. O começo depende do que a entrada levou (`levouSegredo`):
 *
 * - **sem segredo** (o `#CÓDIGO`, o endereço, o cartão da conta): o servidor é
 *   fechado, e a frase afirma;
 * - **com segredo** (o convite do link): não dá para saber se faltou a senha
 *   ou se o link já foi usado, e a frase diz as duas coisas.
 *
 * A recusa da senha digitada aqui (`enviada`) não fecha nada: o aviso aparece
 * dentro, em `#entrada-senha-erro`, o campo volta vazio e o foco volta a ele.
 */
function pedirASenhaNaEntrada(tentativa, comSegredo, porta = null) {
  const f = FRASES_DA_SENHA_NA_ENTRADA;
  const camada = $("entrada-senha");
  const deNovo = !camada.hidden && recusaPelaSenha?.enviada === true && recusaPelaSenha.alvo === tentativa.alvo;
  if (!deNovo) {
    const comeco = comecoDoPedidoDaSenha(comSegredo, porta);
    $("entrada-senha-titulo").textContent = comeco.titulo;
    $("entrada-senha-texto").textContent = comeco.texto;
  }
  // **Cada recusa é anunciada de novo**: a segunda senha errada traria o mesmo
  // texto ao mesmo `role="alert"`, e o leitor de tela pode calar. Um nó novo
  // no lugar do antigo é anunciado sempre (o da folha do celular já nasce de
  // novo a cada desenho).
  const antigo = $("entrada-senha-erro");
  const aviso = antigo.cloneNode(false);
  antigo.replaceWith(aviso);
  aviso.hidden = !deNovo;
  aviso.textContent = deNovo ? f.naoAceita : "";
  recusaPelaSenha = { alvo: tentativa.alvo, apelido: tentativa.apelido, enviada: false };
  mostrarQueASenhaVai(false);
  const campo = $("entrada-senha-valor");
  campo.value = "";
  campo.setAttribute("aria-invalid", deNovo ? "true" : "false");
  if (camada.hidden) {
    focoAntesDaSenha = document.activeElement;
    camada.hidden = false;
    $("entrada-senha-lembrar").checked = true;
    // Sem cofre neste aparelho não há o que prometer.
    invoke("lembra_senhas")
      .catch(() => false)
      .then((sim) => {
        $("entrada-senha-lembrar-linha").hidden = sim !== true;
        $("entrada-senha-lembrar-nota").hidden = sim !== true || !PONTE_NO_LUGAR_DO_TAURI;
      });
  }
  campo.focus();
}

/**
 * Fecha o diálogo da senha e esquece a tentativa. `devolverFoco` só no
 * CANCELAR: quando a sessão abre, ou outra tela fala, o foco é dela.
 */
function fecharAPortaDaSenha(devolverFoco = false) {
  recusaPelaSenha = null;
  $("entrada-senha-valor").value = "";
  const camada = $("entrada-senha");
  if (camada.hidden) return;
  camada.hidden = true;
  mostrarQueASenhaVai(false);
  const antes = focoAntesDaSenha;
  focoAntesDaSenha = null;
  if (devolverFoco && antes && document.contains(antes) && focavel(antes)) antes.focus();
}

/** CANCELAR, Escape e o clique no véu; não enquanto a senha digitada está indo. */
function cancelarASenha() {
  if ($("entrada-senha-entrar").disabled) return;
  fecharAPortaDaSenha(true);
}

$("entrada-senha-rotulo").textContent = FRASES_DA_SENHA_NA_ENTRADA.rotulo;
$("entrada-senha-nota").textContent = FRASES_DA_SENHA_NA_ENTRADA.nota;
$("entrada-senha-lembrar-rotulo").textContent = FRASES_DA_SENHA_NA_ENTRADA.lembrar;
$("entrada-senha-lembrar-nota").textContent = FRASES_DA_SENHA_NA_ENTRADA.lembrarNaPagina;
$("entrada-senha-cancelar").textContent = FRASES_DA_SENHA_NA_ENTRADA.cancelar;
$("entrada-senha-entrar").textContent = FRASES_DA_SENHA_NA_ENTRADA.entrar;
$("entrada-senha-cancelar").addEventListener("click", cancelarASenha);
fecharAoClicarFora("entrada-senha", cancelarASenha);

$("entrada-senha-forma").addEventListener("submit", (evento) => {
  evento.preventDefault();
  const campo = $("entrada-senha-valor");
  const senha = campo.value;
  if (!recusaPelaSenha || senha.trim() === "") {
    campo.focus();
    return;
  }
  const { alvo, apelido } = recusaPelaSenha;
  // Lida, a senha sai do campo, e o diálogo fica aberto dizendo que está
  // entrando: a resposta desta tentativa o fecha, ou volta a ele.
  campo.value = "";
  recusaPelaSenha.enviada = true;
  const linha = $("entrada-senha-lembrar-linha");
  lembrarASenha = { alvo, sim: !linha.hidden && $("entrada-senha-lembrar").checked };
  mostrarQueASenhaVai(true);
  conectar(alvo, apelido, senha).catch((falha) => console.warn("conectar:", falha));
});

document.addEventListener("keydown", (evento) => {
  const camada = $("entrada-senha");
  if (camada.hidden) return;
  if (evento.key === "Escape" && !evento.defaultPrevented) {
    evento.preventDefault();
    cancelarASenha();
    return;
  }
  if (evento.key !== "Tab") return;
  // O foco não sai da caixa enquanto ela está aberta (`aria-modal`).
  const lista = [...camada.querySelectorAll("input, button")].filter((no) => focavel(no));
  if (lista.length === 0) return;
  const primeiro = lista[0];
  const ultimo = lista[lista.length - 1];
  const ativo = document.activeElement;
  if (!camada.contains(ativo) || (evento.shiftKey && ativo === primeiro) || (!evento.shiftKey && ativo === ultimo)) {
    evento.preventDefault();
    (evento.shiftKey ? ultimo : primeiro).focus();
  }
});

// **A oferta some quando a frase dela some.** `#boot-erro` tem meia dúzia de
// escritores — esta tela, o HOSPEDAR, as camadas de MODs, de servidores e de
// versões, a configuração do servidor —, e só o `conectar` sabe de rede. Um
// TESTAR A CONEXÃO que sobrasse debaixo de «ESTE SERVIDOR EXIGE MODS» mandaria
// medir a rede de quem tem outra coisa a resolver. Vigiado aqui, e não por uma
// chamada em cada escritor, que o próximo a escrever na linha esqueceria.
new MutationObserver(() => {
  const linha = $("boot-erro");
  if (fraseDaOfertaNaEntrada === null) return;
  if (linha.hidden || linha.textContent !== fraseDaOfertaNaEntrada) oferecerOTesteNaEntrada(null);
}).observe($("boot-erro"), {
  attributes: true,
  attributeFilter: ["hidden"],
  childList: true,
  characterData: true,
  subtree: true,
});

/**
 * `senhaDoNovo` é a senha que a tela de preparar escolheu para um servidor
 * **novo**, ou `null` para o portão (e para todo servidor que já existe): ela
 * vai ao `hospedar` do Rust, que a grava antes da primeira conexão, e não é
 * guardada em lugar nenhum desta janela.
 */
async function hospedar(senhaDoNovo = null) {
  if (hospedandoAgora) {
    registrarNoAnfitriao("hospedar", "um segundo HOSPEDAR chegou com o primeiro ainda subindo, e foi ignorado", "aviso");
    return;
  }
  hospedandoAgora = true;
  const botao = $("botao-hospedar");
  const erro = $("boot-erro");
  botao.disabled = true;
  erro.hidden = true;
  esconderSaidasDeQuemHospeda();
  // O servidor desta tentativa, para as saídas de um MOD de API antiga: elas
  // mexem no servidor que recusou, e não no que estiver escolhido depois.
  const servidor = servidorEscolhido;
  // **A caixa de hospedando** (`camada-hospedando.js`): do clique até a sessão,
  // a janela diz em que passo está, e a falha de cada um.
  abrirHospedando();
  let subiu = false;

  try {
    // Sem nome no pedido de lançamento, o backend escolhe o link padrão.
    const nome = (nomePublicoDoPedido ?? "").trim();
    const anfitriao = await invoke("hospedar", {
      nomePublico: nome === "" ? null : nome,
      // `null` é o banco de sempre: toda máquina que hospedou antes de os
      // servidores guardados existirem.
      // As escolhas de MOD da tela ANTES DE HOSPEDAR estão estagiadas no
      // backend (`escolhas_de_mods.rs`), e este `hospedar` as aplica depois da
      // cópia e da conversão.
      servidor: servidorEscolhido,
      senha: senhaDoNovo,
    });
    servidorEscolhido = null;
    // A porta passa a ser de outra hospedagem: um diálogo da portaria aberto
    // antes não decide nesta (`camada-portaria.js`).
    if (typeof hospedagemMudou === "function") hospedagemMudou();
    // **O servidor está no ar, e a entrada diz** (diagnóstico do H, b2/R4): o
    // bloco VOCÊ CONTINUA HOSPEDANDO só se redesenhava quando a entrada
    // aparecia ou sumia. Se a entrada do dono falha logo depois (a pergunta dos
    // MODs recusada, um apelido tomado), a pessoa fica nesta tela, que nunca
    // sumiu, com o servidor no ar e nada dizendo isso.
    desenharMeuServidor().catch((falha) => console.warn("o meu servidor:", falha));
    // Hospedar aqui é entrar aqui: o endereço da própria máquina vira o
    // alvo da conexão que vem em seguida, e é o que `conectar()` sem argumento
    // vai usar.
    ultimoAlvo = anfitriao.aqui;
    // E entrar aqui não pede para conferir a própria chave: quem decide é o
    // `onde_estou`, pela chave deste servidor, em `conectar` — também na
    // retomada depois do aceite de MODs, que pergunta de novo.
    mostrarAlcance(
      anfitriao.alcance,
      anfitriao.porta_recusada,
      anfitriao.encontro_recusado,
      anfitriao.firewall,
      anfitriao.porta_nao_canonica,
    );

    // **O link, guardado e mostrado.** A comp da 0.9.0 promove a um diálogo o
    // que era um bloco entre outros nesta tela: quem acabou de hospedar precisa
    // de uma coisa só — o link — e precisa dela agora. Um bloco é uma coisa que
    // se acha; um diálogo é uma coisa que chega.
    //
    // Guardado antes de mostrado porque a configuração é onde ele mora depois,
    // e o diálogo promete isso por escrito. Um diálogo que prometesse um lugar
    // vazio seria pior que não prometer nada.
    guardarOLinkDaPorta(anfitriao.convite);
    subiu = true;
    servidorDeHospedarSubiu(fraseDeErro(anfitriao.alcance));
    abrirPorta($("convite-alcance").textContent);

    await conectar();
    // **Como a entrada acabou**, lido da tela, que é onde `conectar` o deixa:
    // dentro, a entrada sumiu; recusada, a linha vermelha dela tem a frase, e
    // a caixa a repete com o que ficou no ar. Sem nenhuma das duas, uma
    // pergunta tomou a frente (o aceite dos MODs, o nome), e é ela quem fala.
    if (!$("tela-boot").hidden && !erro.hidden && erro.textContent.trim() !== "") {
      hospedagemFalhou("entrar", erro.textContent, FRASES_DA_HOSPEDAGEM.carregando.ficouNoAr);
    } else {
      fecharHospedando();
    }
  } catch (falha) {
    // **Um MOD que este app não roda, ou dados de uma versão mais nova: a tela
    // ANTES DE HOSPEDAR** (E2 da 0.17), e não a parede vermelha na entrada. A
    // frase inteira continua indo ao `#boot-erro` escondido para quem lê o
    // registro da tela; o que se vê é a tela que separa dados, versão e MODs.
    if (falha?.ModsDeApiAntiga || falha?.BancoDoFuturo || falha?.DadosNaoVerificados || falha?.CopiaDeSeguranca
      || falha?.EscolhaDeModNaoAplicou) {
      erro.textContent = fraseDeErro(falha);
      fecharHospedando();
      abrirAntesDeHospedar({ servidor, recusa: falha, origem: "tela-boot" }).catch((f) =>
        console.warn("antes de hospedar:", f),
      );
      return;
    }
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
    // **A senha de um servidor novo que não subiu não foi gravada**, e a frase
    // diz: o servidor já está na lista, e hospedá-lo por ela não pergunta de
    // novo quem pode entrar. Sem isto, quem escolheu COM SENHA e esbarrou numa
    // porta ocupada subiria, na segunda tentativa, um servidor no portão, e
    // só descobriria com a primeira pessoa esperando aprovação.
    if (senhaDoNovo !== null && !subiu) {
      erro.textContent += `\n${FRASES_DA_PORTA_AO_HOSPEDAR.naoGravada}`;
    }
    // O que ficou no ar é perguntado, e não suposto: uma falha depois da
    // subida deixa o servidor de pé, e uma antes não deixa nada.
    let noAr = null;
    try {
      noAr = await invoke("meu_servidor");
    } catch {
      noAr = null;
    }
    const f = FRASES_DA_HOSPEDAGEM.carregando;
    hospedagemFalhou(subiu ? "entrar" : "subir", erro.textContent, noAr ? f.ficouNoAr : f.nadaNoAr);
  } finally {
    botao.disabled = false;
    hospedandoAgora = false;
  }
}

/** Qual desenho das saídas vale: um mais novo, ou o esconder, o invalida. */
let geracaoDasSaidas = 0;

function esconderSaidasDeQuemHospeda() {
  geracaoDasSaidas += 1;
  const bloco = $("boot-saidas");
  bloco.hidden = true;
  bloco.replaceChildren();
}

/**
 * **As saídas de cada MOD de API antiga** (o corte da API 6; tarefa 13 do
 * plano da F3, Step 5b; redesenhadas no E2 da 0.17), dentro do bloco MODS da
 * tela ANTES DE HOSPEDAR. Cada MOD tem as dele, na ordem do dono (08/10):
 *
 * 1. **ATUALIZAR PARA <versão>**, só quando o catálogo tem a versão para a API
 *    deste app (`versaoParaEsteApp`); sem ela, a linha diz que ainda não há;
 *    com o catálogo fora do ar, diz a falha dele, e não que não há versão —
 *    seria afirmar o que não se sabe. Baixa pelo uso «obter», que não mexe em
 *    servidor nenhum, e ESTAGIA a escolha (`resolver_mod_de_api_antiga`, que
 *    só confere e guarda): quem a aplica é o `hospedar`, depois da cópia;
 * 2. **hospedar por uma versão anterior do servidor** saiu daqui: ela é uma
 *    escolha do servidor inteiro, e não de um MOD, e mora no bloco QUEM
 *    CONSEGUE ENTRAR, que diz quais MODs só rodam lá;
 * 3. **DESLIGAR**: os dados dele ficam (ADR 0045).
 *
 * **Um MOD que o produto incorporou** (0.19, `opcoes.incorporados`, id →
 * versão do SEELE) não tem saída nenhuma: o 4.0.0 do PERFIS existe no
 * catálogo, e o servidor desta versão o recusa. A linha diz «Perfis agora faz
 * parte do SEELE (0.19). Os perfis deste servidor serão trazidos.», e quem
 * estagia o seguir sem ele é o HOSPEDAR do fim (`confirmarEHospedar`).
 *
 * **Uma saída não hospeda mais sozinha.** Antes, ATUALIZAR E HOSPEDAR com um
 * segundo MOD ainda pendente subia, era recusado de novo e redesenhava a lista
 * com um a menos — a pessoa via a tela piscar sem saber o que tinha mudado.
 * Agora a linha diz o que foi ESCOLHIDO (A APLICAR AO HOSPEDAR: ATUALIZAR PARA
 * 4.0.0), e o HOSPEDAR do fim da tela se acende quando não falta nenhum.
 * `opcoes.aoResolver(id)` é como a tela fica sabendo; `opcoes.escolhidas`, as
 * que já estavam estagiadas. Uma saída recusada é dita aqui, e as outras
 * continuam.
 */
async function desenharSaidasDeQuemHospeda(mods, servidor, opcoesDaTela) {
  // Sem chaves na assinatura (nem desestruturar, nem `= {}`): os guardas do
  // frontend leem o corpo da função pela primeira `{` depois do nome.
  const opcoes = opcoesDaTela ?? Object.create(null);
  const resolvido = typeof opcoes.aoResolver === "function" ? opcoes.aoResolver : () => {};
  const geracao = ++geracaoDasSaidas;
  const incorporados = opcoes.incorporados instanceof Map ? opcoes.incorporados : new Map();
  const bloco = $("boot-saidas");
  const esperando = elemento("p", "nota", "Procurando no catálogo…");
  esperando.dataset.esperando = "";
  bloco.replaceChildren(esperando);
  bloco.hidden = false;

  // A do catálogo pode falhar, e a falha é guardada para ser dita, e não
  // lançada.
  // Só incorporados não pedem o catálogo: não há versão deles a oferecer, e
  // a falha dele diria «não dá para atualizar» de quem não se atualiza.
  let catalogo;
  if (mods.every(([id]) => incorporados.has(id))) {
    catalogo = { lido: null };
  } else {
    try {
      catalogo = { lido: await invoke("catalogo_de_mods") };
    } catch (falha) {
      catalogo = { falha };
    }
  }
  if (geracao !== geracaoDasSaidas) return;

  const estado = elemento("p", "erro");
  estado.setAttribute("role", "alert");
  estado.hidden = true;

  const desfeito = typeof opcoes.aoDesfazer === "function" ? opcoes.aoDesfazer : () => {};

  /**
   * A linha passa a dizer a escolha — a aplicar, e não feita — com DESFAZER:
   * `desfazer_escolha_de_mod` esquece o que o `hospedar` aplicaria (o banco
   * nunca foi tocado), e a linha volta com as saídas de antes.
   */
  const marcarEscolhido = (item, nome, aAplicar) => {
    const acoes = item.querySelector(".antes-linha-acoes");
    const antes = [...acoes.childNodes];
    for (const b of acoes.querySelectorAll("button")) b.disabled = false;
    item.dataset.resolvido = nome;
    item.dataset.aplicado = "nao";
    const marca = elemento("span", "antes-linha-feito", aAplicar);
    item.querySelector(".antes-linha-texto")?.append(marca);
    const desfazer = elemento("button", "botao-fantasma", FRASES_ANTES_DE_HOSPEDAR.modDesfazer);
    desfazer.type = "button";
    desfazer.dataset.saida = "desfazer";
    desfazer.setAttribute("aria-label", FRASES_ANTES_DE_HOSPEDAR.modDesfazerDe(item.dataset.mod));
    desfazer.addEventListener("click", async () => {
      desfazer.disabled = true;
      estado.hidden = true;
      try {
        await invoke("desfazer_escolha_de_mod", { servidor, id: item.dataset.mod });
      } catch (falha) {
        estado.textContent = fraseDaVersao(falha);
        estado.hidden = false;
        desfazer.disabled = false;
        return;
      }
      delete item.dataset.resolvido;
      delete item.dataset.aplicado;
      marca.remove();
      acoes.replaceChildren(...antes);
      desfeito(item.dataset.mod);
      acoes.querySelector("button")?.focus();
    });
    acoes.replaceChildren(desfazer);
  };

  /**
   * Uma saída: os botões da linha desligados enquanto anda, e a recusa dita.
   *
   * **Escolher não é aplicar** (achado do Codex no app nativo, P1): abrir o
   * banco parado para trocar o MOD já o convertia — antes da cópia de
   * segurança e antes do botão do fim, com a tela dizendo «nada foi mudado».
   * O `resolver_mod_de_api_antiga` agora só ESTAGIA a escolha (confere lendo,
   * e guarda num arquivo do app, `src/escolhas_de_mods.rs`), e quem a aplica é
   * o `hospedar`, depois da cópia e da conversão. A linha diz «A APLICAR AO
   * HOSPEDAR», e não «feito».
   */
  const saida = (item, nome, rotulo, passos, aAplicar) => {
    const botao = elemento("button", "botao-fantasma", rotulo);
    botao.type = "button";
    botao.dataset.saida = nome;
    botao.addEventListener("click", async () => {
      const botoes = [...item.querySelectorAll("button")];
      for (const b of botoes) b.disabled = true;
      estado.hidden = true;
      try {
        await passos();
        marcarEscolhido(item, nome, aAplicar);
        resolvido(item.dataset.mod);
      } catch (falha) {
        estado.textContent = fraseDaVersao(falha);
        estado.hidden = false;
        for (const b of botoes) b.disabled = false;
      }
    });
    return botao;
  };
  /** Estagia a escolha no servidor que recusou, e só nele: o banco não muda. */
  const estagiar = (id, comoResolver) =>
    invoke("resolver_mod_de_api_antiga", { servidor, id, saida: comoResolver });
  // As escolhas que já estavam estagiadas (a tela reaberta), quando a
  // pré-conferência as diz (`escolhas_pendentes`, pedido ao hosting-lifecycle).
  const jaEscolhidas = new Map((opcoes.escolhidas ?? []).map((e) => [e.id, e.saida]));

  const filhos = [];
  if (catalogo.falha) {
    filhos.push(
      elemento(
        "p",
        "nota",
        `Não deu para acessar o catálogo, então não dá para atualizar agora: ${fraseDeErro(catalogo.falha)}`,
      ),
    );
  }
  const lista = elemento("ul", "server-dispositivos");
  for (const [id, api] of mods) {
    const item = elemento("li", "antes-linha");
    item.dataset.mod = id;
    if (incorporados.has(id)) {
      // Nenhum botão: nem ATUALIZAR, nem DESLIGAR. A frase é a saída.
      item.dataset.incorporado = "sim";
      const texto = elemento("span", "antes-linha-texto");
      texto.append(elemento("span", "antes-linha-nome", id));
      texto.append(elemento("span", "antes-linha-sub antes-linha-incorporado",
        FRASES_ANTES_DE_HOSPEDAR.modIncorporado(id, incorporados.get(id))));
      item.append(texto);
      lista.append(item);
      continue;
    }
    const texto = elemento("span", "antes-linha-texto");
    texto.append(elemento("span", "antes-linha-nome", id));
    texto.append(
      elemento(
        "span",
        "antes-linha-sub",
        api ? `Feito para outra versão do SEELE (versão dos mods: ${api})` : "Este mod não está neste computador",
      ),
    );
    item.append(texto);
    const acoes = elemento("span", "antes-linha-acoes");

    if (!catalogo.falha) {
      const nova = versaoParaEsteApp(catalogo.lido?.mods?.find((m) => m.id === id)?.versoes);
      if (nova) {
        acoes.append(
          saida(item, "atualizar", `Atualizar para ${nova.versao}`, async () => {
            await invoke("instalar_mod_do_catalogo", { id, versao: nova.versao, uso: "obter" });
            await estagiar(id, { atualizar: { hash: nova.hash } });
          }, FRASES_ANTES_DE_HOSPEDAR.modAAtualizar(nova.versao)),
        );
      } else {
        texto.append(
          elemento(
            "span",
            "antes-linha-sub",
            `Ainda não há versão deste mod para este SEELE (versão dos mods: ${APIS_ACEITAS_DITAS_OU})`,
          ),
        );
      }
    }

    acoes.append(saida(item, "desligar", "Desativar", () => estagiar(id, "desligar"),
      FRASES_ANTES_DE_HOSPEDAR.modADesligar));
    item.append(acoes);
    const ja = jaEscolhidas.get(id);
    if (ja !== undefined) {
      // A versão da escolha guardada, pelo hash, quando o catálogo a tem.
      const pelaHash = ja?.atualizar?.hash
        ? catalogo.lido?.mods?.find((m) => m.id === id)?.versoes?.find((v) => v.hash === ja.atualizar.hash)
        : null;
      marcarEscolhido(item, ja === "desligar" ? "desligar" : "atualizar",
        ja === "desligar" ? FRASES_ANTES_DE_HOSPEDAR.modADesligar
          : pelaHash ? FRASES_ANTES_DE_HOSPEDAR.modAAtualizar(pelaHash.versao)
            : FRASES_ANTES_DE_HOSPEDAR.modAAtualizarSemVersao);
      resolvido(id);
    }
    lista.append(item);
  }
  filhos.push(lista, estado);
  bloco.replaceChildren(...filhos);
}

/**
 * O que o launcher pediu a esta janela ao abri-la.
 *
 * Sem isto, «HOSPEDAR COM 0.10.5» abriria a 0.10.5 parada na tela de entrada e
 * a pessoa teria de apertar o botão de novo — a tela prometeria uma coisa e
 * faria outra.
 */
async function cumprirAAbertura() {
  let pedido;
  try {
    pedido = await invoke("abertura");
  } catch {
    return;
  }
  if (!pedido) return;
  // **Entrar vem antes de hospedar**, e os dois nunca chegam juntos: o launcher
  // manda um ou outro. A ordem é escrita assim mesmo para que, no dia em que
  // alguém passar os dois, o que aconteça seja o que a pessoa pediu ao clicar
  // num link — e não um servidor subindo sozinho por baixo dela.
  if (pedido.entrar) {
    try {
      const convite = await invoke("analisar_convite", { link: pedido.entrar });
      // **O `v=` do link já diz outra linha**: o Rust decidiu antes de discar
      // (`versoes::para_entrar`), e a abertura segue pelo launcher, como o
      // link colado no painel faz, sem discar num servidor cujo protocolo este
      // app não fala.
      const ir = convite.para_entrar;
      if (ir && typeof ir === "object") {
        await entrarPelaOutraVersao(ir, pedido.entrar);
        return;
      }
      // **O link vai junto, como o colado no painel** (tarefa 13 da F6): se o
      // servidor recusar por falar outra versão, é ele que leva o SEELE dela
      // já ao servidor (`entrarPelaRecusa`). Sem ele, a outra versão abria na
      // tela de entrada, e a pessoa teria de colar um link que nunca colou.
      lembrarASenha = null;
      await conectar(convite.alvo, null, convite.token ?? null, pedido.entrar);
    } catch (falha) {
      const erro = $("boot-erro");
      erro.hidden = false;
      erro.textContent = fraseDeErro(falha);
    }
    return;
  }
  if (!pedido.hospedar) return;
  if (pedido.nome_publico) {
    nomePublicoDoPedido = pedido.nome_publico;
  }
  await hospedar();
}

// ------------------------------------------------------------------- ligação

// `paste` dispara antes de o valor entrar no campo; o tique seguinte já o tem.

// Digitar outro endereço à mão desfaz o convite. `lerConvite` escreve neste
// campo por código, e atribuição não dispara `input` — só o teclado chega aqui.

// **O desvio.** HOSPEDAR AQUI não hospeda mais direto: ele abre a tela onde as
// três escolhas cabem. Quem hospeda continua sendo `hospedar()`, chamada de lá.
$("botao-hospedar").addEventListener("click", () => {
  if (CASCA.modaisDoServidor) $("botao-hospedar").focus({ preventScroll: true });
  abrirHospedagem().catch((falha) => console.warn("hospedar:", falha));
});

/**
 * O desvio de HOSPEDAR AQUI.
 *
 * **Com servidor guardado, a lista; sem nenhum, a criação.** Quem já hospedou
 * na maioria das vezes quer o mesmo servidor de novo, e obrigá-lo a passar pela
 * tela de criar toda vez foi o que a tela de preparar fez de errado no dia em
 * que nasceu.
 */
async function abrirHospedagem(aoVoltar = null) {
  voltaDaHospedagem = aoVoltar;
  // **Com o servidor guardado no ar, HOSPEDAR AQUI volta a ele** (tarefa 18 da
  // F7). Desde a tarefa 19 sair não o derruba, e quem aperta HOSPEDAR AQUI com
  // ele no ar quer o servidor que já hospeda: hospedar de novo daria «JÁ ESTOU
  // HOSPEDANDO», e a tela de preparar ofereceria criar um segundo que não
  // cabe. É o caminho do VOLTAR AO MEU SERVIDOR (`camada-hospedagem.js`): o
  // `conectar` de sempre, no endereço desta máquina, sem credencial.
  let meu = null;
  try {
    meu = await invoke("meu_servidor");
  } catch {
    meu = null;
  }
  // E diz isso no rótulo (`rotularOHospedarAqui`, VER O SERVIDOR HOSPEDADO);
  // com várias sessões, mostra a conversa que já está nele em vez de abrir
  // outra (`irAoServidorHospedado`, de `camada-hospedagem.js`).
  if (meu?.alvo) {
    rotularOHospedarAqui(meu);
    await irAoServidorHospedado(meu);
    return;
  }
  rotularOHospedarAqui(null);
  let guardados = [];
  try {
    guardados = await invoke("servidores_guardados");
  } catch (falha) {
    console.warn("servidores:", falha);
    $("boot-dados-locais").textContent = "Não deu para ler a lista de servidores. Nenhum arquivo foi apagado. Restaure uma cópia antes de ligar o servidor.";
    $("boot-dados-locais").hidden = false;
    await avisarDadosLocais();
    return;
  }
  if (guardados.length === 0) {
    prepararVeioDaLista = false;
    await abrirPreparar();
    return;
  }

  guardarFoco("tela-boot");
  $("tela-boot").hidden = true;
  $("tela-servidores").hidden = false;
  $("hospedar-erro").hidden = true;
  desenharServidoresGuardados(guardados);
  abrirTela("tela-servidores");
}

/** Desenha a lista, do mais recente para o mais antigo. */
function desenharServidoresGuardados(guardados) {
  repovoar(
    $("lista-servidores"),
    guardados.map((s) => {
      const linha = elemento("li");
      const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
      const texto = elemento("span", "server-dispositivo-nome");
      // **O adotado tem frase, e não identificador.** O servidor de quem já
      // hospedava antes desta versão não tem nome — ninguém lhe deu um, porque
      // não havia onde. Mostrar `principal` seria mostrar um detalhe do disco a
      // quem só quer reconhecer o próprio servidor; a frase diz qual é.
      const adotado = !s.nome && s.caminho === null;
      texto.append(
        elemento("span", "mods-id", s.nome || (adotado ? "Servidor que já existia neste computador" : s.id)),
      );
      if (s.versao) {
        texto.append(elemento("span", "mods-versao", `criado na ${s.versao}`));
      } else if (adotado) {
        texto.append(
          elemento("span", "mods-versao", "Suas conversas antigas continuam aqui"),
        );
      }
      caixa.append(texto);

      const botao = elemento("button", "botao-fantasma");
      botao.type = "button";
      botao.textContent = "Ligar servidor";
      botao.addEventListener("click", () => {
        hospedarDaLista(s).catch((falha) => console.warn("hospedar:", falha));
      });
      caixa.append(botao);
      // APAGAR é o único ato sem volta desta lista, e não pode ter o mesmo
      // peso do HOSPEDAR ao lado: mais discreto, com o nome no rótulo
      // acessível, e a confirmação de sempre antes de qualquer coisa.
      const apagar = elemento("button", "botao-fantasma servidores-apagar", "Apagar");
      apagar.setAttribute("aria-label", `Apagar ${s.nome || (adotado ? "o servidor que já existia neste computador" : s.id)}`);
      apagar.type = "button";
      apagar.addEventListener("click", () => abrirConfirmacao(
        "Apagar servidor?",
        `Apagar ${s.nome || s.id}, as conversas e os dados dos mods? Não dá para desfazer.`,
        "Apagar servidor", async () => {
          try {
            await invoke("apagar_servidor", { id: s.id });
            desenharServidoresGuardados(await invoke("servidores_guardados"));
          } catch (falha) {
            $("hospedar-erro").textContent = typeof falha === "string" ? falha : fraseDeErro(falha);
            $("hospedar-erro").hidden = false;
          }
        },
      ));
      caixa.append(apagar);
      linha.append(caixa);
      return linha;
    }),
  );
}

/**
 * O HOSPEDAR de um servidor da lista.
 *
 * **O que já estava aqui pergunta a versão do servidor**, quando há mais de
 * uma (pedido do dono, 24/10/2026: a escolha mora em HOSPEDAR, e não na tela
 * inicial). Ele é o servidor que a 0.15 hospedava, e o Servidor 0.15 o hospeda
 * pela v0.15.2 guardada, sobre a cópia dos dados que a primeira abertura fez.
 * A pergunta é a da tela de preparar, sem o nome e a imagem de um servidor
 * novo: uma escolha só, para as duas entradas.
 *
 * Um servidor criado nesta versão sobe direto: a cópia da 0.15 não o tem, e a
 * v0.15.2 hospedaria outro. Com uma versão só, também: não há o que escolher.
 */
async function hospedarDaLista(servidor) {
  // **A pré-conferência** (E2 da 0.17): se hospedar por esta versão converte os
  // dados, se eles são de uma versão mais nova, ou se um MOD ligado impede de
  // subir, a tela ANTES DE HOSPEDAR diz isso antes de qualquer coisa subir. O
  // comando é só leitura; sem ele (uma ponte que ainda não o tem), o caminho é
  // o de sempre, e a recusa do `hospedar` leva à mesma tela.
  let antes = null;
  try {
    antes = await invoke("antes_de_hospedar", { servidor: servidor.id });
  } catch (falha) {
    console.warn("antes_de_hospedar:", falha);
    // **Uma leitura que falhou não é «nada a fazer»** (revisão do Codex): a
    // tela diz que não verificou, e não deixa converter às cegas. Só o
    // comando que não existe (o app de antes) segue o caminho de sempre.
    if (!comandoQueNaoExiste(falha)) {
      await abrirAntesDeHospedar({ servidor: servidor.id, falhaDaLeitura: falha, origem: "tela-servidores" });
      return;
    }
  }
  // Um MOD que o produto incorporou (0.19) também abre a tela, mesmo da API
  // 6 ou 7, que não impede: quem hospeda lê, antes de subir, que os dados dele
  // serão trazidos — e não depois, num relatório.
  if (antes && (antes.converte || antes.futuro || antes.verificado === false || (antes.mods_de_api_antiga ?? []).length > 0
    || (antes.mods_incorporados ?? []).length > 0)) {
    await abrirAntesDeHospedar({ servidor: servidor.id, info: antes, origem: "tela-servidores" });
    return;
  }
  if (servidor.caminho === null) {
    let linhas = [];
    try {
      linhas = await invoke("linhas_para_hospedar");
    } catch (falha) {
      console.warn("linhas para hospedar:", falha);
    }
    if (linhas.length > 1) {
      prepararVeioDaLista = true;
      $("tela-servidores").hidden = true;
      await abrirPreparar(servidor.id);
      return;
    }
  }
  await hospedarGuardado(servidor.id);
}

/** Levanta um servidor que já existe, sem passar por tela nenhuma. */
async function hospedarGuardado(id) {
  $("tela-servidores").hidden = true;
  $("tela-boot").hidden = false;
  voltarParaTela("tela-boot");
  servidorEscolhido = id;
  await hospedar();
}

// Cancelar a criação só retorna à sessão se a pessoa começou por "Novo servidor".
let voltaDaHospedagem = null;
function voltarDaHospedagem() {
  const aoVoltar = voltaDaHospedagem;
  voltaDaHospedagem = null;
  $("tela-boot").hidden = false;
  voltarParaTela("tela-boot");
  if (aoVoltar) aoVoltar().catch((falha) => console.warn("voltar ao servidor:", falha));
}

$("servidores-voltar").addEventListener("click", () => {
  $("tela-servidores").hidden = true;
  voltarDaHospedagem();
});

$("tela-servidores").addEventListener("keydown", (evento) => {
  if (!CASCA.modaisDoServidor || evento.key !== "Escape" || evento.isComposing || evento.defaultPrevented) return;
  if ([...document.querySelectorAll('[role="dialog"], [role="alertdialog"], dialog[open]')].some(focavel)) return;
  evento.preventDefault();
  $("servidores-voltar").click();
});

let prepararVeioDaLista = false;

$("servidores-novo").addEventListener("click", () => {
  prepararVeioDaLista = true;
  $("tela-servidores").hidden = true;
  abrirPreparar().catch((falha) => console.warn("preparar:", falha));
});

// A intenção de abertura. Ela não pode derrubar a tela de entrada, e por isso
// engole a própria falha — ver os `catch` dela. A escolha da versão do servidor
// não mora mais aqui: ela é de HOSPEDAR (`abrirPreparar`).
//
// **A abertura espera a página inteira.** Ela chega a `conectar`, e dali à
// pergunta do nome, que mora em `camada-nomear.js` — carregado depois deste
// arquivo. Chamada aqui no topo, com a ponte respondendo rápido (em
// microtarefa), a entrada por link chegava à pergunta antes de ela existir:
// `perguntarONome is not defined`, nenhuma pergunta, e a marca de já ter
// perguntado posta (revisão do lote J). `DOMContentLoaded` só dispara depois de
// todos os scripts da página; nada daqui depende de a abertura correr antes
// dele, e as versões continuam saindo primeiro.
document.addEventListener("DOMContentLoaded", () => {
  cumprirAAbertura();
});

// **Aqui havia um `desenharVisitados()` de um `desenharVisitados` que não
// existe mais**, e ele foi o defeito mais caro desta leva: uma chamada solta no
// topo de um script comum estoura na carga, e tudo depois dela deixa de ser
// registrado — inclusive o `click` do `CONECTAR`, que fica na tela e não
// responde a nada. A lista de visitados é do diálogo `ONDE VOCÊ JÁ ESTEVE`
// agora, e ele a desenha quando abre.

// ------------------------------------------------- o microfone, antes de entrar
//
// Uma consulta ao sistema, no arranque e a cada volta para esta tela. Não pede
// nada e não muda nada: só lê o que o Windows já decidiu. Ver
// `seele_audio::device::consentimento_do_microfone`.
//
// Aqui e não na sessão porque é aqui que dá para agir a tempo: quem descobre
// que está mudo lá dentro já falou por cinco minutos para uma sala calada. Foi
// exatamente o que aconteceu num teste de campo, e a única coisa que a tela
// daquela pessoa dizia era «SEM ÁUDIO».

/* `conferirMicrofone` saiu da entrada.
 *
 * Ela conferia o microfone antes de conectar, numa tela que a comp da 0.9.0
 * dissolveu. O que ela fazia mora em CONFIGURAÇÕES · MICROFONE E SOM, com o
 * medidor de entrada e a lista de aparelhos — alcançável da entrada pela
 * engrenagem, e também de dentro de uma conversa, que é quando se descobre que
 * a máquina abriu o microfone errado. */

// ----------------------------------------------- as duas saídas da entrada
//
// `CONECTAR` abre onde se escolhe o servidor; `HOSPEDAR AQUI` faz desta máquina
// o servidor. A comp da 0.9.0 põe as duas lado a lado e nada entre elas: a
// entrada deixou de ser um formulário a preencher e virou uma pergunta de duas
// respostas.

$("botao-conectar").addEventListener("click", () => {
  abrirServidores($("botao-conectar")).catch((falha) => console.warn("abrir servidores:", falha));
});

/**
 * A vez de cada desenho do perfil da entrada. Ele é pedido de vários lugares
 * (a carga, a leitura do padrão, a troca de imagem, o fechar do «Seu perfil»),
 * e cada um espera a ponte: um desenho antigo que chega depois de um novo não
 * pode pôr de volta a foto de antes.
 */
let vezDoPerfilDaEntrada = 0;

/**
 * **A imagem da entrada num `<img>`, e não numa variável CSS** (2.0.5, achado
 * da frente servidores-da-conta): o Chromium — e o WebView2 do Windows —
 * descarta **em silêncio** uma propriedade personalizada acima de 2 MiB, e a
 * foto e a capa iam em `data:` por `--entrada-miolo` e `--entrada-contorno`.
 * Uma foto ou um GIF de ~1,5 MB sumia do botão no Windows e aparecia no Mac.
 * Um elemento de verdade — o `<img>` da foto, a camada com fundo da capa — não
 * tem esse teto, anima o GIF e para com o movimento reduzido
 * (`porImagemQueSeMexe`).
 *
 * `pai` ganha (ou perde) o filho `.<classe>`; `primeiro` (a capa) o põe antes
 * dos outros filhos, atrás do conteúdo do botão.
 */
function pintarImagemDaEntrada(pai, classe, url, primeiro = false) {
  // A capa é uma camada com fundo (`span`, `background-image` no estilo do
  // próprio elemento — propriedade comum, sem o teto das variáveis): ela
  // repete a geometria do `::before` de antes, recortada pelo arredondado com
  // o mesmo desenho de borda no WebKit e no Chromium. A foto é um `<img>`.
  const comoFundo = primeiro;
  const tag = comoFundo ? "span" : "img";
  let imagem = pai.querySelector(`:scope > ${tag}.${classe}`);
  if (!url) {
    imagem?.remove();
    return;
  }
  if (!imagem) {
    imagem = document.createElement(tag);
    imagem.className = classe;
    imagem.setAttribute("aria-hidden", "true");
    if (!comoFundo) {
      imagem.alt = "";
      imagem.draggable = false;
    }
    if (primeiro) pai.prepend(imagem);
    else pai.append(imagem);
  }
  if (typeof porImagemQueSeMexe === "function") porImagemQueSeMexe(imagem, url, { fundo: comoFundo });
  else if (comoFundo) imagem.style.backgroundImage = `url("${url}")`;
  else if (imagem.getAttribute("src") !== url) imagem.setAttribute("src", url);
}

/** O que `porNoEstiloDaEntrada` escreveu por último, por propriedade. */
const pintadoNaEntrada = new Map();

/**
 * Escreve (ou tira) uma propriedade do estilo só quando ela mudou. A
 * comparação é com o que foi escrito aqui, e não com o estilo lido de volta:
 * reler (e reescrever) um `data:` custa (`pintarOFundo`, `tela-sessao.js`).
 */
function porNoEstiloDaEntrada(alvo, nome, valor) {
  if ((pintadoNaEntrada.get(nome) ?? null) === valor) return;
  pintadoNaEntrada.set(nome, valor);
  if (valor) alvo.style.setProperty(nome, valor);
  else alvo.style.removeProperty(nome);
}

/**
 * Desenha o perfil no rodapé da entrada: o nome, e o botão — **a foto na
 * bolinha e a capa enchendo o botão** (o pedido do dono depois da 1.2, no
 * lugar do anel com a capa em volta de um fundo preto), ou, sem capa, a cor
 * do perfil no contorno. O desenho é do `tela-boot.css`; aqui só se escrevem
 * as imagens, a cor e o `data-contorno` que ele lê.
 */
async function desenharPerfilDaEntrada() {
  const vez = ++vezDoPerfilDaEntrada;
  let apelido = "";
  try {
    apelido = (await invoke("apelido_local")) ?? "";
  } catch (falha) {
    console.warn("apelido_local:", falha);
  }

  // E o retrato, no mesmo quadrado. Ele é desta máquina e não do servidor —
  // ver `meu_retrato` no `main.rs` —, então a entrada mostra o mesmo rosto que
  // a sessão vai mostrar. Um rodapé que só sabe a inicial enquanto o diálogo
  // que ele abre mostra a foto é o mesmo desencontro que este trabalho
  // consertou um nível acima.
  // **A foto do perfil padrão vem primeiro** (0.19, `perfil-padrao.js`): é o
  // rosto que o «Seu perfil» desta tela edita, e o que cada servidor novo vai
  // mostrar. Sem ela, o retrato desta máquina, como sempre.
  const padrao = typeof perfilPadraoAtual === "function" ? perfilPadraoAtual() : null;
  let retrato = padrao?.foto?.url || null;
  try {
    retrato ??= (await invoke("meu_retrato")) || null;
  } catch (falha) {
    console.warn("meu_retrato:", falha);
  }
  // Um desenho mais novo já começou: ele é quem pinta.
  if (vez !== vezDoPerfilDaEntrada) return;

  // Sem nome escolhido, o travessão — e não um exemplo. Um nome de exemplo no
  // rodapé é um nome que a pessoa acha que já é o dela.
  // No desktop o rodapé e o editor mostram o mesmo nome. O apelido desta
  // máquina pode ser anterior ao perfil e continua disponível como reserva.
  const exibido = CASCA.perfilDesktop && padrao?.nome_exibido?.trim();
  const nome = exibido || apelido;
  $("boot-perfil-nome").textContent = nome || "—";
  // COMEÇAR e JÁ TENHO AS 24 PALAVRAS são de quem ainda não escolheu o nome
  // (a primeira abertura, com a identidade recém-criada pelo app). Com um nome
  // escolhido, a pessoa já começou: as duas saem da boas-vindas.
  porOEscondido($("boas-vindas-acoes"), Boolean(nome));

  // As variáveis vão no botão: o contorno é o dele, e a bolinha herda o miolo.
  const botao = $("boot-perfil");
  const quadrado = $("boot-perfil-inicial");
  const miolo = typeof retrato === "string" && retrato !== "" ? retrato : null;
  // A capa do padrão (que enche o botão); sem ela, a cor dele no contorno; sem
  // padrão legível, a cor de sempre (o `tela-boot.css` cai no laranja da marca).
  const contorno = typeof padrao?.capa?.url === "string" && padrao.capa.url !== "" ? padrao.capa.url : null;
  const cor = /^#[0-9a-fA-F]{6}$/.test(padrao?.cor ?? "") ? padrao.cor.toLowerCase() : null;
  // O que ficou de antes: a imagem escrita direto no fundo, e as variáveis da
  // 2.0.4 (`pintarImagemDaEntrada` diz por que saíram).
  quadrado.style.removeProperty("background-image");
  botao.style.removeProperty("--entrada-miolo");
  botao.style.removeProperty("--entrada-contorno");
  pintarImagemDaEntrada(botao, "boot-perfil-capa", contorno, true);
  porNoEstiloDaEntrada(botao, "--entrada-contorno-cor", cor);
  botao.dataset.contorno = contorno ? "capa" : "cor";
  if (miolo) {
    quadrado.dataset.comRetrato = "sim";
    // A inicial sai; a foto fica (ela é um filho, e não o texto).
    for (const no of [...quadrado.childNodes]) if (no.nodeType === Node.TEXT_NODE) no.remove();
  } else {
    delete quadrado.dataset.comRetrato;
    quadrado.textContent = (nome || "?").trim().charAt(0).toUpperCase();
  }
  pintarImagemDaEntrada(quadrado, "boot-perfil-foto", miolo);
}

$("boot-perfil").addEventListener("click", () => {
  if (CASCA.perfilDesktop) $("boot-perfil").focus({ preventScroll: true });
  abrirPerfil()
    .then(desenharPerfilDaEntrada)
    .catch((falha) => console.warn("abrir o perfil:", falha));
});

desenharPerfilDaEntrada().catch((falha) => console.warn("perfil da entrada:", falha));

// As ações da boas-vindas (protótipo `Entry.tsx`): COMEÇAR é o nome, pelo mesmo
// «Seu perfil» do botão do alto; JÁ TENHO AS 24 PALAVRAS abre a Conta já no
// campo de recuperar (`camada-conta.js`).
$("boas-vindas-comecar").addEventListener("click", () => $("boot-perfil").click());
$("boas-vindas-palavras").addEventListener("click", () => {
  const abrindo = abrirServer("tela-boot");
  abrirSecao("secao-conta");
  Promise.resolve(abrindo)
    .then(() => $("conta-palavras")?.focus())
    .catch((falha) => console.warn("abrir a recuperação:", falha));
});


// --------------------------------------------------------------------------
// Preparar o servidor antes de levantá-lo
// --------------------------------------------------------------------------

/** Qual servidor guardado a próxima chamada a `hospedar` deve levantar. */
let servidorEscolhido = null;

/**
 * A imagem escolhida e recortada no setup, já virada em ícone pelo Rust
 * (`recortar_icone_para_o_novo`), esperando o servidor nascer.
 */
let iconePreparado = null;

/**
 * A prévia (`data:`) do banner escolhido e recortado no setup, ou `null`. O
 * banner pronto espera no Rust (`recortar_banner_para_o_novo`), e não aqui.
 */
let bannerPreparado = null;

/**
 * **O nome, a imagem e o banner escolhidos ao criar, esperando a entrada como
 * dono** (teste do dono, 04/12/2026: «ele criou "teste" e entrou "Casa"»).
 *
 * `{ aqui, alvo, nome, icone, banner }`: `aqui` para o servidor que esta janela
 * sobe (casado pela bandeira `nossoServidor` do `conectar`), ou o `alvo` que a
 * VPS do SEELE devolveu no convite de dono. `banner` diz se há um esperando no
 * Rust.
 *
 * O servidor nasce com o nome padrão nos dois caminhos: o daqui sobe antes de
 * existir conexão, e o da frota recebe o nome só como rótulo do convite de dono
 * (o `seeled` da frota não tem nome de partida). Quem os aplica é esta janela,
 * pela conexão, **antes** de a sessão abrir (`depoisDeConectar`): o cabeçalho e
 * a lista de servidores já nascem com o nome e a imagem certos, e o dono não
 * refaz nada depois. Antes, o caminho daqui aplicava depois do `hospedar`, e o
 * da VPS do SEELE não aplicava nada.
 */
let aparenciaDoNovo = null;

/**
 * A aparência escolhida, se esta entrada é a do servidor que acabou de nascer:
 * tirada (vale uma vez), ou `null`.
 */
function tomarAAparenciaDoNovo(alvo, nossoServidor) {
  const pedida = aparenciaDoNovo;
  if (!pedida || (pedida.aqui ? !nossoServidor : pedida.alvo !== alvo)) return null;
  aparenciaDoNovo = null;
  return pedida;
}

/**
 * Aplica o nome, a imagem e o banner escolhidos, já dentro do servidor novo,
 * como dono. Cada um por si: um que falha não segura os outros nem a entrada,
 * e a falha vai ao registro (o dono ainda tem CONFIGURAÇÕES › NOME E IMAGEM).
 */
async function aplicarAAparenciaDoNovo(pedida) {
  // A versão animada de um GIF (protocolo 18) sobe depois do PNG que ela anima,
  // como nas Configurações; ela espera no Rust (`recortar_icone_para_o_novo`),
  // e sem o PNG aplicado não vai.
  let iconeAplicado = false;
  const passos = [
    ["renomear_server", pedida.nome ? () => invoke("renomear_server", { name: pedida.nome }) : null],
    ["aplicar_icone_do_server", pedida.icone
      ? async () => {
        await invoke("aplicar_icone_do_server", { icone: pedida.icone });
        iconeAplicado = true;
      }
      : null],
    ["enviar_icone_animado_do_novo", pedida.icone
      ? () => (iconeAplicado ? invoke("enviar_icone_animado_do_novo", { icone: pedida.icone }) : null)
      : null],
    ["enviar_banner_do_novo", pedida.banner ? () => invoke("enviar_banner_do_novo") : null],
  ];
  for (const [comando, passo] of passos) {
    if (!passo) continue;
    try {
      await passo();
    } catch (falha) {
      const dito = falha instanceof Error ? String(falha) : JSON.stringify(falha);
      registrarNoAnfitriao("criar", `${comando} no servidor recém-criado falhou: ${dito}`, "aviso");
    }
  }
}

/**
 * A linha de servidor escolhida, como `linhas_para_hospedar` a devolve, ou
 * `null` para «a desta janela».
 */
let linhaEscolhida = null;

/**
 * A versão escolhida para a VPS do SEELE: o id da linha (`LinhaParaHospedar.linha`),
 * sempre dito (a desta janela, se a VPS a hospeda, é a padrão), ou `null`
 * antes de a lista ser desenhada. Separada de `linhaEscolhida` porque a escolha
 * quer dizer outra coisa lá: aqui, outra versão abre em outra janela; na VPS,
 * é a versão do `seeled` que a frota sobe, e esta janela entra como dono.
 */
let linhaDaVps = null;

/**
 * As versões que a VPS do SEELE hospeda agora (`TelaDoPremium.linhas_na_vps`),
 * ou, sem resposta, só a desta janela.
 */
function linhasNaVps(linhas) {
  const ditas = premiumDoPreparar?.linhas_na_vps;
  if (Array.isArray(ditas) && ditas.length > 0) return new Set(ditas);
  return new Set(linhas.filter((l) => l.esta).map((l) => l.linha));
}

/**
 * O servidor guardado cuja versão a tela de preparar pergunta, ou `null` para
 * um servidor novo (`hospedarDaLista`).
 */
let prepararExistente = null;

/**
 * Mostra a tela de preparar, com as versões e a regra da imagem.
 *
 * Com `existente`, ela pergunta só a versão que vai hospedar aquele servidor:
 * o nome e a imagem de um servidor novo somem.
 */
async function abrirPreparar(existente = null) {
  iconePreparado = null;
  bannerPreparado = null;
  aparenciaDoNovo = null;
  linhaDaVps = null;
  invoke("esquecer_banner_do_novo").catch((falha) => console.warn("esquecer_banner_do_novo:", falha));
  linhaEscolhida = null;
  prepararExistente = existente;
  $("preparar-do-novo").hidden = existente !== null;
  $("preparar-titulo").textContent =
    existente === null ? "Configurar servidor" : "Servidor que já existia neste computador";
  // O anúncio diz o que a tela mostra: com o nome e a imagem escondidos, ele
  // não pode prometê-los. Os dois rótulos que estão na tela, sem frase nova.
  $("tela-preparar").dataset.anuncio =
    existente === null
      ? "Escolha nome, imagem e versão."
      : "Servidor que já existia neste computador. Escolha a versão.";
  $("preparar-erro").hidden = true;
  $("preparar-etapa").hidden = true;
  $("preparar-versao-aviso").hidden = true;
  pintarIconePreparado();
  pintarBannerPreparado();
  // Quem pode entrar volta ao portão, que é o padrão, e nenhuma senha de uma
  // visita anterior a esta tela fica nos campos.
  $("preparar-porta-portao").checked = true;
  esquecerASenhaPreparada();
  desenharAPortaPreparada();
  // Onde roda volta a este computador, e a VPS do SEELE nasce apagada até o
  // Rust dizer que pode (logo abaixo, sem segurar a tela).
  premiumDoPreparar = null;
  $("preparar-onde-aqui").checked = true;
  desenharOndeORoda();
  if (existente === null) perguntarOPremium();

  guardarFoco("tela-boot");
  $("tela-boot").hidden = true;
  $("tela-preparar").hidden = false;
  abrirTela("tela-preparar");

  // A regra vem do Rust pelo mesmo motivo que na tela de configuração: dois
  // números escritos à mão divergem do protocolo um dia.
  //
  // **Os nomes são `limite_bytes` e `lado`**, que é o que `RegrasDoIcone`
  // serializa. Eu tinha escrito `teto_em_bytes` e `lado_maximo`, e a tela
  // mostrava `Até NaN KiB, undefined px de lado` — porque ler um campo que não
  // existe não lança, não avisa, e chega inteiro até a frase.
  const regra = $("preparar-icone-regra");
  try {
    const regras = await invoke("regras_do_icone_do_server");
    // Conferido antes de entrar na frase: um número que não veio vira `NaN` na
    // conta e `undefined` no texto, e a tela prefere não prometer um limite a
    // prometer um que não sabe.
    const kib = Number(regras?.limite_bytes);
    const lado = Number(regras?.lado);
    regra.textContent =
      Number.isFinite(kib) && Number.isFinite(lado)
        ? `Até ${Math.round(kib / 1024)} KiB, ${lado} px de lado. ` +
          `Fotos grandes são reduzidas neste computador.`
        : "Uma foto maior é reduzida aqui mesmo.";
  } catch (falha) {
    console.warn("regras do ícone:", falha);
    regra.textContent = "Uma foto maior é reduzida aqui mesmo.";
  }

  // A regra da senha, pelo mesmo motivo: o mínimo é do Rust, que é quem recusa.
  try {
    regrasDaSenhaDoServidor = await invoke("regras_da_senha_do_server");
  } catch (falha) {
    console.warn("regras da senha:", falha);
    regrasDaSenhaDoServidor = null;
  }
  desenharAPortaPreparada();

  await desenharVersoesParaHospedar();
}

/** Volta para a tela de entrada sem hospedar nada. */
function fecharPreparar() {
  esquecerASenhaPreparada();
  $("tela-preparar").hidden = true;
  if (!prepararVeioDaLista) return voltarDaHospedagem();
  $("tela-servidores").hidden = false;
  voltarParaTela("tela-servidores");
}

// ------------------------------------------- quem pode entrar no servidor novo
//
// A escolha da tela de preparar: COM A SUA APROVAÇÃO (a portaria, o padrão de
// sempre) ou COM SENHA. O `hospedar` do Rust a grava antes da primeira conexão;
// aqui se desenha, se confere e se esquece.

/**
 * A regra da senha, como o Rust a manda (`regras_da_senha_do_server`): o
 * mínimo de caracteres e o teto em bytes. `null` até a resposta, e se ela não
 * vier: a tela então não diz número nenhum, e quem recusa é o `hospedar`.
 */
let regrasDaSenhaDoServidor = null;

/** Tira a senha dos dois campos, e os volta a pontos. */
function esquecerASenhaPreparada() {
  for (const campo of ["preparar-senha", "preparar-senha-de-novo"]) {
    $(campo).value = "";
    $(campo).type = "password";
  }
  const mostrar = $("preparar-senha-mostrar");
  mostrar.setAttribute("aria-pressed", "false");
  mostrar.textContent = FRASES_DA_PORTA_AO_HOSPEDAR.mostrar;
  $("preparar-senha-erro").hidden = true;
  $("preparar-senha-erro").textContent = "";
}

/** Escreve as duas linhas e a regra, e mostra os campos só com COM SENHA. */
function desenharAPortaPreparada() {
  const f = FRASES_DA_PORTA_AO_HOSPEDAR;
  $("preparar-porta-portao-nota").textContent = f.notaDoPortao;
  $("preparar-porta-senha-nota").textContent = f.notaDaSenha;
  $("preparar-senha-regra").textContent = f.regra(Number(regrasDaSenhaDoServidor?.minimo));
  const comSenha = $("preparar-porta-senha").checked;
  $("preparar-senha-campos").hidden = !comSenha;
  if (!comSenha) esquecerASenhaPreparada();
}

/**
 * A senha escolhida, conferida como o Rust confere
 * (`senha_do_servidor::conferir`): `{ senha }`, com `null` para o portão, ou
 * `{ recusa, campo }` com o nome da recusa e o campo a que o foco volta.
 *
 * Conferida aqui também, e não só lá, porque o `criar_servidor` vem antes do
 * `hospedar`: uma senha recusada só pelo Rust deixaria na lista um servidor
 * que nunca subiu.
 */
function lerAPortaPreparada() {
  if (!$("preparar-porta-senha").checked) return { senha: null };
  const senha = $("preparar-senha").value;
  const regrasDaSenha = regrasDaSenhaDoServidor;
  if (senha.trim() === "") return { recusa: "Vazia", campo: "preparar-senha" };
  if (senha.trim() !== senha) return { recusa: "ComEspacoNaPonta", campo: "preparar-senha" };
  if (Number.isFinite(regrasDaSenha?.minimo) && [...senha].length < regrasDaSenha.minimo) {
    return { recusa: "Curta", campo: "preparar-senha" };
  }
  if (Number.isFinite(regrasDaSenha?.maximo_em_bytes) && bytesDe(senha) > regrasDaSenha.maximo_em_bytes) {
    return { recusa: "Longa", campo: "preparar-senha" };
  }
  if ($("preparar-senha-de-novo").value !== senha) {
    return { recusa: "NaoConfere", campo: "preparar-senha-de-novo" };
  }
  return { senha };
}

/**
 * Diz a recusa logo abaixo do campo, e leva o teclado a ele.
 *
 * **A frase é rolada à vista**: numa janela baixa o conteúdo desta tela rola,
 * e o foco sozinho traz o campo e deixa a recusa debaixo da barra de ações —
 * a pessoa via o cursor voltar ao campo sem saber por quê (visto no retrato de
 * 900×600 da bancada `porta-ao-hospedar.cjs`).
 */
function recusarASenhaPreparada(recusa, campo) {
  const erro = $("preparar-senha-erro");
  erro.hidden = false;
  erro.textContent = fraseDaSenhaRecusada(recusa, Number(regrasDaSenhaDoServidor?.minimo));
  $(campo).focus();
  erro.scrollIntoView({ block: "nearest" });
}

for (const opcao of ["preparar-porta-portao", "preparar-porta-senha"]) {
  $(opcao).addEventListener("change", desenharAPortaPreparada);
}

// ------------------------------------------- onde o servidor novo roda
//
// NESTE COMPUTADOR, o de sempre, ou NA VPS DO SEELE (desenho de hospedagem,
// nomes e Premium, 03/12/2026, pedaço F). Quem diz se a VPS se acende é o
// Rust (`estado_do_premium`): a chave geral do serviço, a credencial da conta
// e uma frota a quem pedir. A credencial nunca chega aqui; a tela só vê o
// resumo.

/**
 * O resumo do Premium (`TelaDoPremium`, de `premium.rs`), ou `null` antes da
 * resposta e quando ela não vem: aí a VPS fica apagada, com o selo.
 */
let premiumDoPreparar = null;

/** Pergunta o Premium ao Rust e redesenha. Nunca segura a tela. */
async function perguntarOPremium() {
  try {
    premiumDoPreparar = await invoke("estado_do_premium");
  } catch (falha) {
    console.warn("estado_do_premium:", falha);
    premiumDoPreparar = null;
  }
  desenharOndeORoda();
}

/** Escreve as duas linhas e o selo, e acende a VPS só com o direito. */
function desenharOndeORoda() {
  const f = FRASES_DE_ONDE_O_SERVIDOR_RODA;
  const p = premiumDoPreparar;
  const pode = p?.pode_hospedar_na_vps === true;
  const vps = $("preparar-onde-vps");
  vps.disabled = !pode;
  if (!pode && vps.checked) $("preparar-onde-aqui").checked = true;
  $("preparar-onde-aqui-nota").textContent = f.notaDaqui;
  $("preparar-onde-vps-selo").textContent = pode ? f.seloPremium : f.seloEmBreve;
  $("preparar-onde-vps-nota").textContent = pode
    ? f.notaPode(Number(p.servidores_na_vps))
    : !p?.premium_ligado
      ? f.notaEmBreve
      : !p.com_conta
        ? f.notaSemConta
        : f.notaSemCota;
  const naVps = pode && vps.checked;
  const antes = $("tela-preparar").dataset.onde;
  $("tela-preparar").dataset.onde = naVps ? "vps" : "aqui";
  // **O mesmo setup nos dois lugares** (teste do dono, 04/12/2026): a versão e
  // quem pode entrar continuam à vista com a VPS escolhida, e a lista de
  // versões muda de sentido — lá é a versão que a frota sobe.
  if (antes !== $("tela-preparar").dataset.onde) {
    desenharVersoesParaHospedar().catch((falha) => console.warn("versoes:", falha));
    desenharOBotaoDoPreparar();
  }
}

/** O rótulo do HOSPEDAR, pelo lugar e pela versão escolhidos. */
function desenharOBotaoDoPreparar() {
  const naVps = $("tela-preparar").dataset.onde === "vps";
  const l = linhaEscolhida;
  $("preparar-confirmar").textContent =
    naVps || l === null
      ? "Ligar servidor"
      : `${l.instalada ? "Abrir" : "Baixar e abrir"} a versão ${l.servidor}`;
}

for (const opcao of ["preparar-onde-aqui", "preparar-onde-vps"]) {
  $(opcao).addEventListener("change", desenharOndeORoda);
}

/**
 * **HOSPEDAR na VPS do SEELE**: pede o servidor à frota (`hospedar_na_vps_do_seele`,
 * que espera a máquina ficar pronta) e entra como dono pelo convite que ela
 * devolve, pelo caminho de qualquer link colado (`lerOQueFoiColado` e
 * `irParaOServidor`), que confere o servidor. O convite de dono vale uma vez e
 * não é guardado aqui.
 */
async function hospedarNaVpsDoSeele(nome, linha = null, senha = null) {
  const f = FRASES_DE_ONDE_O_SERVIDOR_RODA;
  const etapa = $("preparar-etapa");
  etapa.hidden = false;
  etapa.textContent = f.etapa;
  const avisoDeEspera = setTimeout(() => { etapa.textContent = f.esperando; }, 4_000);
  let convite;
  try {
    // A versão escolhida e a senha (`null`: com a sua
    // aprovação) vão ao Rust, que manda à frota só o hash da senha
    // (`premium::hospedar_na_vps`): o texto claro não sai deste computador.
    convite = await invoke("hospedar_na_vps_do_seele", { nome, linha, senha });
  } catch (falha) {
    etapa.hidden = true;
    // **A frota desligada é o «em breve»**: a opção volta a se apagar, com o
    // selo, como se o Rust tivesse dito isso ao abrir a tela.
    if (falha === "frota_desligada" || falha === "premium_em_breve") {
      premiumDoPreparar = { ...(premiumDoPreparar ?? {}), premium_ligado: false, pode_hospedar_na_vps: false };
      desenharOndeORoda();
    }
    throw { fraseDaVps: f.recusas[falha] ?? fraseDeErro(falha) };
  } finally {
    clearTimeout(avisoDeEspera);
  }
  etapa.textContent = f.entrando;
  const lido = await lerOQueFoiColado(convite);
  if (!lido?.entrar) throw { fraseDaVps: lido?.recusa ?? f.recusas.frota_resposta };
  const { alvo, token, linkColado } = lido.entrar;
  // A aparência escolhida espera a entrada como dono neste alvo
  // (`aparenciaDoNovo`): a frota não a leva ao `seeled`.
  const pedida = { alvo, nome, icone: iconePreparado, banner: bannerPreparado !== null };
  aparenciaDoNovo = pedida;
  $("tela-preparar").hidden = true;
  $("tela-boot").hidden = false;
  voltarParaTela("tela-boot");
  // Da entrada direto para a sessão, sem tela no meio: era daqui que a
  // entrada parava em «Entrar no servidor» (`entrarNaAutenticacao`).
  await irParaOServidor(alvo, null, token, nome || undefined, linkColado);
  if (aparenciaDoNovo === pedida) aparenciaDoNovo = null;
}

// A recusa some quando a pessoa volta a digitar: ela é sobre o que estava no
// campo, e não sobre o que está sendo escrito agora.
for (const campo of ["preparar-senha", "preparar-senha-de-novo"]) {
  $(campo).addEventListener("input", () => {
    $("preparar-senha-erro").hidden = true;
  });
}

$("preparar-senha-mostrar").addEventListener("click", () => {
  const botao = $("preparar-senha-mostrar");
  const mostrando = botao.getAttribute("aria-pressed") !== "true";
  botao.setAttribute("aria-pressed", String(mostrando));
  botao.textContent = mostrando
    ? FRASES_DA_PORTA_AO_HOSPEDAR.ocultar
    : FRASES_DA_PORTA_AO_HOSPEDAR.mostrar;
  for (const campo of ["preparar-senha", "preparar-senha-de-novo"]) {
    $(campo).type = mostrando ? "text" : "password";
  }
});

// **Enter segue e Esc volta**, na tela inteira: Enter num campo ou numa opção
// é o HOSPEDAR da barra de baixo, e Esc é o VOLTAR. Num botão o Enter continua
// sendo o do botão, e com o HOSPEDAR apagado (uma subida em curso) nenhum dos
// dois faz nada.
$("tela-preparar").addEventListener("keydown", (evento) => {
  if (evento.defaultPrevented || evento.isComposing) return;
  if ($("preparar-confirmar").disabled) return;
  if (evento.key === "Escape") {
    evento.preventDefault();
    fecharPreparar();
    return;
  }
  if (evento.key === "Enter" && evento.target instanceof HTMLInputElement) {
    evento.preventDefault();
    confirmarPreparar().catch((falha) => console.warn("hospedar:", falha));
  }
});

/** Desenha a prévia do banner escolhido, ou a ausência dele. */
function pintarBannerPreparado() {
  const previa = $("preparar-banner-previa");
  if (bannerPreparado) {
    previa.src = bannerPreparado;
    previa.hidden = false;
  } else {
    previa.removeAttribute("src");
    previa.hidden = true;
  }
  $("preparar-banner-vazio").hidden = Boolean(bannerPreparado);
  $("preparar-banner-tirar").hidden = !bannerPreparado;
}

/**
 * **O seletor e o recorte do setup**, os mesmos das Configurações
 * (`escolherIcone` em `tela-server.js`, `escolherBannerDoServidor` em
 * `banner-do-servidor.js`): o quadrado para a imagem e o 3:1 para o banner.
 * A diferença é o fim: aqui não há servidor ainda, então o Rust corta e
 * devolve (o ícone) ou guarda (o banner), e a entrada como dono os aplica.
 * Desistir em qualquer passo não muda nada e solta a imagem que esperava.
 */
async function escolherParaONovo(lado) {
  const icone = lado === "Servidor";
  const botao = $(icone ? "preparar-icone-escolher" : "preparar-banner-escolher");
  const erro = $("preparar-erro");
  erro.hidden = true;
  botao.disabled = true;
  try {
    const escolhida = await invoke(icone ? "escolher_imagem_do_server_para_recortar" : "escolher_banner_para_recortar");
    // `escolheu: false` é ter fechado o seletor sem escolher, e não é falha.
    if (!escolhida?.escolheu) return;
    // O servidor que nasce desta janela fala o 18: o GIF do ícone sobe também
    // animado (`enviar_icone_animado_do_novo`), e o recorte não diz que ele
    // fica parado.
    const recorte = await recortarAImagem({ lado, ...escolhida, animaNoServidor: icone });
    if (!recorte) {
      invoke("esquecer_imagem_a_recortar", { alca: escolhida.alca })
        .catch((falha) => console.warn("esquecer_imagem_a_recortar:", falha));
      return;
    }
    if (icone) {
      iconePreparado = await invoke("recortar_icone_para_o_novo", { alca: escolhida.alca, recorte });
      pintarIconePreparado();
    } else {
      bannerPreparado = await invoke("recortar_banner_para_o_novo", { alca: escolhida.alca, recorte });
      pintarBannerPreparado();
    }
  } catch (falha) {
    erro.hidden = false;
    erro.textContent = fraseDaImagemDoPerfil(falha);
  } finally {
    botao.disabled = false;
    botao.focus({ preventScroll: true });
  }
}

/** Desenha a prévia da imagem escolhida, ou a ausência dela. */
function pintarIconePreparado() {
  const previa = $("preparar-icone-previa");
  if (iconePreparado) {
    previa.src = uriDeIcone(iconePreparado);
    previa.hidden = false;
  } else {
    previa.removeAttribute("src");
    previa.hidden = true;
  }
  $("preparar-icone-vazio").hidden = Boolean(iconePreparado);
  $("preparar-icone-tirar").hidden = !iconePreparado;
}

/**
 * Lista as versões do servidor em que se pode hospedar — ADR 0046, com a
 * emenda de 08/10/2026.
 *
 * A desta janela primeiro, e é a padrão. As outras vêm do catálogo guardado,
 * com as APIs de MOD que cada uma roda (a 0.15 roda 3, 4 e 5), e as que não
 * estão nesta máquina dizem que serão baixadas. **Sempre visível, mesmo com uma
 * só**: um bloco que some e uma coisa que não existe são indistinguíveis para
 * quem olha, e a pergunta que chegou foi «não mostra as versões disponíveis».
 *
 * Sem «linha» no texto da tela: o ADR 0033 tirou a palavra da interface.
 */
async function desenharVersoesParaHospedar() {
  let linhas = [];
  try {
    linhas = await invoke("linhas_para_hospedar");
  } catch (falha) {
    console.warn("linhas para hospedar:", falha);
  }
  $("preparar-versoes").hidden = linhas.length === 0;
  if (linhas.length === 0) return;
  const naVps = $("tela-preparar").dataset.onde === "vps";
  const daVps = linhasNaVps(linhas);
  const fv = FRASES_DE_ONDE_O_SERVIDOR_RODA.versoes;
  // Na VPS, a escolhida tem de ser uma que ela hospeda: a desta janela, se
  // ela hospedar, ou a primeira que ela disser.
  if (naVps && !daVps.has(linhaDaVps)) {
    linhaDaVps = (linhas.find((l) => l.esta && daVps.has(l.linha)) ?? linhas.find((l) => daVps.has(l.linha)))?.linha ?? null;
  }
  // O aviso de «outra janela» é deste computador; na VPS ele não vale.
  $("preparar-versao-aviso").hidden = naVps || linhaEscolhida === null;

  repovoar(
    $("preparar-lista-versoes"),
    linhas.map((l) => {
      const item = elemento("li");
      const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
      const texto = elemento("span", "server-dispositivo-nome");
      texto.append(elemento("span", "mods-id", `Versão ${l.servidor} do servidor`));
      const apis = l.apis.length > 0 ? `versão dos mods: ${l.apis.join(", ")}` : "sem mods";
      const compatibilidade = elemento("details", "preparar-compatibilidade");
      compatibilidade.append(elemento("summary", "mods-versao", "Compatibilidade"));
      compatibilidade.append(elemento("span", "mods-versao", apis));
      texto.append(compatibilidade);
      if (naVps) {
        texto.append(elemento("span", "mods-versao", daVps.has(l.linha) ? fv.naVps : fv.foraDaVps));
      } else if (l.esta) {
        texto.append(elemento("span", "mods-versao", "esta janela"));
      } else if (!l.instalada) {
        texto.append(
          elemento(
            "span",
            "mods-versao",
            l.tem_pacote ? "vai ser baixada" : "não existe para este sistema",
          ),
        );
      }
      caixa.append(texto);

      const botao = elemento("button", "botao-fantasma");
      botao.type = "button";
      const escolhida = naVps
        ? linhaDaVps === l.linha
        : l.esta ? linhaEscolhida === null : linhaEscolhida?.linha === l.linha;
      botao.textContent = escolhida ? "Escolhida" : "Usar esta";
      botao.disabled = naVps
        ? escolhida || !daVps.has(l.linha)
        : escolhida || (!l.esta && !l.instalada && !l.tem_pacote);
      botao.addEventListener("click", () => escolherVersaoParaHospedar(l));
      caixa.append(botao);
      item.append(caixa);
      return item;
    }),
  );
}

/**
 * Escolhe a versão do servidor em que hospedar, e diz o que isso muda.
 *
 * `porque` abre a frase quando quem escolheu foi uma saída, e não a pessoa: a
 * de um MOD de API antiga (o corte da API 6; tarefa 13 do plano da F3, Step
 * 5b) diz qual MOD leva àquela versão.
 */
function escolherVersaoParaHospedar(l, porque = "") {
  // Na VPS do SEELE a escolha é a versão que a frota sobe: nada abre em outra
  // janela, e o nome, a imagem e quem pode entrar continuam valendo daqui.
  if ($("tela-preparar").dataset.onde === "vps") {
    linhaDaVps = l.linha;
    desenharVersoesParaHospedar().catch((f) => console.warn("versoes:", f));
    return;
  }
  linhaEscolhida = l.esta ? null : l;
  // **A frase existe porque o nome, a imagem e as conversas não
  // atravessam.** Quem hospeda passa a ser a outra janela, com as
  // conversas daquela versão do servidor, e o protocolo só aceita
  // `rename_server` de dentro dela.
  const aviso = $("preparar-versao-aviso");
  aviso.hidden = linhaEscolhida === null;
  if (linhaEscolhida !== null) {
    aviso.textContent =
      porque +
      "Este servidor vai abrir em outra janela do SEELE, com as conversas daquela versão. " +
      `${CONVERSAS_NAO_PASSAM} Nome, imagem e quem pode entrar você escolhe lá.` +
      (l.perde_conversas ? " Neste computador ele ainda não tem conversas." : "");
  }
  desenharOBotaoDoPreparar();
  desenharVersoesParaHospedar().catch((f) => console.warn("versoes:", f));
}

$("preparar-voltar").addEventListener("click", fecharPreparar);

$("preparar-icone-escolher").addEventListener("click", () => {
  escolherParaONovo("Servidor").catch((falha) => console.warn("imagem do novo:", falha));
});

$("preparar-icone-tirar").addEventListener("click", () => {
  iconePreparado = null;
  pintarIconePreparado();
});

$("preparar-banner-escolher").textContent = FRASES_DO_BANNER.escolher;
$("preparar-banner-vazio").textContent = FRASES_DO_BANNER.vazio;
$("preparar-banner-regra").textContent = FRASES_DO_BANNER.regra;

$("preparar-banner-escolher").addEventListener("click", () => {
  escolherParaONovo("Banner").catch((falha) => console.warn("banner do novo:", falha));
});

$("preparar-banner-tirar").addEventListener("click", () => {
  bannerPreparado = null;
  pintarBannerPreparado();
  invoke("esquecer_banner_do_novo").catch((falha) => console.warn("esquecer_banner_do_novo:", falha));
});

$("preparar-confirmar").addEventListener("click", () => {
  confirmarPreparar().catch((falha) => console.warn("hospedar:", falha));
});

/**
 * Leva as três escolhas adiante.
 *
 * Dois desfechos, e eles não são variações do mesmo: com outra versão, quem
 * hospeda é outro processo e esta janela só o abre; com esta, é o caminho de
 * sempre — `hospedar`, conectar, e só então o nome e a imagem, que são verbos
 * de protocolo e não existem antes de haver conexão.
 */
async function confirmarPreparar() {
  const erro = $("preparar-erro");
  const confirmar = $("preparar-confirmar");
  erro.hidden = true;
  confirmar.disabled = true;

  const nomePublico = (nomePublicoDoPedido ?? "").trim() || null;

  try {
    // **Na VPS do SEELE**: a frota hospeda, e esta janela só entra como dono.
    // A versão e a porta deste computador não valem para lá (a tela as tirou),
    // e por isso esta pergunta vem antes da versão escolhida.
    if (prepararExistente === null && $("tela-preparar").dataset.onde === "vps") {
      const nome = $("preparar-nome").value.trim();
      // O mesmo teto do caminho daqui, antes de pedir: o nome chega ao
      // `renomear_server` só depois da entrada, com o servidor já criado.
      const grandeDemais = await passaDoTeto("nome_do_servidor", nome);
      if (grandeDemais) {
        erro.hidden = false;
        erro.textContent = grandeDemais;
        $("preparar-nome").focus();
        return;
      }
      // Quem pode entrar, conferido como no caminho daqui antes de pedir: uma
      // senha que não serve é dita ao lado do campo, e nada é pedido.
      const porta = lerAPortaPreparada();
      if (porta.recusa) {
        recusarASenhaPreparada(porta.recusa, porta.campo);
        return;
      }
      esquecerASenhaPreparada();
      await hospedarNaVpsDoSeele(nome, linhaDaVps, porta.senha);
      return;
    }
    if (linhaEscolhida !== null) {
      const etapa = $("preparar-etapa");
      etapa.hidden = false;
      if (!linhaEscolhida.instalada) {
        etapa.textContent = `Baixando o SEELE ${linhaEscolhida.servidor}…`;
        try {
          await invoke("baixar_versao", { linha: linhaEscolhida.linha });
        } catch (falha) {
          // Já estar guardada não é falha: o que se quer depois é abrir.
          if (!(falha && typeof falha === "object" && "JaInstalada" in falha)) throw falha;
        }
      }
      await invoke("abrir_versao", {
        versao: null,
        linha: linhaEscolhida.linha,
        hospedar: true,
        nomePublico,
        link: null,
      });
      etapa.textContent =
        `O SEELE ${linhaEscolhida.servidor} abriu em outra janela.`;
      return;
    }

    // **Registrar antes de levantar.** Um registro com um servidor que nunca
    // subiu se explica; um servidor no ar que ninguém pediu, não.
    if (prepararExistente !== null) {
      const id = prepararExistente;
      $("tela-preparar").hidden = true;
      await hospedarGuardado(id);
      return;
    }

    const nome = $("preparar-nome").value.trim();
    // O teto do fio, em bytes, antes de subir (pendência 58, item 55): o nome
    // só chega ao `renomear_server` depois da entrada, e o núcleo o recusaria
    // calado com o servidor já no ar.
    const grandeDemais = await passaDoTeto("nome_do_servidor", nome);
    if (grandeDemais) {
      erro.hidden = false;
      erro.textContent = grandeDemais;
      $("preparar-nome").focus();
      return;
    }
    // **Quem pode entrar, conferido antes de registrar o servidor**: uma senha
    // que não serve é dita ao lado do campo, e nada é criado nem sobe.
    const porta = lerAPortaPreparada();
    if (porta.recusa) {
      recusarASenhaPreparada(porta.recusa, porta.campo);
      return;
    }
    const guardado = await invoke("criar_servidor", { nome });
    servidorEscolhido = guardado.id;
    // Lida, a senha sai dos campos: daqui em diante ela só existe nesta
    // chamada, até o `hospedar` do Rust.
    esquecerASenhaPreparada();

    // A entrada volta, e com ela o foco: `hospedar()` desenha o progresso lá.
    $("tela-preparar").hidden = true;
    $("tela-boot").hidden = false;
    voltarParaTela("tela-boot");
    // O nome, a imagem e o banner viajam pela conexão: esperam a entrada como
    // dono (`depoisDeConectar`), que os aplica antes de a sessão abrir.
    const pedida = { aqui: true, nome, icone: iconePreparado, banner: bannerPreparado !== null };
    aparenciaDoNovo = pedida;
    await hospedar(porta.senha);
    // Subiu e entrou, e a aparência já foi tirada; ou não entrou, e ela não
    // pode ficar esperando para cair em outro servidor desta máquina depois.
    if (aparenciaDoNovo === pedida) aparenciaDoNovo = null;
  } catch (falha) {
    // Se `hospedar` já mostrou o erro na tela de entrada, esta linha não é
    // alcançada — ela cobre o nome, a imagem e a abertura de outra versão, que
    // sem isto falhariam sem dizer nada.
    if (!$("tela-preparar").hidden) {
      erro.hidden = false;
      // As recusas do launcher têm frases próprias em `camada-versoes.js`; o
      // resto cai na `fraseDeErro` de sempre, que é para onde ela devolve.
      erro.textContent = falha?.fraseDaVps ?? fraseDaVersao(falha);
    }
  } finally {
    confirmar.disabled = false;
  }
}


/**
 * O teclado aberto sobre um campo: `html[data-teclado]` existe enquanto o `visualViewport` está bem menor que a janela e um campo tem o foco.
 * A barra de ações das telas de área útil (`.area-barra`, `base.css`) sai de cena nesse intervalo, no celular, e o campo nunca fica debaixo
 * dela; fechado o teclado, ela volta. Só apresentação: nada aqui muda o que uma tela faz.
 */
(function acompanharOTeclado() {
  const vista = window.visualViewport;
  if (!vista) return;
  const raiz = document.documentElement;
  const conferir = () => {
    const campo = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement ? document.activeElement.tagName : "");
    raiz.toggleAttribute("data-teclado", campo && window.innerHeight - vista.height > 150);
  };
  vista.addEventListener("resize", conferir);
  document.addEventListener("focusin", conferir);
  document.addEventListener("focusout", () => setTimeout(conferir, 50));
})();
