// SEELE — enum → frase, para toda tela.
//
// A fronteira erro→texto do produto fica aqui, e é por isso que nenhuma
// mensagem para gente é escrita em Rust. O protocolo carrega enums justamente
// para que cada casca escreva as suas (`specs/02-protocolo.md`).
//
// Compartilhado porque já é: a entrada lê `fraseDeErro` em três caminhos, a
// sessão lê `AVISOS`, e o fim lê `MOTIVOS`. Uma tela nova que precise dizer por
// que algo falhou acrescenta a frase aqui, e não um dicionário próprio.

"use strict";

/**
 * A frase para um motivo de fim de sessão.
 *
 * O protocolo carrega enums justamente para que cada casca escreva as suas
 * (`specs/02-protocolo.md`). Este é o mesmo conjunto de frases do `connection`, em
 * português, porque é o mesmo produto.
 */
const MOTIVOS = {
  PreparacaoExpirada: "A entrada demorou demais e foi interrompida.\nTente de novo, nesta mesma página.",
  ArmazenamentoIndisponivel:
    "O navegador não conseguiu salvar a sua identidade.\nDeixe esta página aberta e tente de novo.",
  // **A frase diz o que fazer, e passou a dizer na v0.11.0.**
  //
  // Ela era só «VERSÃO INCOMPATÍVEL COM ESTE SERVIDOR» — verdadeira, e sem
  // saída. A v0.11.0 é a release em que ela vai aparecer para todo mundo: a
  // publicada anterior fala protocolo 3, esta fala 6, e a janela alcança uma
  // versão. Os dois lados se recusam.
  //
  // «Um dos dois» e não «o seu», porque o motivo é o mesmo nos dois sentidos:
  // `negotiate` devolve `PeerTooOld` ou `PeerTooNew`, e as duas chegam aqui
  // como `Incompatible`. Uma frase que mandasse *você* atualizar estaria errada
  // metade das vezes, e erraria justamente com quem já está atualizado.
  Incompatible:
    "Esta versão do SEELE não é compatível com a do servidor.\n" +
    "Um dos dois está desatualizado: atualize o SEELE aqui e peça ao dono do servidor que atualize o dele.",
  // Era «CREDENCIAL RECUSADA», palavra de quem fez o protocolo. O servidor
  // recusa igual a senha errada, a que faltou e o convite gasto (spec 08): a
  // frase diz o que ele pede, sem afirmar qual dos dois faltou.
  CredentialRejected:
    "O servidor não aceitou a sua entrada.\n" +
    "A senha faltou ou está errada, ou o link já foi usado. Peça ao dono do servidor a senha ou um link novo.",
  // **Esta é o servidor dizendo que desistiu de esperar por nós.** Ela chega
  // pelo fio, num `Disconnecting`, então o outro lado recebeu o que mandamos e
  // decidiu parar — o oposto do `SemResposta` da tabela de baixo, onde nada
  // chegou a lugar nenhum. As duas diziam a mesma frase, e ela descrevia só uma.
  HandshakeTimeout:
    "O servidor parou de esperar a sua entrada.\n" +
    "Tente de novo; se repetir, avise o dono do servidor.",
  // Expulsar não barra a volta («A pessoa pode voltar em seguida», nos cargos);
  // banir barra.
  Kicked: "A moderação tirou você do servidor.\nVocê pode entrar de novo.",
  Banned:
    "Você foi banido deste servidor.\n" +
    "Não adianta tentar de novo: só quem modera o servidor pode desfazer o banimento.",
  ServerFull: "O servidor está cheio.\nTente entrar mais tarde.",
  ScheduledMaintenance: "O servidor está em manutenção.\nVolte mais tarde.",
  ServerShuttingDown: "O servidor está sendo desligado.\nTente entrar de novo mais tarde.",
  Timeout: "A conexão com o servidor caiu e não voltou.\nConfira a sua internet e entre de novo.",
  ProtocolViolation:
    "A conexão foi encerrada por um erro de comunicação com o servidor.\n" +
    "Atualize o SEELE e entre de novo; se repetir, avise o dono do servidor.",
  RateLimited:
    "O servidor desconectou você por excesso de envios.\n" +
    "Espere um pouco e entre de novo.",

  // Faltava, e a falta era silenciosa: a ponte manda `FellBehind` desde que a
  // pendência #1 foi fechada, e a tela de fim não tinha frase para ele — o
  // motivo saía em branco justamente na queda que **não** é culpa de ninguém.
  // Encontrado pelo guarda que confere `EndReason` contra esta lista.
  //
  // Diz o que houve com a conversa, e não o que houve com o barramento: quem lê
  // quer saber se perdeu alguma coisa. Perdeu, e voltar é o que a traz de volta
  // — «repõe o que faltou» diz as duas coisas numa frase só.
  FellBehind:
    "Sua conexão ficou lenta demais e caiu.\nEntre de novo: o que você perdeu volta.",

  // ---- a portaria do ADR 0030 ----
  //
  // As duas únicas frases desta lista sobre uma entrada que ainda pode dar
  // certo, e por isso as duas únicas que dizem o que fazer em seguida.
  //
  // Elas são separadas de propósito, e a separação é o ADR inteiro em duas
  // linhas: «não decidiram ainda» e «decidiram que não» pedem coisas opostas de
  // quem lê. Dobrar as duas em CREDENCIAL RECUSADA — que é onde caíam antes de
  // existirem — mandaria embora quem só precisava esperar.
  //
  // Nenhuma das duas fala em esperar. Nada está esperando: a conexão caiu no
  // mesmo instante, e o que ficou de pé é o pedido, do outro lado. Uma frase
  // que dissesse «aguarde» descreveria uma barra girando que não existe.
  AdmissionPending:
    "Seu pedido foi enviado.\n" +
    "Quem cuida do servidor precisa aprovar sua entrada. O pedido fica guardado no servidor.",
  // «Não foi a senha nem o convite» fica porque muda o que a pessoa faz: sem
  // ela, a primeira reação é conferir os dois, e não há nada errado com eles.
  AdmissionDenied:
    "O dono do servidor recusou a sua entrada.\n" +
    "Não foi a senha nem o convite: fale com ele por outro canal.",

  // A única recusa desta lista que a pessoa conserta sozinha, e a que mais
  // custou até ganhar frase própria: ela vestia CREDENCIAL RECUSADA, e o
  // conselho que vinha junto — confira o convite — mandava mexer na única coisa
  // que não era o problema. Nem ser aprovado, nem reinstalar o app resolvia.
  NicknameTaken:
    "Este apelido já é de outra pessoa neste servidor.\n" +
    "Não é o convite nem a senha: escolha outro apelido e entre de novo.",

  // ---- os MODs do ADR 0045 ----
  //
  // As três dizem a mesma coisa por dentro — o que este servidor exige não bate
  // com o que esta máquina aceitou — e pedem coisas diferentes de quem lê, que
  // é por isso que são três.
  //
  // Nenhuma delas fala em credencial, e a diferença não é cosmética: o primeiro
  // instinto de quem lê CREDENCIAL RECUSADA é conferir convite e senha, e aqui
  // os dois estão certos.
  ModsRecusados:
    "Você não aceitou os mods que este servidor pede.\n" +
    "Entrar de novo mostra a lista outra vez: o que cada mod é, de onde ele vem, " +
    "e o que ele pode acessar.",
  // Esta é a única que descreve uma sessão que estava funcionando. A pessoa não
  // fez nada — quem mudou foi o servidor —, e dizer isso evita que ela procure
  // erro no lado dela.
  ModsMudaram:
    "Os mods deste servidor mudaram.\n" +
    "O que você aceitou não é mais o que ele pede: entre de novo para ler a lista nova.",
  // Nada a fazer do lado de quem lê, e a frase diz isso em vez de sugerir uma
  // tentativa que vai falhar igual. Quem conserta é quem hospeda, e o motivo
  // está no log da máquina dele.
  ModsIndisponiveis:
    "Este servidor pede mods que não consegue descrever.\n" +
    "Não é a sua entrada: avise o dono do servidor.",
  // A sala pessoal (spec de 23/09, «Erros e frases»), **sem o nome**. Na hora
  // de ligar, quem escreve é `fraseDaLigacao`, com o nome de quem foi chamado
  // («ALICE NÃO ATENDEU»); estas ficam para onde o nome não chega: a tela de fim
  // de uma ligação que já estava de pé (`tela-fim.js`), a recusa lida por
  // `fraseDeErro` e a entrada do celular. «RECUSOU» e «NÃO ATENDEU» continuam
  // distintas, que é a decisão do dono de 23/09.
  ChamadaEncerrada: "A outra pessoa encerrou a ligação.",
  NinguemAtendeu: "Ninguém atendeu.",
  ChamadaRecusada: "A ligação foi recusada.",
  // D-fio-7: o servidor roda MODs de uma API que esta versão não roda. Nada a
  // mudar do lado de quem hospeda; quem resolve é atualizar.
  ModsDeOutraApi:
    "Este servidor usa mods que esta versão do app não aceita.\n" +
    "Atualize o app para entrar.",
  // PONTE-NO-SERVIDOR — a entrada pela ponte de um amigo, recusada por quem
  // hospeda (protocolo 14, ADR 0074). Diz o que aconteceu e quem pode mudar:
  // tentar de novo pela mesma ponte dá o mesmo.
  PonteRecusada:
    "Este servidor não aceita entradas pelo computador de um amigo.\n" +
    "Peça ao dono do servidor que ligue «Aceitar entradas pelo computador de um amigo» em Configurações › Entrada.",

  // ---- a volta da bateria, recusada dentro do TLS ----
  //
  // As duas vestiam CREDENCIAL RECUSADA, e a frase mandava conferir convite e
  // senha que não chegaram a quem atendeu: a recusa é antes do `Hello`. Do
  // aperto de mão sai só o `ClientHello` do TLS, como na recusa pela impressão
  // de `fraseDeErro`, e por isso nenhuma das duas diz que nada saiu.
  //
  // A primeira cobre duas recusas da volta: a impressão esperada que não
  // confere (`InviteMismatch`) e quem mostrou o certificado do servidor sem
  // provar a chave dele (`ChaveNaoProvada`). E a impressão esperada pode ter
  // vindo do link colado ou da lista de servidores. Esta tela só recebe o
  // `EndReason`, sem a origem, sem as impressões e sem saber qual das duas foi,
  // então a frase diz o que vale nos quatro casos: quem atendeu não é o
  // servidor desta sessão, o convite, a senha e o apelido não chegaram a ele,
  // e o remédio é falar com quem hospeda por outro canal. Nada de «convite»
  // como dono da impressão, nem de «link»: é o que `fraseDeErro` separa por
  // `deOnde`, e aqui não dá.
  //
  // A segunda é o alarme de chave trocada do ADR 0003. As impressões não
  // atravessam a ponte aqui (o motivo do fim é um nome só), e ficam no
  // `seele.log`, na linha da volta recusada.
  ServidorTrocouNaVolta:
    "Ao reconectar, outro servidor respondeu.\n" +
    "Pode ser alguém no lugar dele; senha e apelido não chegaram a ele. " +
    "Não volte sem confirmar com o dono do servidor por outro meio.",
  ChaveMudouNaVolta:
    "A identificação do servidor mudou enquanto você estava conectado.\n" +
    "Pode ser alguém no lugar dele. Não entre de novo sem confirmar com o dono do servidor por outro meio.",

  // ---- o motor deste app que morreu ----
  //
  // A thread que bombeia a sessão entrou em pânico (`subir_a_thread_da_conexao`,
  // no `seele-ffi`). É defeito do app, e a frase diz isso para ninguém procurar
  // a causa na rede nem em quem hospeda. Era silêncio: a tela seguia mostrando
  // uma sessão de pé, muda. O que o pânico disse fica no `seele.log`.
  MotorCaiu:
    "Um erro no SEELE derrubou a conexão.\n" +
    "Não foi a sua internet nem o servidor. Entre de novo; o motivo fica anotado no arquivo seele.log.",

  LinkLost: "A conexão com o servidor caiu e não voltou.\nConfira a sua internet e entre de novo.",
};

const AVISOS = {
  Mentioned: "Mencionaram você",
  // Nenhum servidor de hoje manda este aviso (o protocolo o declara, e nada no
  // servidor o constrói); a frase fica para um que um dia mande.
  SubsystemChanged: "Uma parte do servidor mudou de estado",
  SyncDegraded: "A conexão com o servidor está fraca. Mensagens e voz podem atrasar.",
  // O servidor recusa a sala por três motivos e manda o mesmo aviso nos três:
  // a permissão de entrar em sala, a senha da sala, e a sala que deixou de
  // existir no caminho. A frase diz os dois que a pessoa pode conferir.
  VoiceRoomEntryRefused:
    "Não foi possível entrar na sala de voz. A senha dela pode estar errada, ou você não tem permissão para entrar nela.",
  PermissionDenied:
    "Você não tem permissão para isso neste servidor. Peça ao dono do servidor ou a quem modera.",
  VoiceRoomFull: "A sala de voz está cheia. Tente de novo quando alguém sair.",
  OperatorNotice: "Aviso da moderação",
  // O aviso que o servidor manda **antes** de derrubar. É o único da lista que
  // pede uma mudança de comportamento de quem o lê, e por isso ele existe:
  // derrubar sem ter avisado é o que faz o produto parecer quebrado.
  RateLimited:
    "Você está enviando muitas coisas de uma vez. Vá mais devagar, ou o servidor corta a sua conexão.",

  // Uma transmissão de tela por sala de voz. Chega como aviso a quem tentou
  // começar a segunda, e a frase é a mesma da recusa em `FRASES` sem a segunda
  // linha: aqui ninguém apertou nada agora, então não há o que fazer em
  // seguida além de ler.
  ScreenShareTaken: "Outra pessoa já compartilha a tela nesta sala",

  // O servidor parou a transmissão desta pessoa porque a sala cresceu além da
  // subida de quem hospeda (§5.1: o teto é o caminho do anfitrião ÷ quem
  // assiste). A frase diz **de quem** é o caminho que faltou, e é para isso que
  // ela não é `SyncDegraded`: «sinal em queda» mandaria quem lê conferir a
  // própria conexão, que está boa. Não manda tentar de novo — o que mudaria a
  // resposta é a sala esvaziar, e isso não está na mão de quem lê.
  ScreenShareOverHostUplink:
    "Sua tela parou: muitas pessoas assistindo para a internet do servidor. " +
    "Com menos gente assistindo, dá para compartilhar de novo.",

  // Alguém com a permissão de mover pessoas pôs esta numa sala de voz. Sem a
  // frase, a pessoa se via numa sala sem saber por quê — indistinguível de um
  // defeito. Diz quem fez, onde ela está agora e o que dá para fazer; não acusa
  // ninguém pelo nome, porque o aviso não traz o nome.
  //
  // **Não supõe uma sala de antes** (M-5 da rodada 1 do lote I-b): ela pode ter
  // sido apagada, e «volte à de antes» seria um conselho sem como seguir. Quem
  // está fora de toda sala não é movido: é perguntado (`fora_da_chamada`).
  MovedByOperator:
    "A moderação moveu você para uma sala de voz. " +
    "Você já está nela; se não quer ficar, saia da sala ou entre na que preferir.",

  // ADR 0038: uma sala passou do que a internet de quem hospeda aguenta com
  // todos falando juntos. Só chega a quem administra o servidor, que é quem
  // pode fazer algo. **Não para nada** — ninguém é barrado —, e a frase diz o
  // risco e a saída. Os dois números vêm no motivo e entram em `fraseDoAviso`,
  // em kbps, como a retenção põe a contagem dela.
  //
  // **«Com folga», e não «consegue enviar»** (rodada 1 do lote I-b): o aviso
  // dispara quando a sala passa de 60% da subida medida, e não dela inteira. A
  // sala que pede 3.000 kbps de uma internet que envia 4.000 dispara, e a frase
  // de antes dizia que ela passou do que a internet consegue enviar, com os
  // números ao lado desmentindo.
  VoiceRoomOverHostUplink:
    "Uma sala de voz está perto do limite da internet deste servidor",

  // ---- uma sala deixou de existir ----
  //
  // Três frases e não uma, porque pedem coisas diferentes de quem lê. As duas
  // primeiras chegam a quem estava dentro: quem estava lá já saiu e a conversa já saiu
  // da tela quando isto aparece, e sem a frase o que sobra é uma sala que sumiu
  // sozinha — indistinguível de uma janela que perdeu a conta de onde estava.
  //
  // A terceira não é sobre uma sala que foi: é uma recusa, e a única desta
  // lista que ensina o que fazer em seguida.
  VoiceRoomDeleted: "A sala de voz em que você estava foi apagada",
  ChannelDeleted: "O canal de texto que você lia foi apagado, com todas as mensagens",
  LastVoiceRoom:
    "Não é possível apagar a única sala de voz do servidor.\nFaça outra sala antes de apagar esta.",

  // ---- a retenção apagou histórico ----
  //
  // R15. Quem hospeda escolheu uma janela de retenção, e o servidor a aplicou:
  // não é defeito e não é recusa, é uma decisão do servidor acontecendo.
  //
  // A frase diz **que foi a retenção**, e não só «mensagens foram apagadas»: a
  // segunda faria quem lê procurar quem apagou. Não diz o número aqui porque o
  // número vem no campo — ver `desenharAviso`, que o insere.
  RetencaoApagouHistorico: "Este servidor apaga mensagens antigas sozinho, e algumas foram apagadas",
  // O começo da frase de um pedido que o servidor não conseguiu fazer. O resto
  // — o que se pediu, por que não deu e o que fazer — é montado por
  // `fraseDoPedidoRecusado`, com `PEDIDOS_RECUSADOS` e `CAUSAS_DE_RECUSA` logo
  // abaixo. Sozinha, para um pedido e uma causa que esta versão não conhece.
  PedidoRecusado: "Não foi possível",
};

/**
 * **O que cada pedido recusado queria fazer**, pelo nome em `ClientMessage`
 * que a ponte entrega (`NoticeReason::PedidoRecusado`).
 *
 * Os que o servidor recusa por `nao_deu` (`seele-server/src/session.rs`), e o
 * guarda `todo_pedido_que_o_servidor_recusa_tem_a_acao_na_frase` cobra cada um:
 * um pedido novo que possa não dar entra aqui, ou a faixa diz «NÃO DEU» sem
 * dizer o quê. No infinitivo, porque a frase é «NÃO DEU PARA …».
 */
const PEDIDOS_RECUSADOS = {
  CreateVoiceRoom: "criar a sala de voz",
  CreateChannel: "criar o canal",
  RenameVoiceRoom: "renomear a sala de voz",
  RenameChannel: "renomear o canal",
  RenameServer: "renomear o servidor",
  SetNickname: "trocar o seu apelido",
  SetPersonIcon: "trocar a sua imagem",
  SetServerIcon: "trocar a imagem do servidor",
  RemoveServerBanner: "tirar o banner do servidor",
  DefinirAparenciaPublica: "trocar a aparência pública do servidor",
  // «Essa»: o fio leva só o ordinal do pedido, e não quem; aponta para quem
  // a pessoa acabou de tentar banir.
  BanPerson: "banir essa pessoa",
  // Só de quem não está em sala de voz nenhuma.
  MovePerson: "mover essa pessoa",
  RemoveMessage: "remover a mensagem",
  EditMessage: "editar a mensagem",
  UnbanPerson: "retirar o banimento da pessoa",
  ListBans: "ver a lista de pessoas banidas",
  DeleteVoiceRoom: "apagar a sala de voz",
  DeleteChannel: "apagar o canal",
  // O único chamador é o APAGAR (`peso_da_linha`): o verbo é o da caixa dele.
  WeighChannel: "conferir o conteúdo do canal antes de apagar",
  // O perfil público (0.19): o banco que não gravou volta pelo `nao_deu`; as
  // recusas de campo, revisão e imagem voltam pelo `PerfilRecusado`, ao campo.
  GravarPerfil: "salvar o seu perfil",
  TirarImagemDoPerfil: "remover a imagem do seu perfil",
};

/**
 * **Por que um pedido não deu, e o que fazer**, por `CausaDaRecusa`.
 *
 * As três são as que a pessoa consegue resolver (o fio as escolheu assim), e
 * cada uma diz o remédio: escolher outro nome, saber que o que sumiu não volta,
 * ou tentar de novo. O detalhe da falha fica no registro do servidor, e a frase
 * diz onde ele está em vez de inventar um motivo.
 *
 * **Nenhuma diz quem.** O `NaoExiste` sai também quando a retenção levou a
 * mensagem (`RetencaoApagouHistorico`), e aí ninguém apagou; o
 * `FalhaDoServidor` vale para quem hospeda a própria sala pessoal, a quem
 * «avise quem hospeda» mandaria avisar a si mesmo (revisão da F5, 21/10).
 */
const CAUSAS_DE_RECUSA = {
  NomeTomado: {
    causa: "esse nome já é de outra pessoa",
    fazer: "Escolha outro e tente de novo.",
  },
  NaoExiste: {
    causa: "isso não existe mais",
    fazer: "Sumiu antes de o seu pedido chegar; não há o que refazer.",
  },
  FalhaDoServidor: {
    causa: "o servidor não conseguiu",
    fazer: "Tente de novo. Se repetir, o dono do servidor acha o motivo no registro do servidor.",
  },
};

/** A causa de um pedido em que a frase geral dela não diria o que houve. */
const CAUSAS_DE_UM_PEDIDO = {
  // Mover só troca de sala quem já está numa: entrar é escolha da pessoa.
  MovePerson: {
    NaoExiste: {
      causa: "ela não está em nenhuma sala de voz",
      fazer: "Chame a pessoa para entrar numa sala.",
    },
  },
};

/**
 * A frase de um pedido que o servidor não conseguiu fazer: «NÃO DEU PARA
 * TROCAR O SEU APELIDO: ESSE NOME JÁ É DE OUTRA PESSOA.» e o que fazer.
 *
 * Um pedido que esta versão não sabe nomear — a ponte manda `"?"` para um
 * ordinal desconhecido — fica sem a ação, e uma causa desconhecida fica sem o
 * porquê: a frase diz o que sabe, e não um buraco no meio.
 */
function fraseDoPedidoRecusado(pedido, causa) {
  const acao = PEDIDOS_RECUSADOS[pedido];
  const titulo = acao ? `${AVISOS.PedidoRecusado} ${acao}` : AVISOS.PedidoRecusado;
  const porque = CAUSAS_DE_UM_PEDIDO[pedido]?.[causa] ?? CAUSAS_DE_RECUSA[causa];
  if (!porque) return `${titulo}.`;
  return `${titulo}: ${porque.causa}.\n${porque.fazer}`;
}

/**
 * Onde uma conexão está, enquanto ela acontece.
 *
 * Uma entrada por etapa de `seele_ffi::ConnectStage`, e a lista tem de ser
 * completa: o guarda `every_stage_of_an_arrival_has_a_sentence_in_the_page`
 * cobra cada nome que o núcleo publica. Uma etapa sem frase é a tela muda que
 * esta lista existe para acabar — quando o teste de campo das duas casas
 * falhou, quatro candidatos tinham sido tentados em série atrás de um spinner e
 * ninguém soube dizer em que ponto, porque não havia ponto nomeado.
 *
 * Os nomes vêm do Rust e as frases são daqui, como em toda a lista deste
 * arquivo (ADR 0012 e 0023). Nenhuma promete nada: `CaminhoAberto` diz que o
 * caminho abriu, e não que a conexão vai dar certo — a marca que o abre não
 * autentica ninguém, e o aperto de mão ainda tem de acontecer inteiro.
 */
/**
 * O que o sistema respondeu sobre o microfone, e o que fazer com isso.
 *
 * Os nomes vêm de `seele_ffi::PermissaoDeMicrofone`. Só os casos que **negam**
 * têm entrada: permitido não é notícia, e não saber não é acusação a fazer.
 *
 * `pedir` não existe aqui, ao contrário da permissão de tela, e a ausência é a
 * decisão: no Windows não há a quem pedir para um app de área de trabalho. Não
 * existe caixa de consentimento para disparar — nem para nós, nem para o
 * Discord. O que existe é um interruptor, e o botão só leva até ele.
 */
const PERMISSAO_DE_MICROFONE = {
  NegadaNaMaquina: {
    diz: "O microfone está bloqueado pelo administrador deste computador.",
    nota:
      "O bloqueio é de administrador e vale para todas as contas — ligar nos " +
      "seus ajustes não vai pegar. Quem consegue mudar é quem administra este " +
      "computador.",
  },
  NegadaParaTudo: {
    diz: "O Windows está bloqueando o microfone para todos os aplicativos.",
    nota: "Ligue «acesso ao microfone» na página que o botão abaixo abre.",
  },
  NegadaParaAreaDeTrabalho: {
    diz: "O Windows bloqueia o microfone para aplicativos de área de trabalho, como o SEELE.",
    nota:
      "Na página que o botão abaixo abre, role até o fim, depois da lista de " +
      "aplicativos, e ligue a opção dos aplicativos da área de trabalho.",
  },
  // **Só no navegador**, e não do Rust: a ponte da F4 a devolve quando a
  // Permissions API diz que o navegador negou o microfone a esta página (matriz
  // da F8, achado 3). Sem ela, o bloco ficava escondido justamente quando a
  // página não pode usar o microfone. Não há botão: uma página não abre os
  // ajustes do sistema, e as duas cascas do navegador o tiram. A nota serve às
  // duas, porque a tabela é uma só.
  NegadaPeloNavegador: {
    diz: "O navegador bloqueou o microfone nesta página.",
    nota:
      "Libere o microfone para esta página nos ajustes do navegador: no " +
      "computador, no ícone ao lado do endereço da página; no iPhone, em " +
      "Ajustes › Apps › Safari › Microfone; no Android, em Configurações do " +
      "site › Microfone. Depois, entre de novo na sala de voz.",
  },
};

/**
 * O «só ouvindo»: a saída abriu e o microfone não. A mesma frase na sala (aqui) e
 * na conversa por link (`pessoal-web-entrada.js`, carregado depois deste).
 */
const FRASE_DO_SO_OUVINDO =
  "O microfone não ligou. Você ouve, mas ninguém ouve você. Libere o microfone para este site no navegador e entre de novo.";

/**
 * O que a tela diz sobre a abertura do áudio, por estado. Pendência 52.
 *
 * Os nomes vêm de `seele_ffi::AberturaDoAudio`, como o serde os escreve. Na
 * 0.16 o áudio abre quando a pessoa entra numa sala de voz e fecha quando ela
 * sai, e `audio_available` falso deixou de querer dizer «falta áudio»: fora de
 * sala ele é falso sem faltar nada. É daqui, e não dele, que sai a palavra.
 *
 * Três lugares, e cada um pega a sua:
 * - `rodape`, a palavra do CODEC no rodapé da sessão. `null` é o travessão: fora
 *   de sala não há o que medir, e com a voz de pé quem fala é o codec;
 * - `medidor`, a linha do medidor em CONFIGURAÇÕES · MICROFONE E SOM;
 * - `frase`, a faixa da sessão, quando há o que fazer.
 *
 * **Fora de sala, nenhuma das três acusa falta de áudio.** É o guarda
 * `fora_de_sala_a_tela_nao_diz_sem_audio_e_a_frase_de_quando_nao_abriu_sai_do_estado`.
 *
 * A frase de quando não abriu a tempo **não manda escolher o microfone**: com a
 * voz que não veio, não há o que trocar, e escolher um aparelho só grava a
 * escolha para a próxima abertura.
 */
const ABERTURA_DO_AUDIO = {
  fora_de_sala: {
    rodape: null,
    medidor: "— fora da sala",
    frase: null,
  },
  abrindo: {
    rodape: "Abrindo o áudio",
    medidor: "— abrindo o áudio",
    frase: null,
  },
  aberto: {
    rodape: null,
    medidor: null,
    frase: null,
  },
  // **O aparelho não abriu, ou se perdeu na página.** Ao entrar na sala a
  // abertura é uma só, e logo depois de o computador acordar o microfone USB
  // pode ainda não ter voltado. Sem a faixa, a sala ficava muda e a tela dizia
  // só «Sem áudio» no rodapé (relato de 23/12/2026).
  sem_aparelho: {
    rodape: "Sem áudio",
    medidor: "— sem áudio nesta sala",
    frase: "O áudio não abriu. O canal de texto continua funcionando; para tentar a voz, saia da sala e entre de novo.",
  },
  nao_abriu_no_prazo: {
    rodape: "Sem áudio",
    medidor: "— sem áudio nesta sala",
    frase: "O áudio não abriu. O canal de texto continua funcionando; para tentar a voz, saia da sala e entre de novo.",
  },
  // **Ouvindo, sem o microfone** (0.19): a saída abriu e a captura não. A
  // pessoa ouve a sala; a frase diz que ninguém a ouve e o que fazer.
  so_ouvindo: {
    rodape: "Só ouvindo",
    medidor: "— microfone desligado",
    frase: FRASE_DO_SO_OUVINDO,
  },
  // **O sistema pausou o som da sala** (no celular, outro aplicativo que toca
  // som toma o áudio do aparelho). O microfone pode seguir aberto; o que parou
  // foi a escuta, e ela volta quando a pessoa volta para a página.
  som_pausado: {
    rodape: "Som pausado pelo sistema",
    medidor: "— som pausado pelo sistema",
    frase: "O sistema pausou o som da sala. Outro aplicativo está usando o áudio. O som volta quando você voltar para cá; se não voltar, saia da sala e entre de novo.",
  },
  // **A voz está noutra sessão** (E3 da 0.17; fronteiras.md §5). Um microfone
  // por máquina, e ele está com outro servidor: nada aqui abre aparelho, nada
  // sai e nada toca. Não é falta de áudio, e a palavra do rodapé não diz que é.
  em_outra_sessao: {
    rodape: "Voz em outro servidor",
    medidor: "— sua voz está em outro servidor",
    // Sem faixa: quem diz onde a voz está, e leva até lá, é o painel da
    // chamada acima do nome (`painel-chamada.js`; no celular, a faixa de voz).
    // A mesma frase em dois lugares da mesma tela é a mesma frase dita duas vezes.
    frase: null,
  },
};

/**
 * O microfone que entrega zero exato, no macOS. F1-microfone-macos.
 *
 * O macOS entrega um microfone que ele bloqueia — o SEELE desligado em
 * Privacidade e Segurança — sem erro nenhum: o aparelho abre e manda zeros. O
 * laço de voz conta três segundos disso e a ponte o diz em
 * `telemetry.microfone_entrega_silencio_digital`.
 *
 * **«Pode estar»**, e não «está»: uma interface USB com o ganho no mínimo também
 * entrega zero exato. A frase diz onde conferir e o que fazer depois — entrar de
 * novo, porque a permissão só vale para o aparelho aberto depois dela.
 *
 * Só no macOS: no Windows o consentimento é lido antes de abrir
 * (`PERMISSAO_DE_MICROFONE`, acima), e este caminho de Ajustes não existe lá.
 */
const MICROFONE_EM_SILENCIO_NO_MACOS =
  "O macOS pode estar bloqueando o microfone.\nAjustes → Privacidade e Segurança → Microfone → ligue o SEELE, e entre de novo.";

/**
 * O aviso de fone, dito ao entrar numa sala de voz.
 *
 * O SEELE não cancela eco — o ADR 0007 tirou DSP em C/C++ do v1 e fez do fone
 * um requisito. Sem ele, o alto-falante volta para o microfone, e quem paga é o
 * outro lado: ouve a própria voz de volta e não tem como saber de onde vem.
 *
 * Uma frase só, e não um dicionário: não há enum por trás, e ela é a mesma na
 * faixa da sessão, na ajuda e em CONFIGURAÇÕES · MICROFONE E SOM — as duas
 * últimas escritas no `index.html`, e conferidas contra esta pelo
 * `ha_um_aviso_de_fone_em_algum_lugar_que_a_pessoa_le`.
 */
const AVISO_DE_FONE = "";

/**
 * O microfone que abre por voz, dito a quem entra numa sala de voz e ainda não
 * leu isto. (Quem chega entra com o sempre aberto, e lê a frase de baixo; esta
 * é a de quem está por voz sem ter passado por CONFIGURAÇÕES.)
 *
 * Pedido do dono (13/11/2026): quem usa pela primeira vez fala sem tecla. Um
 * padrão que põe a pessoa no ar sem ela apertar nada tem de dizer três coisas
 * no instante em que passa a valer: que o microfone abre sozinho, onde ela vê
 * que está sendo ouvida (o nome dela na sala ganha «fala»: `linhaDeQuemEstaDentro`),
 * e onde se troca para a tecla — pelo nome que o botão de lá tem.
 *
 * Vazia, a faixa não acende: é o que a casca do celular faz, que não tem tecla
 * (`CASCA.avisoDoMicrofonePorVoz`, em `base.js`).
 */
const AVISO_DO_MICROFONE_POR_VOZ =
  "Seu microfone liga quando você fala.\n" +
  "Enquanto os outros ouvem você, o seu nome na sala diz «fala». " +
  "Para falar só segurando uma tecla: Configurações › Microfone e som › «Segurar tecla».";

/**
 * O microfone sempre aberto, dito a quem entra numa sala de voz e ainda não
 * leu isto. É o modo de quem instala o SEELE agora (decisão do dono,
 * 13/11/2026: «sempre aberto», e não por voz).
 *
 * Diz o que a de cima diz, e uma coisa a mais, que só este modo tem: o som em
 * volta vai junto, o tempo todo. Por isso o primeiro lugar que ela aponta é o
 * botão que cala, e só depois os outros dois modos, pelos nomes que os botões
 * de Configurações têm.
 */
const AVISO_DO_MICROFONE_ABERTO =
  "Seu microfone fica sempre ligado.\n" +
  "Todos na sala ouvem você e o som em volta, sem você apertar nada. Para calar, o botão do microfone. " +
  "Para abrir só quando você fala, ou só segurando uma tecla: Configurações › Microfone e som › «Ao falar» ou «Segurar tecla».";

/**
 * Com que nome entra quem fecha a pergunta do nome sem responder.
 *
 * **Não diz o nome**, e não é descuido: ele é derivado em Rust, dentro do
 * `connect`, da impressão da chave desta máquina, e nenhum comando de tela o
 * expõe. Dizê-lo pediria um comando novo só para montar uma palavra que o
 * `connect` monta de qualquer jeito. A lista de pessoas o mostra logo depois.
 */
const ENTRAR_SEM_NOME = "Você vai entrar com um nome criado a partir da sua identidade. Dá para trocar no perfil.";

/**
 * O que um texto colado em CONECTAR não deixa fazer, dito sem consultar a rede
 * (tarefa 30 da F7; spec de 23/09, «Do lado de quem liga», 1). Quem lê é o Rust
 * (`ler_entrada`), e é ele quem decide «é o seu código?»: a tela só diz, pelo
 * nome da variante de `ligar::EntradaColada`.
 */
const ENTRADA_COLADA = {
  CodigoComErro: "O código tem um erro de digitação",
  SeuCodigo: "Este é o seu próprio código",
};

/**
 * **Por que um código do servidor, ou um link curto, não abre** (ADR 0069),
 * dito sem consultar a rede. Quem lê é o Rust (`ler_entrada`, a variante
 * `CodigoDoServidorComErro`), e o motivo chega pelo nome
 * (`seele_sessao::entrada::MotivoDoCodigoDoServidor`), com `simbolos` no
 * `Tamanho` e `caractere` no `Simbolo`. As mesmas frases na página, que lê pelo
 * `.wasm` com a mesma função.
 */
const CODIGO_DO_SERVIDOR_COM_ERRO = Object.freeze({
  // O link cortado na conversa, que é o caso que motivou o link curto.
  Tamanho: (simbolos) =>
    Number.isInteger(simbolos) && simbolos > 20
      ? `Este código do servidor tem símbolos a mais. Ele tem 20, e este tem ${simbolos}; confira com quem te mandou.`
      : "Faltam símbolos neste código do servidor. Ele tem 20; confira se veio inteiro.",
  Simbolo: (caractere) =>
    caractere
      ? `O código do servidor não usa o caractere «${caractere}». Confira com quem te mandou.`
      : "Este código do servidor tem um caractere que não é de código. Confira com quem te mandou.",
  Verificador: "Este código do servidor tem um símbolo trocado. Confira com quem te mandou.",
  // Quem recebe não sabe de «link curto»: para ele, é o link que colou (o
  // `seele://` ou o `https`).
  DominioDescontinuado: "Este link é de um endereço do SEELE que saiu de uso. Peça um link novo a quem te mandou.",
  OutraOrigem: "Este link não é do endereço do SEELE. Peça o link de novo a quem te mandou.",
  ConsultaForaDoFragmento: "Este link chegou partido. Copie-o de novo, inteiro.",
  TokenInvalido: "O convite deste link chegou alterado. Copie o link de novo, inteiro.",
  VoiceRoomInvalido: "A sala deste link chegou alterada. Copie o link de novo, inteiro.",
  Convite: "Este link chegou incompleto ou alterado. Copie-o de novo, inteiro.",
  // Um código do servidor que fecha, misturado com um endereço (`fp=`, `alt=`,
  // `enc=` ou a porta): o link foi montado à mão, ou chegou alterado.
  MisturaComEndereco: "Este link mistura um código do servidor com outro endereço. Peça o link de novo a quem te mandou.",
});

/** A frase de um `{motivo, simbolos, caractere}` do código do servidor. */
function fraseDoCodigoDoServidor(erro) {
  const frase = CODIGO_DO_SERVIDOR_COM_ERRO[erro?.motivo] ?? CODIGO_DO_SERVIDOR_COM_ERRO.Convite;
  if (typeof frase !== "function") return frase;
  return erro.motivo === "Tamanho" ? frase(erro.simbolos) : frase(erro.caractere);
}

const ETAPAS = {
  Parada: "Lendo o convite…",
  // Também numa ligação por código, que a 7f disca: `fraseDaEtapaDaLigacao`
  // só troca o `Tocando`, que leva o nome de quem é chamado, e até ali quem
  // liga lê em que etapa a ligação está.
  Localizando: "Procurando o servidor pelo serviço de encontro",
  Avisando: "Avisando o serviço de encontro",
  Tentando: "Tentando um endereço do convite…",
  // Diz o que abriu e não o que vem: quem lê isto ainda pode não entrar.
  CaminhoAberto: "Conexão aberta, entrando…",
  // Sem nome: numa ligação da tela, quem escreve é `fraseDaEtapaDaLigacao`,
  // com o nome de quem é chamado. Diz que chama, e não que alguém atendeu.
  Tocando: "Chamando…",
  Dentro: "Conectado",
  // Neutra de propósito. `Desistiu` carrega o `ConnectError` inteiro — o núcleo
  // o guardou assim para não achatar `PinChanged` e `InviteMismatch`, os dois
  // erros que **não são de rede** (ADR 0003) — e afirmar aqui que nenhum
  // endereço atendeu apagaria esse alarme na tela justamente quando ele é a
  // coisa mais importante escrita nela. Esta linha diz onde a chegada parou; a
  // causa é de quem a tem, que é `fraseDeErro`.
  Desistiu: "A conexão parou nesta etapa",
  // Quem liga desistiu (tarefa 16 da F7): não é falha, e a frase não procura
  // culpado. A tela de quem liga é da tarefa 7f, que pode trocá-la.
  Cancelada: "Ligação cancelada",
};

/**
 * A frase de uma etapa de chegada.
 *
 * `Tentando` é a única montada, e o número é o motivo: «tentando um endereço»
 * repetido quatro vezes é indistinguível de uma tela travada, e «o endereço 3
 * de 4» é a informação que faltava a quem esperava sem saber quanto faltava.
 *
 * `Desistiu` **não** diz aqui o porquê, e não é só para não repetir: a etapa
 * não sabe o porquê. O motivo é um `ConnectError`, e dois dos seus valores —
 * `PinChanged` e `InviteMismatch` — não são falha de rede nenhuma. Uma frase de
 * etapa que dissesse «nenhum endereço atendeu» afirmaria causa de rede sobre o
 * alarme do ADR 0003, ao lado de um `fraseDeErro` que compõe esse alarme com as
 * duas impressões digitais. Uma linha diz onde a chegada parou, a outra diz o
 * que houve.
 */
function fraseDeEtapa(etapa) {
  if (typeof etapa === "string") return ETAPAS[etapa] ?? desconhecida(etapa);
  if (etapa && typeof etapa === "object") {
    const nome = Object.keys(etapa)[0];
    const base = ETAPAS[nome];
    if (!base) return desconhecida(etapa);
    const dados = etapa[nome];
    if (nome === "Tentando" && typeof dados?.candidato === "number") {
      const conta = base.replace("um endereço", `o endereço ${dados.candidato + 1} de ${dados.de}`);
      // **E qual endereço**, que é a metade que faltava. «2 de 4» diz que a
      // tela não travou; não diz por que a espera é longa. Um endereço de rede
      // local de outra casa demora porque ninguém responde, e ver
      // `192.168.68.104` ali é a diferença entre esperar sem saber e entender
      // que aquele candidato não tinha chance — relatado como «falta mensagem
      // que está testando os endereços da URL, por que às vezes demora».
      //
      // O endereço já atravessava a ponte em `Etapa::Tentando`; era esta linha
      // que o descartava.
      return dados.onde ? `${conta} · ${dados.onde}` : conta;
    }
    return base;
  }
  return desconhecida(etapa);
}

/**
 * Por qual caminho a conversa saiu.
 *
 * Uma entrada por `seele_core::chegada::Caminho`, e a lista tem de ser completa:
 * o guarda `every_path_a_connection_can_take_has_a_sentence_in_the_page` cobra
 * cada nome contra `seele_ffi::caminhos()`, que é derivada do enum.
 *
 * **Dicionário próprio, e não `FRASES`.** Dois destes nomes existem lá com o
 * mesmo texto de variante e outro significado: os degraus `FuroDeNat` e
 * `Ipv6Direto` do ADR 0022 são até onde **o link de quem hospeda** alcança,
 * decididos antes de existir par nenhum. Estes quatro são por onde **esta
 * conexão** de fato passou. Dobrar os dois conjuntos num dicionário só faria uma
 * frase sobre um link aparecer descrevendo uma conversa, e o defeito seria
 * invisível: a chave casa.
 *
 * Nomes, e não frases. Isto é uma métrica no rodapé, ao lado de ATRASO e
 * JITTER: é escrita uma vez quando a sessão sobe e cala depois. Só a degradação
 * vira frase, e a frase diz o que fazer.
 *
 * `FURO DE NAT` não promete nada, e é para não prometer que ela é um nome: o
 * núcleo é explícito em que um aviso enviado é evidência forte de que o furo
 * abriu, e não prova. É o mesmo grau de certeza do degrau homônimo da escada,
 * cuja frase por isso diz «deve funcionar».
 */
const CAMINHOS = {
  RedeLocal: "Mesma rede",
  Ipv6Direto: "Direto pela internet (IPv6)",
  EnderecoPublico: "Pelo endereço público",
  FuroDeNat: "Direto, atravessando o roteador",
};

/**
 * Por que uma transmissão de tela está parada.
 *
 * Os nomes vêm de `seele_ffi::motivos_de_parada_da_tela`, e é o mesmo acordo dos
 * caminhos: o núcleo enumera e a frase é daqui. Uma frase pronta em português
 * atravessando a ponte seria a única sentença desta janela que o guarda de
 * vocabulário não vê.
 *
 * Frases e não nomes — ao contrário de `CAMINHOS` — porque estas duas chegam
 * quando algo deixou de funcionar, e nenhuma pessoa deduz «o vídeo cedeu o lugar
 * para a voz» de `SINAL CRÍTICO`. As duas terminam dizendo que a volta é
 * sozinha, que é a única coisa a fazer: não há botão de tentar de novo, porque o
 * núcleo já está tentando.
 */
const PARADAS = {
  SinalCritico:
    "A tela foi pausada para manter a voz clara.\n" +
    "Ela volta sozinha quando o sinal melhorar.",
  AbaixoDoPiso:
    "A tela foi pausada: a conexão está fraca demais para qualquer imagem.\n" +
    "Ela volta sozinha quando o caminho abrir.",
};

/**
 * Por que a transmissão **desta pessoa** caiu: acabou sem ela ter parado.
 *
 * Os nomes vêm de `seele_ffi::motivos_de_queda_da_tela`, no `reason` de um
 * `ScreenShareFell`. É o contrário de `PARADAS`, e por isso é outro dicionário:
 * uma parada volta sozinha e a frase diz para esperar; uma queda não volta, o
 * núcleo já avisou o servidor e soltou a captura, e a frase diz que ninguém
 * está vendo e que recomeçar é com a pessoa.
 *
 * Antes destas frases a queda era muda: o botão seguia em PARAR DE
 * COMPARTILHAR sobre uma transmissão sem imagem, e a única linha que contava o
 * que houve estava no `seele.log`.
 */
const QUEDAS = {
  Codificador:
    "Sua tela parou de ser compartilhada porque o SEELE não conseguiu preparar a imagem.\n" +
    "Ninguém está vendo a sua tela. Compartilhe de novo para recomeçar.",
  // A captura recusou entregar a imagem, ao começar ou ao recomeçar
  // (`MotivoDeQueda::Captura`): quem a entrega é o sistema.
  Captura:
    "Sua tela parou de ser compartilhada porque o sistema deixou de enviar a imagem.\n" +
    "Ninguém está vendo a sua tela. Confira se a janela continua aberta e compartilhe de novo.",
  Fluxo:
    "Sua tela parou de ser compartilhada porque a conexão do vídeo caiu.\n" +
    "Ninguém está vendo a sua tela; a voz continua. Compartilhe de novo para recomeçar.",
  // Nem começou (`MotivoDeQueda::SemResposta`). Num servidor antigo é o que
  // acontece quando a mesma conta entrou nele por outra conexão depois desta, e
  // só uma conexão nova volta a valer: repetir o pedido daqui não adianta.
  SemResposta:
    "O servidor não respondeu ao pedido, e a sua tela não começou a ser compartilhada.\n" +
    "A voz continua. Saia deste servidor, entre de novo e compartilhe de novo.",
};

/** A queda cujo motivo esta janela não conhece: diz o que sabe, e não inventa a causa. */
const QUEDA_DESCONHECIDA =
  "Sua tela parou de ser compartilhada.\nNinguém está vendo a sua tela. Compartilhe de novo para recomeçar.";

/**
 * A frase de uma transmissão desta pessoa que caiu, pelo que ela mostrava
 * (`source`) e pelo motivo (`reason`) do `ScreenShareFell`. A da câmera fala
 * da câmera e manda ligá-la de novo (`FRASES_DA_CAMERA.quedas`).
 */
function fraseDaQuedaDaTransmissao(tipo, motivo) {
  if (tipo === "camera") return FRASES_DA_CAMERA.quedas[motivo] ?? FRASES_DA_CAMERA.quedaDesconhecida;
  return QUEDAS[motivo] ?? QUEDA_DESCONHECIDA;
}

/**
 * Por que a transmissão de tela **desta pessoa** está pausada, dito a ela.
 *
 * Os nomes são os de `PARADAS` (`seele_ffi::motivos_de_parada_da_tela`), e
 * chegam em `minha_transmissao.parada`. É outro dicionário porque quem lê é
 * outro: `PARADAS` fala a quem assiste, no palco; estas falam a quem
 * transmite, ao lado do COMPARTILHAR, e a primeira coisa que ela precisa saber
 * é que **ninguém está vendo** — o espelho dela mostra o último quadro e o
 * botão segue em PARAR DE COMPARTILHAR, como se estivesse tudo no ar.
 *
 * É o contrário de `QUEDAS`: a transmissão continua, o núcleo a retoma
 * sozinho, e a frase diz para esperar. Não há o que apertar.
 *
 * Até a 1.0 esta pausa era muda para quem transmitia: o teto parava o vídeo
 * para a voz não picotar, e o `parada` do retrato era sempre `null`.
 */
const PAUSAS_DA_MINHA_TELA = {
  SinalCritico:
    "Sua tela foi pausada para manter a voz clara.\n" +
    "Ninguém a está vendo agora. Ela volta sozinha quando o sinal melhorar.",
  AbaixoDoPiso:
    "Sua tela foi pausada: a conexão está fraca demais para qualquer imagem.\n" +
    "Ninguém a está vendo agora. Ela volta sozinha quando o caminho abrir.",
};

/** A pausa cujo motivo esta janela não conhece: diz o que sabe, e não inventa a causa. */
const PAUSA_DESCONHECIDA_DA_MINHA_TELA =
  "Sua tela está pausada.\nNinguém a está vendo agora. Ela volta sozinha.";

/**
 * A frase da pausa da transmissão de tela desta pessoa, ou `""` sem pausa.
 * `transmissao` é a `minha_transmissao` do retrato.
 */
function fraseDaPausaDaMinhaTela(transmissao) {
  const motivo = transmissao?.parada;
  if (!motivo) return "";
  return PAUSAS_DA_MINHA_TELA[motivo] ?? PAUSA_DESCONHECIDA_DA_MINHA_TELA;
}

/**
 * O nome do caminho, ou nada.
 *
 * `null` e não «DIRETO», e não «DESCONHECIDO»: **sem informação a tela não
 * escreve nada**. A escada tem cinco degraus e a palavra que se inventaria
 * apagaria a distinção que importa — num furo de NAT a conversa é direta *e*
 * alguém soube que ela existe. Inventar um nome quando não se sabe é a mentira
 * confiante que o ADR 0022 existe para não produzir.
 *
 * Um nome que este arquivo não conhece também vira `null`, e é a única
 * divergência deliberada com `desconhecida`: aquela existe para uma falha, que
 * é quando dizer o nome cru ainda ajuda quem relata. Esta é uma métrica, e uma
 * métrica que imprime o nome de uma variante do Rust ao lado de `RTT 41ms` é
 * ruído. Quem pega esse caso é o guarda, antes de sair daqui.
 */
function fraseDeCaminho(caminho) {
  if (typeof caminho !== "string") return null;
  return CAMINHOS[caminho] ?? null;
}

/**
 * A frase para uma falha de conexão.
 *
 * O erro chega como enum — nunca como texto — e é aqui que ele vira uma frase.
 * Um `PinChanged` carrega as duas impressões digitais porque a coisa toda é um
 * humano compará-las (ADR 0003).
 */
/**
 * Por que um nome público não virou link, com o conserto na própria frase.
 *
 * Uma por recusa, e não uma frase genérica: quem digita este campo acabou de
 * mexer num DNS e erra por um detalhe de cada vez. «Nome inválido» manda a
 * pessoa procurar o que está errado; estas dizem.
 *
 * `ComEsquema` é a mais comum de todas, porque o gesto natural é copiar da
 * barra do navegador — e é por isso que o Rust a confere antes da barra: um
 * `http://casa.exemplo` tem as duas coisas, e ler «tire a barra» mandaria
 * apagar o caractere errado.
 */
/**
 * Por que uma versão de MOD foi retirada de circulação.
 *
 * A lista é fechada e mora no indexador (`listas.json`); aqui ficam as frases,
 * como o ADR 0012 manda. Um motivo que chegue sem frase aparece como o
 * identificador cru — o que é feio e honesto, e melhor que uma frase genérica
 * que esconda qual dos sete defeitos aconteceu.
 */
const MOTIVOS_DE_REVOGACAO = {
  "credencial-vazada": "uma senha ou chave de acesso ficou exposta no código publicado",
  "leitura-de-disco-fora-da-pasta": "ele lia arquivos fora da pasta dele",
  "rede-nao-declarada": "ele falava com a rede sem declarar isso",
  "dado-enviado-a-terceiro": "ele mandava dados para um terceiro",
  "nao-corresponde-ao-commit": "os arquivos publicados não são os mesmos que foram revisados",
  "pedido-do-autor": "o autor pediu a retirada",
  "migracao-que-corrompe": "uma atualização dele estragava os dados guardados",
};

/**
 * Por que um pacote instalado não serve, depois do «não serve:» da gestão de
 * MODs (tarefa 13 do plano da F3, Step 6b).
 *
 * As chaves são os nomes de `refusal_name` (`crates/seele-core/src/mods.rs`),
 * e o guarda `todo_pacote_recusado_e_dito_com_uma_frase` cobra uma frase para
 * cada um. Antes, a gestão dizia o nome cru — «não serve: empty» —, e um
 * código não diz a ninguém o que fazer. Um nome que chegue sem frase continua
 * aparecendo cru, como em `MOTIVOS_DE_REVOGACAO`: feio, e honesto.
 */
/**
 * **As APIs de MOD que o Servidor 0.15 roda**: a linha `0.15` de
 * `APIS_POR_LINHA` (`crates/seele-proto/src/mods.rs`). Escritas aqui uma vez
 * só, para as três frases que as dizem (o `api-too-old`, o `ModsDeApiAntiga` e
 * a linha do pacote no cache, em `camada-mods.js`). O JavaScript não tem ponte
 * para a tabela, e a bancada `hospedar-com-mod-antigo.cjs` confere esta cópia
 * contra ela. Uma API mais velha que todas estas nenhum servidor de hoje roda.
 */
const APIS_DO_SERVIDOR_0_15 = Object.freeze([3, 4, 5]);
/** As mesmas, como as frases as dizem: «3 a 5». */
const APIS_DO_SERVIDOR_0_15_DITAS = `${APIS_DO_SERVIDOR_0_15[0]} a ${APIS_DO_SERVIDOR_0_15.at(-1)}`;

/**
 * As APIs de MOD que este aplicativo roda (`seele_proto::mods::APIS_ACEITAS`).
 * Mora aqui, antes das frases, porque elas a dizem e são montadas no
 * carregamento; a `API_DESTE_APLICATIVO` (a mais nova) fica na `camada-mods.js`.
 */
const APIS_QUE_ESTE_APLICATIVO_ACEITA = Object.freeze([8, 7, 6]);

/** Uma lista dita em português: «6, 7 e 8» / «6, 7 ou 8»; uma só, ela mesma. */
function dizerLista(itens, conjuncao) {
  const textos = itens.map(String);
  if (textos.length < 2) return textos.join("");
  return `${textos.slice(0, -1).join(", ")} ${conjuncao} ${textos.at(-1)}`;
}
const APIS_ACEITAS_ORDENADAS = [...APIS_QUE_ESTE_APLICATIVO_ACEITA].sort((a, b) => a - b);
/** «6, 7 e 8», «6, 7 ou 8»: derivadas da constante, e não escritas à mão. */
const APIS_ACEITAS_DITAS_E = dizerLista(APIS_ACEITAS_ORDENADAS, "e");
const APIS_ACEITAS_DITAS_OU = dizerLista(APIS_ACEITAS_ORDENADAS, "ou");

const RECUSAS_DE_PACOTE = {
  "malformed": "o mod.json dele não é um JSON que este app lê, ou tem um campo que ele não conhece",
  "schema-too-new": "o mod.json dele é de um formato mais novo que este app; atualize o aplicativo",
  "api-too-new": "ele é de uma API mais nova que a deste app; atualize o aplicativo",
  // A API 7 (0.17; `Refused::PermissoesPedemApiNova` e `PermissoesInvalidas`,
  // `refusal_name` no seele-sessao): as permissões de MOD dos cargos.
  "permissoes-pedem-api-nova":
    "ele declara permissões de cargos, mas diz ser de uma API anterior à 7; quem publica precisa declarar a API 7",
  "permissoes-invalidas":
    "a lista de permissões que ele declara é inválida (nome repetido, vazio ou fora do formato); quem publica precisa corrigi-la",
  // A API 8 (`Refused::PlataformasPedemApiNova`, `PlataformasVazias` e
  // `PlataformaRepetida`, `refusal_name` no seele-sessao): onde o MOD roda.
  "plataformas-pedem-api-nova":
    "ele declara em que plataformas roda, o que só existe a partir da API 8, mas diz ser de uma API anterior; quem publica precisa declarar a API 8",
  "plataformas-vazias":
    "a lista de plataformas que ele declara está vazia, e assim ele não roda em lugar nenhum; quem publica precisa listar app, navegador ou as duas, ou tirar o campo",
  "plataforma-repetida":
    "a lista de plataformas que ele declara repete uma plataforma; quem publica precisa corrigi-la",
  // Os poderes da API 8 (`Refused::PoderesPedemApiNova` e as que vêm com ela,
  // `refusal_name` no seele-sessao): o que o MOD pode fazer além de pintar.
  "poderes-pedem-api-nova":
    "ele pede permissões especiais ou uma parte que roda no computador, que só existem a partir da API 8, mas diz ser de uma API anterior; quem publica precisa declarar a API 8",
  "poderes-vazios":
    "a lista de permissões especiais que ele declara está vazia, e assim ele não pede nenhuma; quem publica precisa listar a permissão que quer ou tirar o campo",
  "poder-repetido":
    "a lista de permissões especiais que ele declara repete uma permissão; quem publica precisa corrigi-la",
  "poderes-exigem-so-o-app":
    "ele pede permissões especiais, que abrem conexões no computador de quem usa, mas não diz que roda só no app; quem publica precisa declarar plataformas como [\"app\"], porque o navegador não tem como",
  "maquina-fora-do-pacote":
    "a parte que roda no computador, que ele declara, aponta para fora da pasta do pacote; quem publica precisa apontar para um arquivo de dentro dela",
  "maquina-sem-poderes":
    "ele declara uma parte que roda no computador, mas nenhuma permissão especial para ela usar; quem publica precisa declarar a permissão ou tirar essa parte",
  "porta-sem-entrar-no-jogo":
    "ele declara a porta do jogo, mas não a permissão entrar-no-jogo que decide quem pode usá-la, e assim ninguém conseguiria se conectar ao jogo; quem publica precisa declarar a permissão",
  "poderes-sem-maquina":
    "ele pede permissões especiais, mas não tem a parte que roda no computador para usá-las, e assim a porta do jogo nunca abriria; quem publica precisa declarar essa parte ou tirar as permissões",
  "maquina-sem-servidor":
    "ele declara uma parte que roda no computador, mas não a parte do servidor que a liga e a oferece ao dono do servidor; quem publica precisa declarar a parte do servidor",
  "api-too-old": `ele é de uma API mais velha que a 6, a mais velha que este app roda; procure a versão dele para a API ${APIS_ACEITAS_DITAS_OU}, ou use o Servidor 0.15 pela tela de versões do SEELE, que roda as APIs ${APIS_DO_SERVIDOR_0_15_DITAS}`,
  "malformed-id": "o identificador dele não é «autor/nome»",
  "empty": "ele não declara nem a parte da janela nem a do servidor, e não faria nada",
  "tema-sem-metade-de-servidor": "ele declara que muda a aparência, mas não tem a parte do servidor, que é quem aplica a aparência: o tema nunca apareceria",
  "arquivo-invalido": "ele declara um arquivo fora da pasta do pacote",
  "arquivos-demais": "ele declara mais arquivos do que o app carrega",
  // Os tetos do `reach` no anúncio da linha 2 (`Refused::AlcancesDemais` e
  // `AlcanceGrandeDemais`, `refusal_name` no seele-sessao).
  "alcances-demais":
    "ele declara mais de 16 itens na lista do que pode acessar; quem publica precisa juntar alguns",
  "alcance-grande-demais":
    "um item dessa lista é longo demais (passa de 48 bytes); quem publica precisa encurtá-lo",
};

const NOMES_RECUSADOS = {
  Vazio: "O nome tem só espaços.\nDeixe o campo em branco para usar o endereço numérico de sempre.",
  ComEspaco:
    "O nome do servidor não pode ter espaço.\nQuem receber o link o veria partido no meio da mensagem.",
  ComEsquema:
    "Apague o «http://» do começo.\nAqui vai só o nome — casa.exemplo.br —, sem o que o navegador põe na barra.",
  ComBarra:
    "Apague o que vem depois da barra: aqui vai só o endereço do servidor.\nAqui vai o endereço do servidor, e não um caminho dentro dele.",
  ComCaractereQueNaoServe:
    "O nome tem um caractere que não pode ser usado em endereço.\nValem letras, números, hífen e ponto — e os dois-pontos da porta.",
};

/**
 * A etapa de uma ligação, com o nome de quem é chamado (tarefa 28 da F7; spec de
 * 23/09, «Erros e frases»), ou `null` para a frase de sempre.
 */
function fraseDaEtapaDaLigacao(etapa, nome) {
  if (etapa && typeof etapa === "object" && etapa.Tocando) {
    return `Chamando ${nomeNaFrase(nome)}…`;
  }
  return null;
}

/** O nome de quem é chamado, como as frases o escrevem. */
function nomeNaFrase(nome) {
  return String(nome ?? "");
}

/**
 * **A frase de quem liga** (tarefa 28 da F7; spec de 23/09, «Erros e frases»,
 * quem liga), com o nome de quem foi chamado, ou `null` quando o desfecho não é
 * de uma ligação e a frase de sempre (`fraseDeErro`) serve.
 *
 * A trilha decide uma linha só: «parece estar online, mas a conexão direta não
 * abriu» é quando o ponto de encontro deu onde a sala mora (houve tentativa) e
 * nenhum candidato respondeu.
 */
function fraseDaLigacao(erro, nome, trilha) {
  const quem = nomeNaFrase(nome);
  const razao = erro?.Refused?.reason;
  if (razao === "NinguemAtendeu") return `${quem} não atendeu`;
  if (razao === "ChamadaRecusada") return `${quem} recusou a ligação`;
  if (razao === "ChamadaEncerrada") return `${quem} encerrou a ligação`;
  if (razao === "RateLimited") return `Você ligou muitas vezes para ${quem}. Espere um pouco e ligue de novo.`;
  if (razao === "ServerFull") return `A ligação de ${quem} está cheia (limite de 6 pessoas)`;
  const localizar = erro?.NaoLocalizou?.motivo;
  if (localizar === "PontoMudo" || localizar === "PontoNaoResolve") {
    return (
      "Não foi possível ligar pelo código: o serviço de encontro não respondeu. " +
      "Tente de novo daqui a pouco; links de servidor continuam funcionando"
    );
  }
  if (localizar === "NinguemMora") {
    const frase =
      `${quem} não está disponível: o SEELE do outro lado está fechado ` +
      "ou não está recebendo ligações";
    // **O app não liga para quem só tem a página** (ADR 0068): essa pessoa não
    // hospeda sala, e o app não tem mais a conversa direta. O caminho é ela
    // ligar para o código de quem tem o app, e a frase orienta. Na página a
    // conversa direta já foi tentada antes desta frase.
    return PONTE_NO_LUGAR_DO_TAURI
      ? frase
      : `${frase}. Se a pessoa usa o SEELE pelo navegador ou pelo celular, peça para ela ligar para o seu código`;
  }
  // O ponto achou a sala, e ela não respondeu ao chamado dele a tempo.
  if (localizar === "AnfitriaoCalado" || localizar === "SoAEscuta") {
    return `${quem} parece estar online, mas não atendeu a tempo: tente de novo em alguns segundos`;
  }
  if (localizar === "PontoRecusou") {
    return "Muitas tentativas de ligação em pouco tempo: espere um pouco e ligue de novo";
  }
  // Desligado por `$SEELE_ENCONTRO`, e não por um ajuste da tela: não há
  // botão para religar, e a frase não promete um.
  if (localizar === "SemPonto") {
    return "Ligações por código estão desligadas neste computador: links de servidor continuam funcionando";
  }
  // Só na página (ADR 0068): o ponto achou a sala e não disse com que
  // certificado ela atende, e sem isso o navegador não fecha a conexão segura.
  if (localizar === "SemImpressao") {
    return (
      `${quem} está online, mas esta página não consegue entrar na ligação: ` +
      "o SEELE do outro lado, ou o serviço de encontro, é de uma versão anterior. " +
      "Peça para a pessoa atualizar o SEELE, ou ligue pelo app"
    );
  }
  if (erro?.CodigoNaoBate) {
    return (
      "Quem atendeu não é o dono deste código. Nada foi enviado, e a ligação foi cortada. " +
      "Confirme o código com a pessoa por outro meio."
    );
  }
  if (erro?.SePassouPorCodigo) {
    return `Alguém tentou se passar por ${quem}, e a ligação foi cortada. Confirme com a pessoa por outro meio antes de ligar de novo.`;
  }
  if (erro?.OutraLinha) {
    return `${quem} usa uma versão do SEELE incompatível com a sua. Peça para a pessoa atualizar o SEELE, ou atualize o seu.`;
  }
  const semCaminho = erro === "Unreachable" || erro === "SemResposta" || erro === "HandshakeTimeout";
  const tentou =
    Array.isArray(trilha) &&
    trilha.some((passo) => passo?.etapa && typeof passo.etapa === "object" && passo.etapa.Tentando);
  if (semCaminho && tentou) {
    return (
      `Não foi possível conectar com ${quem}: a pessoa parece estar online, mas a conexão direta ` +
      "entre as duas internets não abriu. Tentem por outra rede (ex.: dados do celular)."
    );
  }
  return null;
}

/**
 * **Os MODs que viraram parte do produto** (0.19: o PERFIS), com a versão que
 * os incorporou: o espelho de `INCORPORADOS`, em
 * `seele-server/src/mods/incorporados.rs`. O servidor recusa ligá-los
 * (`ModIncorporado`); a gestão desabilita o LIGAR, e o ANTES DE HOSPEDAR diz
 * que o produto os incorporou no lugar de oferecer ATUALIZAR. Aqui, e não em
 * `camada-mods.js`, porque esta frase e a tela de hospedar também os leem, e
 * este arquivo carrega antes de todos.
 */
const MODS_INCORPORADOS_AO_PRODUTO = new Map([["seele/perfis", "0.19"]]);

/** Ambiente da aplicação, informado pela ponte; navegador tem precedência ao SO. */
function ambienteDasInstrucoes() {
  if (typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI) return "web";
  return typeof document !== "undefined" ? document.getElementById("barra-janela")?.dataset.plataforma ?? "outro" : "outro";
}

function fraseDeErro(erro, apelido, deOnde) {
  // A unidade do nativo para a conexão segura não verificada (0.17): a mesma
  // frase da página, que não acusa ninguém. Ver o ramo de objeto, abaixo.
  if (erro === "ConexaoSeguraNaoVerificada") return FRASES_DO_TRANSPORTE.falha.ImpressaoDiferente;
  if (erro === "SemResposta") {
    if (typeof CELULAR === "object" && CELULAR !== null) return FRASES_DO_CELULAR.semResposta;
    const ambiente = ambienteDasInstrucoes();
    const orientacao = {
      web: "Confira o link e as permissões de rede deste navegador; o dono do servidor confere se ele está ligado.",
      macos:
        "Ligue a permissão de rede local do SEELE em Ajustes do Sistema › Privacidade e Segurança; " +
        "o dono do servidor confere se ele está ligado e se a porta dele está liberada no roteador.",
      windows:
        "Confira se o Firewall do Windows deixa o SEELE se conectar; " +
        "o dono do servidor confere se ele está ligado e se a porta dele está liberada no roteador.",
    };
    return orientacao[ambiente] ? "O servidor não respondeu.\n" + orientacao[ambiente] : FRASES.SemResposta;
  }
  if (erro === "ScreenShareUnavailable" && ambienteDasInstrucoes() === "web") {
    return "Não foi possível compartilhar a tela.\nEscolha de novo a tela ou janela, e confira se este navegador tem permissão para gravar a tela.";
  }
  // Um nome que este arquivo não conhece (`SomeNewVariant`) vai à
  // `desconhecida`, que diz a frase para gente e põe o nome cru depois dela,
  // para quem relata. Um texto com espaço já é frase (a ponte do navegador
  // rejeita com algumas), e passa como veio.
  if (typeof erro === "string") {
    // **O código do servidor que não abre** (ADR 0069), pelo `analisar_convite`
    // do app: `CodigoDoServidorTamanho:19`, com o detalhe depois de `:`. A
    // frase é a do motivo inteiro, a mesma do `ler_entrada`.
    const doCodigo = /^CodigoDoServidor([A-Za-z]+)(?::(.+))?$/.exec(erro);
    if (doCodigo) {
      const [, motivo, detalhe] = doCodigo;
      return fraseDoCodigoDoServidor({
        motivo,
        simbolos: motivo === "Tamanho" && detalhe ? Number(detalhe) : null,
        caractere: motivo === "Simbolo" ? (detalhe ?? null) : null,
      });
    }
    return FRASES[erro] ?? (/^[\w:.-]+$/.test(erro) ? desconhecida(erro) : erro);
  }
  if (erro && typeof erro === "object") {
    // **A resposta de outra sessão** (E3 da 0.17; `invoke`, em `base.js`): o
    // pedido foi feito noutro servidor, e a resposta chegou depois de a janela
    // trocar de servidor. O que ele fez valeu lá; aqui nada foi aplicado.
    if (erro.ForaDaVista) {
      return "Isto foi feito em outro servidor.\nA resposta chegou depois da troca, e ficou com ele: volte a ele para ver.";
    }
    // As duas falhas com campo da mesa de texto da 1.0 (`ConnectionError`): o
    // servidor que negociou menos que o verbo pede, e o corpo de uma edição
    // acima do teto. Sem estes dois ramos elas caíam na `desconhecida`.
    if (erro.ServidorAntigo) return FRASES.ServidorAntigo;
    if (erro.MensagemGrandeDemais) return FRASES.MensagemGrandeDemais;
    // A fila da câmera cheia traz quantos quadros ficaram; a frase diz o que
    // isso é para quem lê, e o número vai na tela ao lado dela (`camera.js`).
    if (erro.CameraQueueFull) return FRASES.CameraQueueFull;
    if (erro.Recusado?.motivo) {
      const motivo = erro.Recusado.motivo;
      // Um formato que o produto reconhece e não aceita, pelo nome dele: as
      // Fotos do iPhone entregam HEIC (rascunho da API 6, §7.1).
      if (motivo === "tipo-recusado:heic") {
        return "Este arquivo é HEIC, que o SEELE não lê. Use uma imagem PNG, JPEG, WebP ou GIF.";
      }
      return {
        "arquivo-grande-demais": "Escolha uma imagem de até 10 MB.",
        "midia-grande-demais": "A imagem excede 10 MB.",
        "arquivo-ilegivel": "Não foi possível ler o arquivo escolhido.",
        "formato-desconhecido": "Use uma imagem PNG, JPEG, WebP ou GIF.",
        "exigido-por-este-servidor": "Desative o mod e salve antes de apagar.",
        // A escolha de quem pinta o servidor (tarefa 17f.0 da F3): o servidor
        // confere de novo o que a tela mostrou, e nada mudou.
        "mod-desligado": "Este mod não está ligado neste servidor: ligue-o e salve antes de escolhê-lo.",
        "sem-porta-de-tema": "Este mod não declara que muda a aparência, e não pode mudar a aparência do servidor.",
        // Apagar um pacote do cache (`FalhaAoApagarPacote`, em `mods.rs`).
        "nao-esta-aqui": "Este pacote já não estava guardado neste computador.",
        "nao-apaguei": "O disco não deixou apagar este pacote, e o motivo está no seele.log. Feche o que usa o mod e tente de novo.",
        "hash-torto": "Este pedido não aponta um pacote guardado, e nada foi apagado.",
      }[motivo] ?? `Não deu certo, e o SEELE não sabe dizer por quê (${motivo}).`;
    }
    // **Um MOD ligado que este app não roda** (o corte da API 6; tarefa 13 do
    // plano da F3, Step 5b): o servidor não sobe calado. Cada MOD com o nome e
    // a API que o pacote declara; o que não tem o pacote nesta máquina sai sem
    // número — «API 0» seria «não sei» escrito como um fato. As três saídas são
    // as do dono (08/10), nesta ordem.
    if (erro.ModsDeApiAntiga) {
      const mods = erro.ModsDeApiAntiga.mods ?? [];
      // Zero também é «não sei»: o Rust manda `None`, e um zero que chegasse
      // por outro caminho não vira número escrito.
      // Uma API fora das do Servidor 0.15 nenhum servidor de hoje roda, e a
      // saída de hospedar por ele só vale para quem ele roda (lote 58-1,
      // rodada 2).
      // Um MOD incorporado ao produto não se atualiza (0.19): a frase dele é
      // a da incorporação, e não a das três saídas.
      const ditos = mods.map(([id, api]) => (MODS_INCORPORADOS_AO_PRODUTO.has(id)
        ? FRASES_ANTES_DE_HOSPEDAR.modIncorporado(id, MODS_INCORPORADOS_AO_PRODUTO.get(id))
        : !api
        ? `${id}: o pacote deste mod não está neste computador — baixe-o de novo, ou desligue o mod.`
        : APIS_DO_SERVIDOR_0_15.includes(api)
          ? `${id}: feito para uma versão antiga dos mods (API ${api}), que só roda no Servidor 0.15.`
          : `${id}: feito para uma versão dos mods (API ${api}) que nenhum servidor de hoje roda.`));
      const algumComApi = mods.some(([id, api]) => Boolean(api) && !MODS_INCORPORADOS_AO_PRODUTO.has(id));
      const algumDo015 = mods.some(([, api]) => APIS_DO_SERVIDOR_0_15.includes(api));
      return (
        "Este servidor usa um mod que este app não aceita.\n" +
        ditos.join("\n") +
        (algumComApi
          ? `\nAtualize o mod para a versão da API ${APIS_ACEITAS_DITAS_OU}; ` +
            (algumDo015 ? "ou hospede pelo Servidor 0.15, na tela de versões do SEELE; " : "") +
            "ou desative o mod e hospede sem ele: os dados dele ficam guardados."
          : "")
      );
    }
    // **As saídas de quem hospeda com um MOD de API antiga**, as recusas com
    // campo (`FalhaAoResolverModAntigo`, em `mods.rs`; as sem campo estão no
    // `FRASES`). O motivo de um pacote que não serve é um nome: os do núcleo
    // têm frase em `RECUSAS_DE_PACOTE`, e dois vêm da leitura por hash.
    if (erro.PacoteNaoServe) {
      const motivo = erro.PacoteNaoServe;
      const porque = {
        "conteudo-de-outro-mod": "o pacote baixado é de outro mod",
        "conteudo-nao-bate": "o conteúdo do pacote não é o que o catálogo publicou",
      }[motivo] ?? RECUSAS_DE_PACOTE[motivo] ?? `motivo desconhecido (${motivo})`;
      return `A versão nova deste mod não pode ser usada: ${porque}.\nO mod continua como estava.`;
    }
    // **A portaria de outra hospedagem** (E7): o ato foi aberto para um
    // servidor que parou, ou que subiu de novo, depois do diálogo. O Rust
    // recusa (`FalhaNaPortaria::HospedagemNaoConfere`), e a janela também,
    // antes de perguntar. Nada foi decidido; a fila já é a de agora.
    if (erro.HospedagemNaoConfere) {
      return (
        "O servidor mudou enquanto você decidia.\n" +
        "Nada foi decidido. A lista de pedidos abaixo é a do servidor de agora: confira quem está nela e decida de novo."
      );
    }
    // A escolha não foi guardada (o disco): o banco não foi tocado (P1 da 0.17).
    if (typeof erro.NaoGuardou === "string") {
      return `A escolha para este mod não foi salva: ${erro.NaoGuardou}.\nOs dados do servidor não foram mexidos; tente de novo.`;
    }
    // O `hospedar` fez a cópia e a conversão, e uma escolha estagiada não se
    // aplicou: nada subiu, a escolha continua pendente e a cópia feita fica.
    if (erro.EscolhaDeModNaoAplicou) {
      return (
        "Uma escolha de mod falhou e o servidor não ligou.\n" +
        `${erro.EscolhaDeModNaoAplicou.motivo ?? ""}\n` +
        "A escolha continua guardada, e a cópia de segurança feita antes fica. Confira o mod e hospede de novo."
      ).replace("\n\n", "\n");
    }
    // A de unidade com o mesmo nome é da `FalhaNoMod`, e chega como texto: esta
    // chega como objeto, com o que o banco disse.
    if (typeof erro.BancoNaoRespondeu === "string") {
      return (
        `O SEELE não conseguiu ler os dados deste servidor: ${erro.BancoNaoRespondeu}.\n` +
        "O mod continua como estava."
      );
    }
    // ADR 0046: esta versão foi revogada. A frase diz o defeito e o conserto,
    // como a lista assinada os escreve — nunca uma recusa genérica. Serve a
    // `FalhaAoHospedar` e a `conferir_esta_versao`, que usam o mesmo nome.
    // **Os dados deste servidor são de uma versão mais nova do SEELE** (spec da
    // 0.16, §8). O servidor recusou o banco sem tocar nele, e o remédio é um só:
    // atualizar. Os números do esquema vão ao fim, para quem relata, e não no
    // título — quem lê precisa saber que é a versão e o que fazer.
    // **O servidor recusou a pergunta** (`ConnectionError::PedidoRecusado`):
    // hoje, a pesagem de um canal antes de apagá-lo. A caixa de quem perguntou
    // já diz o que não deu («Não consegui contar…»); daqui vão o porquê e o que
    // fazer, os mesmos da faixa do «NÃO DEU» (`CAUSAS_DE_RECUSA`).
    if (erro.PedidoRecusado) {
      const porque = CAUSAS_DE_RECUSA[erro.PedidoRecusado.causa];
      return porque ? `${porque.causa}.\n${porque.fazer}` : `${AVISOS.PedidoRecusado}.`;
    }
    if (erro.BancoDoFuturo) {
      const { gravado, conhecido } = erro.BancoDoFuturo;
      return (
        "Os dados deste servidor são de uma versão mais nova do SEELE.\n" +
        "Esta versão não os abre, para não estragá-los: atualize o app e hospede de novo.\n" +
        `(formato dos dados: ${gravado}; esta versão lê até o ${conhecido})`
      );
    }
    // O portão da conversão do `hospedar` (E2 da 0.17): nada subiu e nada foi
    // convertido. A tela ANTES DE HOSPEDAR mostra os dois com a ação.
    if (erro.DadosNaoVerificados) {
      return `${FRASES_ANTES_DE_HOSPEDAR.dadosNaoVerificados}\nNada ligou e nada foi alterado.`;
    }
    if (erro.CopiaDeSeguranca) {
      const etapa = erro.CopiaDeSeguranca.falha?.etapa;
      return `A cópia de segurança falhou.\n${FRASES_ANTES_DE_HOSPEDAR.copiaParou[etapa] ?? FRASES_ANTES_DE_HOSPEDAR.copiaParouSemEtapa}`;
    }
    if (erro.EstaVersaoRevogada) {
      const { defeito, corrigida_em: corrigida } = erro.EstaVersaoRevogada;
      return (
        "Esta versão do SEELE foi retirada por um defeito.\n" +
        `O defeito: ${defeito}\n` +
        (corrigida
          ? `A ${corrigida} corrige. Atualize antes de hospedar ou de entrar.`
          : "Atualize antes de hospedar ou de entrar.")
      );
    }
    // **A conexão segura que não se verificou, sem prova de quem atendeu**
    // (0.17; revisão do Codex). O nativo sabe que o DTLS falhou e não tem a
    // impressão ofertada para comparar: não acusa ninguém. «A chave mudou» só
    // com o `PinChanged` (as duas impressões), e «não é o servidor do convite»
    // só com o `InviteMismatch` (idem). Pedido ao B em `pedidos.md`.
    if (erro.ConexaoSeguraNaoVerificada !== undefined) {
      return FRASES_DO_TRANSPORTE.falha.ImpressaoDiferente;
    }
    // **A falha do enlace da página** (`rtc-web.js`, pela `motivoDaFalhaDoEnlace`
    // da `sessao-web.js`): cada motivo tem frase no bloco do transporte, e
    // nenhuma tela larga a lia. O `connect` da casca larga no navegador rejeita
    // com o objeto inteiro (`entrarPeloEndereco`, na ponte), e ele caía na
    // `desconhecida`: «ALGO FALHOU E ESTE APP NÃO SABE EXPLICAR O QUÊ», com o
    // JSON embaixo, para uma falha que o produto sabia nomear (medido em
    // 12/11/2026). Um motivo novo sem frase continua indo à `desconhecida`, que
    // diz o que era.
    if (erro.FalhaDoEnlace) {
      const frase = FRASES_DO_TRANSPORTE.falha[erro.FalhaDoEnlace.motivo];
      if (typeof frase === "string") return frase;
    }
    // O alarme do ADR 0003, em palavras de quem usa: o texto para gente
    // primeiro, e os dois códigos depois, para quem compara.
    if (erro.PinChanged) {
      return (
        "Este servidor não tem a mesma identificação de antes.\n" +
        "Pode ser que o dono do servidor o tenha reinstalado, ou que alguém esteja no lugar dele. " +
        "Não entre antes de confirmar com o dono do servidor, por outro meio.\n" +
        `código guardado: ${erro.PinChanged.pinned}\n` +
        `código recebido: ${erro.PinChanged.offered}`
      );
    }
    // **O apelido gravado que o `Hello` não leva** (pendência 58, item 55;
    // lote C55 da F5). A FFI o recusa antes de discar, com o teto em bytes; era
    // NADA RESPONDEU NESSE ENDEREÇO, com o servidor de pé. O remédio é do
    // perfil, e a tentativa seguinte lê o apelido de lá (`conectar` esquece o
    // recusado).
    if (erro.ApelidoGrandeDemais) {
      const teto = erro.ApelidoGrandeDemais.limite_bytes;
      return (
        "Seu apelido é longo demais para este servidor.\n" +
        `Abra o perfil, encurte o apelido e entre de novo: cabem ${teto} letras sem acento; acento e emoji ocupam mais.`
      );
    }
    // A impressão prometia uma chave e quem atendeu ofertou outra. Não é
    // troca de chave — nenhum pino prova o servidor ali — então a frase acusa
    // quem prometeu, e não a continuidade do servidor.
    //
    // **A recusa é dentro do TLS, antes do `Hello`** (S2b da análise de 22/09):
    // o verificador do núcleo confere a impressão no aperto de mão, e o convite,
    // a senha e o apelido não chegam a quem atendeu com a chave errada. A frase
    // diz isso porque muda o que a pessoa faz: esse servidor não ficou com o
    // convite, e não há por que pedir outro por causa dele.
    //
    // **Diz só isso: nada de «nada», de «nenhum» nem de «esta máquina».**
    // - O `ClientHello` do TLS (nome, ALPN, chave efêmera) sai antes de haver o
    //   que conferir.
    // - Os candidatos de um convite correm em paralelo, cada um com o próprio
    //   `Hello` depois do próprio TLS, e quando todos falham o núcleo mostra a
    //   primeira falha de quem respondeu, na ordem de conclusão. Um candidato
    //   que recusou no TLS pode terminar antes de outro que já entregou o
    //   convite, a senha e o apelido ao servidor verdadeiro. O escopo que
    //   sempre vale é «a ele»: a quem atendeu com a chave errada.
    //
    // Vale também para quem volta pela lista de servidores, que confere pela
    // impressão que a lista guardou (S3). É `#boot-erro`, e não o veredito
    // laranja da sessão, porque não há sessão nenhuma.
    //
    // **E quem prometeu muda a frase.** `deOnde` (`deOndeVeio`, em
    // `tela-boot.js`) diz se a impressão veio do link colado ou da lista. Da
    // lista, não há link nenhum a confirmar com ninguém: o título fala da
    // lista, e o remédio é colar de novo o link do servidor (a volta confere
    // pela impressão do link, e a lista passa a guardar a que ele confirmou) ou
    // removê-lo da lista. Serve a uma lista gravada pela 0.15.0 com a impressão
    // de outro servidor, que passa a ser recusada em todo endereço onde nenhum
    // pino prova o servidor (um alvo de LAN, um endereço sem pino), e a um
    // servidor que trocou de chave. **O remédio não diz que a lista está
    // errada**, porque nem sempre está: numa colisão de LAN (outro servidor,
    // já fixado, atendendo no endereço de casa do anfitrião) ou num quarto
    // hostil, a lista guardou a impressão certa, e quem atendeu é que não é o
    // servidor dela. Por isso ele diz quando colar o link. Sem `deOnde`, a
    // frase é a do link.
    if (erro.InviteMismatch) {
      const recebido = `código recebido: ${erro.InviteMismatch.offered}`;
      if (deOnde?.origem === "Lista") {
        return (
          "Este não é o servidor salvo na sua lista.\n" +
          "O link, a senha e o apelido não chegaram a ele. " +
          "Se a identificação do servidor mudou, ou a lista guardou a errada, peça o link ao dono do servidor e cole de novo; ou remova o servidor da lista.\n" +
          `código na lista: ${erro.InviteMismatch.expected}\n` +
          recebido
        );
      }
      return (
        "Este não é o servidor do link.\n" +
        "Pode ser alguém se passando por ele, ou o link estar errado. O link, a senha e o apelido não chegaram a ele. " +
        "Peça o link de novo a quem o mandou, por outro meio.\n" +
        `código no link: ${erro.InviteMismatch.expected}\n` +
        recebido
      );
    }
    // **O servidor fala uma versão que este app não fala** (P8 do plano F1b;
    // ADR 0058). Até a 0.15 isto era NADA RESPONDEU NESSE ENDEREÇO, de um
    // servidor que tinha respondido, e respondido justamente a versão dele, no
    // primeiro byte da resposta. A frase diz a versão do servidor, e não o
    // número do fio.
    //
    // **Pelos dois campos que a FFI manda, e não pela forma do texto da
    // versão** (decisão da orquestradora de 15/10):
    // - `servidor`, só quando é uma versão que o launcher abre («0.15»);
    // - `mais_nova`, quando o número está acima do deste app: toda 1.x fala o
    //   primeiro número da 1.0 (ADR 0058), então quem o recusa é mais novo, e o
    //   remédio é atualizar;
    // - nenhum dos dois: um número de antes da 0.15, que nenhum app oferecido
    //   fala.
    if (erro.OutraLinha) {
      const { servidor, mais_nova: maisNova } = erro.OutraLinha;
      if (servidor) {
        return (
          `Este servidor usa o SEELE ${servidor}.\n` +
          `Esta versão do app não conversa com ele. Para entrar, use o SEELE ${servidor}.`
        );
      }
      if (maisNova) {
        return (
          "Este servidor usa uma versão mais nova do SEELE.\n" +
          "Atualize o app para entrar nele."
        );
      }
      return (
        "Este servidor usa uma versão antiga do SEELE que nenhuma versão atual do app aceita.\n" +
        "Esta versão do app não conversa com ele, e nenhuma versão oferecida hoje conversa."
      );
    }
    // **O servidor exige MODs que esta máquina não aceitou.** ADR 0045.
    //
    // Não é uma falha: é uma pergunta, e ela tem tela (`camada-mods.js`). O
    // `catch` de `conectar` leva à pergunta toda recusa destas da tentativa
    // mais nova, e cala a de uma tentativa que outra já substituiu, que vai ao
    // `seele.log` (lote W2 da F5). Medido no lote W2, nenhum caminho de hoje
    // chega aqui. O ramo fica para o caminho que um dia chegar: sem ele, a
    // lista viraria a frase genérica do fim desta função, e «o produto sabe e
    // não conta» é o defeito que mais caro custou neste repositório.
    //
    // **A última linha diz o que esta versão faz**, e não o que faltava nela.
    // Ela dizia «A tela para ler e aceitar esta lista ainda não existe neste
    // app.», escrita antes da tela e falsa desde que ela existe. Entrar de novo
    // é uma tentativa nova, e a tentativa mais nova abre a pergunta: é o que a
    // pessoa pode fazer, e a `ajustes-v013.cjs` confere que funciona.
    //
    // Cada MOD sai com o que o ADR 0045 manda mostrar antes de qualquer byte
    // ser baixado: quem é, de onde veio, e o que alcança. A linha de `world` é
    // separada das outras de propósito — ela não é mais um alcance na lista, é
    // código de terceiro rodando na máquina de outra pessoa.
    if (erro.ModsNaoAceitos) {
      const lista = (erro.ModsNaoAceitos.mods ?? [])
        .map((mod) => {
          const linhas = [`• ${mod.id} ${mod.version}`, `  código-fonte: ${mod.repo || "não informado"}`];
          linhas.push(
            `  pode acessar: ${mod.reach && mod.reach.length ? mod.reach.join(", ") : "nada declarado"}`,
          );
          if (mod.no_servidor) {
            linhas.push(
              "  roda no computador do dono do servidor: acessa a internet, a hora e o arquivo de registro",
            );
          }
          if (mod.tema) {
            linhas.push("  pode mudar a aparência deste servidor para todos que entram");
          }
          return linhas.join("\n");
        })
        .join("\n");
      return (
        "Este servidor usa mods que você ainda não aceitou.\n" +
        lista +
        "\nPara aceitar ou recusar esta lista, entre de novo neste servidor."
      );
    }
    // **O nome público que não pode virar link**, e cada recusa com o conserto
    // dentro. «Inválido» não diz o que fazer, e este campo é digitado à mão por
    // alguém que acabou de configurar um DNS: a chance de errar por um detalhe
    // é alta, e o detalhe é sempre um só.
    // As recusas do catálogo que carregam detalhe dentro.
    // A de um MOD que o catálogo entregou certo e esta máquina não instalou
    // (pendência 58, item 9) é a recusa de instalar: nem o catálogo nem a rede.
    if (erro.NaoInstalou) {
      const dentro = erro.NaoInstalou;
      // Um MOD do catálogo não vem de pasta que alguém escolheu: a de passagem
      // já foi apagada, e «desta pasta» apontaria para lugar nenhum.
      if (dentro.ManifestoRecusado) {
        return (
          `O SEELE recusou o «mod.json» deste mod: ${RECUSAS_DE_PACOTE[dentro.ManifestoRecusado] ?? `motivo desconhecido (${dentro.ManifestoRecusado})`}.\n` +
          "Nada foi instalado."
        );
      }
      return fraseDeErro(dentro, apelido, deOnde);
    }
    if (erro.NaoRespondeu) {
      return (
        "O catálogo de mods não respondeu.\n" +
        "Pode ser a sua rede, ou o catálogo de mods fora do ar. Tente de novo mais tarde."
      );
    }
    if (erro.NaoEUmCatalogo) {
      return (
        "O catálogo de mods chegou num formato que este SEELE não lê.\n" +
        "A assinatura confere, então ele veio mesmo do SEELE, mas este SEELE não sabe ler o conteúdo. " +
        "Avise quem publica."
      );
    }
    if (erro.MaisNovoQueEsteBuild) {
      return (
        "Esta versão do SEELE é antiga demais para o catálogo de mods.\n" +
        "Nada de errado com o catálogo: atualize o SEELE em Configurações."
      );
    }
    if (erro.NaoAplicou) {
      // O pacote novo está no disco; o que não mudou foi o que o servidor
      // exige. Dizer as duas coisas, porque o próximo passo depende de saber
      // qual delas ficou para trás.
      return (
        "A versão nova foi baixada, mas o servidor ainda usa a anterior.\n" +
        "Desative e ative o mod para aplicá-la."
      );
    }
    if (erro.NaoEstaNoCatalogo) {
      return `«${erro.NaoEstaNoCatalogo}» não está no catálogo de mods.`;
    }
    if (erro.ConteudoDivergente) {
      return (
        "Os arquivos baixados não conferem com o catálogo.\n" +
        "Quase sempre é um download que veio pela metade — tente de novo.\n" +
        `esperado: ${erro.ConteudoDivergente.esperado}\n` +
        `obtido:   ${erro.ConteudoDivergente.obtido}`
      );
    }
    // **A revogação não é falha de rede: é um aviso de segurança.** Ela diz o
    // defeito e, quando há, onde ele foi consertado — porque saber que não pode
    // instalar sem saber o que fazer é meia resposta.
    if (erro.Revogada) {
      const conserto = erro.Revogada.corrigido_em
        ? `\nCorrigido na ${erro.Revogada.corrigido_em}: instale aquela.`
        : "\nAinda não há versão corrigida.";
      return (
        "Esta versão foi retirada de circulação.\n" +
        `Motivo: ${MOTIVOS_DE_REVOGACAO[erro.Revogada.motivo] ?? `não informado nesta versão (${erro.Revogada.motivo})`}` +
        conserto
      );
    }
    // **Instalar um MOD de uma pasta**, as recusas que trazem detalhe — a
    // pendência 53. A do atalho é a que mais se encontra: a pasta de quem
    // desenvolve o MOD tem `node_modules/.bin/`, cheia de atalhos, e a recusa
    // está certa (um atalho publicaria como do MOD um arquivo de outro lugar do
    // disco). Ela chegava aqui como `NaoCopiei`, junto das falhas do disco, e
    // caía em «ALGO FALHOU» com o JSON cru. Agora diz qual é o atalho e o que
    // fazer. O caminho também fica no `seele.log`.
    //
    // O remédio é tirar o atalho, onde quer que ele esteja: mandar instalar
    // «sem node_modules» apontava o conserto errado para um `assets/x → ../y`.
    // `node_modules` fica como o lugar mais provável, e não como a regra.
    if (erro.TemAtalho) {
      return (
        `O mod não foi instalado porque a pasta tem um atalho: ${erro.TemAtalho}.\n` +
        "Tire o atalho e instale de novo. Num mod em desenvolvimento, os atalhos costumam estar em «node_modules»."
      );
    }
    if (erro.ManifestoRecusado) {
      return (
        `O SEELE recusou o «mod.json» desta pasta: ${RECUSAS_DE_PACOTE[erro.ManifestoRecusado] ?? `motivo desconhecido (${erro.ManifestoRecusado})`}.\n` +
        "Nada foi instalado."
      );
    }
    if (erro.NaoCopiei) {
      return (
        `O mod não foi instalado: não foi possível copiá-lo para o SEELE (${erro.NaoCopiei}).\n` +
        "Confira o espaço e as permissões do disco, e tente de novo."
      );
    }
    if (erro.NomeRecusado) {
      return NOMES_RECUSADOS[erro.NomeRecusado] ?? "Este nome não pode ser usado no link";
    }
    // `FalhaAoHospedar::SenhaRecusada`: o Rust conferiu de novo a senha que a
    // tela de preparar já tinha conferido, e a recusou. O motivo, e nunca a
    // senha: ela não vem no erro.
    if (erro.SenhaRecusada) {
      return fraseDaSenhaRecusada(erro.SenhaRecusada);
    }
    if (erro.Refused) {
      // **O apelido recusado entra na frase**, e é conserto de uma coisa cruel.
      //
      // A recusa por nome tomado é a única desta lista que a pessoa conserta
      // sozinha, e a frase mandava «escolha outro apelido» sem dizer qual foi
      // recusado. Quando o nome é o recurso automático — que ninguém digitou —,
      // ela lia uma ordem sobre um nome que nunca escolheu, e não tinha como
      // saber disso. Foi assim que um relato de campo virou meia hora de
      // «troquei o nick várias vezes e continua dando o mesmo erro».
      //
      // O servidor já manda o nome no detalhe da recusa, e ele não atravessa a
      // ponte. A casca, essa, sabe exatamente o que mandou — dizer daqui custa
      // um argumento e não um campo novo no fio.
      if (erro.Refused.reason === "NicknameTaken" && apelido) {
        return (
          `O apelido «${apelido}» já é de outra pessoa neste servidor.\n` +
          "Não é o convite nem a senha: escolha outro apelido e entre de novo."
        );
      }
      return MOTIVOS[erro.Refused.reason] ?? "O servidor recusou a entrada sem dizer o motivo.\nTente de novo; se repetir, fale com o dono do servidor.";
    }
  }
  // **O que a página do navegador não faz**, com a frase que a ponte já manda
  // (`ponte-web.js`): sem isto, a recusa com o porquê virava «ALGO FALHOU».
  if (erro && typeof erro === "object" && typeof erro.RecusaDaPonte?.frase === "string") {
    const frase = erro.RecusaDaPonte.frase;
    return `${frase.charAt(0).toUpperCase()}${frase.slice(1)}.`;
  }
  return FRASES[erro] ?? desconhecida(erro);
}

/**
 * A frase para uma falha que este arquivo não sabe nomear.
 *
 * Ela **diz o que era**, e isso não é preguiça de escrever a frase certa: é o
 * reconhecimento de que a lista acima vai ficar para trás. O Rust ganha
 * variantes de erro — três entraram só hoje — e a cada uma que chega sem frase
 * a tela escrevia "FALHA DESCONHECIDA", que é um beco sem saída para quem lê e
 * para quem conserta. Uma pessoa relatando "não consigo reconectar" não tinha o
 * que me contar além disso.
 *
 * O conteúdo é seguro de mostrar: os erros que atravessam esta ponte são enums
 * de protocolo e endereços, nunca segredo — o convite e a chave nunca viram
 * erro, viram veredito.
 */
function desconhecida(erro) {
  let detalhe;
  try {
    // **`Error` e `DOMException` primeiro, e é o caso que aparecia como `{}`.**
    //
    // `JSON.stringify` de um erro do navegador devolve o objeto vazio: `name` e
    // `message` são propriedades do protótipo, e o `stringify` só enumera as
    // próprias. Toda falha de `VideoDecoder`, de área de transferência ou de
    // mídia chegava à tela como duas chaves e nada dentro — o pior detalhe
    // possível, porque parece que o app tem a informação e não a mostra.
    //
    // Foi relatado em campo assim: «o erro de compartilhar tela trouxe {}».
    if (erro instanceof Error || (erro && typeof erro.message === "string")) {
      detalhe = [erro.name, erro.message].filter(Boolean).join(": ") || String(erro);
    } else {
      detalhe = typeof erro === "object" ? JSON.stringify(erro) : String(erro);
    }
  } catch {
    // Um objeto com ciclo. Raro, e ainda assim melhor dizer o tipo que nada.
    detalhe = Object.prototype.toString.call(erro);
  }
  // Sem a palavra «linha» aqui: neste produto ela é o canal de texto, e o
  // guarda do ADR 0033 reprova o uso coloquial — com razão, porque quem lê
  // aprendeu o outro sentido na tela ao lado.
  return `Algo deu errado, e o SEELE não sabe dizer o quê.\nTente de novo. Se repetir e for relatar, copie o texto abaixo:\n${detalhe}`;
}

/**
 * A frase de um campo que passa do teto do fio (pendência 58, item 55).
 *
 * Diz o teto e o que fazer, e diz quantos bytes o texto tem: o teto é em
 * **bytes**, e quem escreve conta letras. Vinte letras `á` são 40 bytes, e sem
 * o número quem lê conta vinte, acha que cabe em 32, e não entende a recusa.
 * A segunda linha é a explicação que falta a essa conta.
 */
function fraseDoTeto(teto, bytes) {
  return (
    `Longo demais: encurte.\n` +
    `Cabem ${teto} letras sem acento; uma letra acentuada conta como duas, e um ideograma, como três. Este texto conta como ${bytes}.`
  );
}

/**
 * Enum → frase. A fronteira erro→texto do produto fica aqui, e é por isso que
 * nenhuma mensagem para gente é escrita em Rust.
 */
const FRASES = {
    NotConnected: "Você não está conectado agora.",
    AlreadyConnected: "Você já está conectado.",
    UnresolvableHost: "Endereço não encontrado.\nConfira o link ou o endereço que você recebeu.",
    Unreachable:
        "O servidor não respondeu.\n" +
        "Ele pode estar desligado, ou o endereço está errado. Confira o link; se continuar, fale com o dono do servidor.",
    // **Duas frases onde havia uma.**
    //
    // As duas falhas usavam esta, e ela descreve bem só a primeira: um servidor
    // que recebeu o pedido e demorou a responder. A segunda — os pacotes saírem
    // e nada voltar — não é sincronização nenhuma, e chamá-la assim mandou quem
    // leu conferir protocolo, versão e servidor. Perguntado assim: «o Mac só dá
    // tempo esgotado na sincronização. Como isso, se os PCs estão na mesma LAN e
    // na mesma versão?» — e as duas coisas estavam certas.
    //
    // A segunda linha diz onde olhar, porque a causa quase sempre é a mesma: no
    // Windows, quem hospeda precisa da regra de firewall, e ela nasce
    // desmarcada no instalador.
    HandshakeTimeout:
        "O servidor recebeu o pedido, mas demorou demais para responder.\n" +
        "Tente de novo; se repetir, avise o dono do servidor.",
    // **Dois sistemas numa frase só**, pela mesma razão que a recusa de gravar
    // tela nomeia os dois: eles negam coisas diferentes, e quem lê está num
    // deles. Antes esta linha nomeava só o firewall de quem hospeda, e mandava
    // consertar a máquina certa metade das vezes — no macOS o silêncio no
    // caminho da LAN é desta máquina, que recusa calada o que sai daqui para a
    // própria casa até alguém dizer que sim nos Ajustes.
    SemResposta:
        "O servidor não respondeu.\n" +
        "Confira o link e as permissões de rede; o dono do servidor confere se ele está ligado e se a porta dele está liberada no roteador.",

    // **O impostor que repete o certificado do servidor**, e que chegava aqui
    // como versão incompatível: a frase mandava atualizar o SEELE nas duas
    // máquinas. O certificado é público; a chave que o assina, não, e o TLS a
    // cobrou antes do `Hello`. Por isso a segunda linha diz o que não saiu,
    // com o escopo «a ele» da recusa pela impressão (ver `InviteMismatch`, em
    // `fraseDeErro`).
    // Quem liga desistiu antes de entrar (tarefa 16 da F7). A casca sabe que
    // foi ela quem cancelou; a frase existe para nunca sair o nome cru.
    Cancelada: "Você cancelou a ligação",
    ChaveNaoProvada:
        "Não foi possível confirmar a identidade do servidor.\n" +
        "Pode ser alguém se passando por ele, e sua senha não chegou a ele. " +
        "Confirme o link com o dono do servidor por outro meio.",
    IdentityUnavailable:
        "O SEELE não conseguiu acessar a sua identidade neste computador.\n" +
        "Tente de novo; se repetir, o motivo fica anotado no arquivo seele.log.",
    NoAudioDevice:
        "Nenhum microfone ou saída de som funcionando.\n" +
        "Ligue um fone ou uma caixa de som e tente de novo.",
    UnknownPerson: "Esta pessoa não está mais no servidor",
    UnknownChannel: "Este canal não existe mais no servidor",
    LinkLost: "A conexão com o servidor caiu.\nConfira a sua internet e tente de novo.",
    UnknownMessage: "Esta mensagem não existe mais no servidor",
    MensagemVazia: "A mensagem está vazia\nEscreva alguma coisa, ou apague a mensagem.",
    // As duas falhas com campo da mesa de texto da 1.0 (`fraseDeErro` as lê
    // pelo nome). Sem o número do teto (0.19, pedido do dono), como o aviso
    // do campo de escrever; e sem o número do protocolo, que não é palavra de
    // quem usa: o que a pessoa pode fazer é pedir a atualização a quem hospeda.
    MensagemGrandeDemais: "A mensagem passou do tamanho máximo\nCorte o texto e salve de novo.",
    ServidorAntigo:
        "Este servidor é de uma versão antiga e ainda não faz isso\n" +
        "Editar mensagem e desbanir chegam quando o dono do servidor atualizar o SEELE.",

    // **As falhas que chegavam à tela com o nome cru** (revisão de 09/11/2026):
    // variantes unitárias de `ConnectionError` sem entrada aqui. O guarda
    // `toda_falha_unitaria_da_conexao_tem_frase` lê o enum e cobra cada uma.
    //
    // O ponto de encontro levou o chamado e quem hospeda atendeu; o que não
    // abriu foi o caminho direto entre as duas redes. A frase não manda
    // insistir, porque insistir não muda um NAT, e diz as duas coisas que
    // mudam: outra rede deste lado, ou a porta aberta do lado de quem hospeda.
    NatNaoAbriu:
        "Uma das redes bloqueou a conexão com o servidor.\n" +
        "Tente por outra rede (ex.: dados do celular), ou peça ao dono do servidor para liberar a porta do SEELE no roteador.",
    LinhaLegada:
        "Este servidor usa o SEELE 1.0\n" +
        "Esta versão não conversa com ele. Abra o Servidor 1.0 pela tela de versões do SEELE para entrar.",
    // Diferentes de `NoAudioDevice`: a máquina tem dispositivo, o que sumiu foi
    // o escolhido, e há uma lista para escolher de novo.
    CaptureDeviceGone:
        "O microfone escolhido foi desconectado\n" +
        "Escolha outro em Configurações.",
    PlaybackDeviceGone:
        "A saída de som escolhida foi desconectada\n" +
        "Escolha outra em Configurações.",
    // A mesma frase de `fraseDeIcone` (tela-server.js), para os caminhos que
    // não passam por ela.
    IconNotAPicture:
        "Este arquivo não pode ser usado como imagem.\n" +
        "PNG, JPEG, WebP e GIF servem; o que o app não conseguir abrir como imagem, não.",

    // A recusa de quem apertou COMPARTILHAR com outra pessoa já transmitindo.
    // **Não** é permissão que falta, e a segunda linha é o que separa as duas:
    // esta pessoa pode compartilhar, só não agora — mandá-la procurar um papel
    // que ela já tem seria mandá-la procurar o que não existe.
    ScreenShareTaken:
      "Outra pessoa já compartilha a tela nesta sala.\n" +
      "Cabe uma por vez: dá para começar assim que a pessoa parar.",

    // A metade que captura a tela ainda não está neste executável, e a frase
    // não manda tentar de novo por isso: não há nada que quem lê possa fazer
    // para mudar a resposta. Dizer que não é a conexão nem permissão é o que
    // impede a caça ao defeito que não existe — foi o que a frase de
    // `NadaPublicado` aprendeu, dois recursos atrás.
    // As três da câmera (protocolo 13). Quem codifica a câmera é esta janela,
    // e as três chegam a ela pelo `quadro_da_camera` ou pelo `compartilhar_camera`.
    CameraNotLive: "A sala parou de receber a sua câmera.\nLigue a câmera de novo.",
    CameraQueueFull:
      "Sua internet está lenta para a câmera.\n" +
      "Parte da imagem ficou para trás; ela se refaz sozinha em instantes.",
    CameraBadSize: "O SEELE não consegue transmitir a imagem desta câmera.\nEscolha outra câmera no sistema e ligue de novo.",
    // Servidor cego (ADR 0076): o envio, a edição, o anexo ou o convite sem a
    // chave do grupo. A página usa o mesmo nome. O resto mora em `FRASES_DO_CEGO`.
    AindaSemAChave:
      "Ainda sem a chave do grupo.\n" +
      "Assim que alguém do grupo estiver conectado, a chave chega e dá para mandar.",

    ScreenShareUnavailable:
      "Não foi possível compartilhar a tela.\n" +
      "Confira se o SEELE tem permissão para gravar a tela, nos ajustes do sistema, e escolha de novo a tela ou janela.",

    // As saídas de quem teve a gravação de tela negada pelo macOS
    // (`gravacao_de_tela.rs`, `FalhaNaGravacaoDeTela`). Cada uma diz o caminho
    // à mão: o botão que falhou era a saída, e uma saída que falha calada é o
    // mesmo beco de antes.
    SoNoMacos:
      "Esta opção existe só no macOS.\n" +
      "Neste sistema o SEELE não tem essa página dos ajustes para abrir nem essa permissão para redefinir.",
    AjustesNaoAbriram:
      "Os Ajustes do Sistema não abriram.\n" +
      "Abra à mão: Ajustes do Sistema › Privacidade e Segurança › Gravação do Áudio do Sistema e da Tela.",
    PermissaoNaoRedefinida:
      "O macOS não redefiniu a permissão.\n" +
      "Faça à mão, pelos passos acima: tire o SEELE da lista com o «−», ponha de novo com o «+» e reabra o SEELE.",

    // O arquivo veio e não ficou. É a única das três em que tentar de novo
    // resolve às vezes, e por isso é a única que manda tentar — e, quando não
    // resolver, a frase já diz onde olhar em vez de deixar a pessoa procurando.
    ScreenModuleRefused:
      "O componente de vídeo não foi instalado.\n" +
      "Tente de novo; se repetir, confira se há espaço no disco e se o SEELE pode gravar na pasta de dados dele.",

    // Separada da de cima porque elas mandam a pessoa fazer coisas diferentes,
    // e enquanto foram uma só quem lia parava de tentar: a de cima diz que o
    // recurso não existe, e esta diz que falta um arquivo.
    //
    // O módulo do OpenH264 não vem no pacote por licença — a cobertura de
    // patente do Cisco acompanha o binário que o Cisco entrega. A frase diz o
    // tamanho porque um megabyte é uma decisão fácil de tomar, e «baixar algo
    // da internet» sem número é uma difícil.
    ScreenModuleMissing:
      "Para compartilhar a tela, falta um componente de vídeo.\n" +
      "Baixe o componente de vídeo da Cisco: cerca de 1 MB, uma vez só.",

    // Por que um texto colado não é um convite. O Rust devolve o nome da
    // falha; a frase é daqui, como todas as outras.
    DominioDescontinuado: "Este link não funciona mais. Peça um link novo.",
    EsquemaDesconhecido: "Isto não é um link do SEELE.\nCopie o link inteiro da mensagem que você recebeu.",
    // As variantes de um link que chegou estragado dizem a mesma coisa a quem
    // lê: ninguém distingue o endereço, a impressão, o convite ou a sala de
    // dentro do link, e o remédio é o mesmo.
    SemEndereco:
      "O link está incompleto ou foi alterado.\nCopie-o de novo, inteiro, da mensagem original; se continuar assim, peça outro.",
    EnderecoInvalido:
      "O link está incompleto ou foi alterado.\nCopie-o de novo, inteiro, da mensagem original; se continuar assim, peça outro.",
    // Frase própria, e não o `EnderecoInvalido` acima, porque esta falha tem
    // conserto na mão de quem lê: falta pontuação, não falta endereço. Mandar
    // procurar um caractere errado seria mandar procurar o que não existe.
    EnderecoIpv6SemColchetes:
      "Este endereço IPv6 precisa de colchetes.\nEle vai assim: seele://[2001:db8::1]:8383",
    // Degrau 4 do ADR 0022: o `enc` do link veio pela metade. Frase própria e
    // não `EnderecoInvalido` porque o que falta é outra coisa, e porque o resto
    // do link continua bom — o que se perde é o furo de NAT, não o servidor.
    BilheteInvalido:
      "O link chegou incompleto.\n" +
      "Na mesma rede ainda dá para entrar por ele; de fora, peça o link inteiro de novo.",
    ImpressaoDigitalInvalida:
      "O link está incompleto ou foi alterado.\nCopie-o de novo, inteiro, da mensagem original; se continuar assim, peça outro.",
    TokenInvalido:
      "O link está incompleto ou foi alterado.\nCopie-o de novo, inteiro, da mensagem original; se continuar assim, peça outro.",
    VoiceRoomInvalido:
      "O link está incompleto ou foi alterado.\nCopie-o de novo, inteiro, da mensagem original; se continuar assim, peça outro.",

    // Hospedar aqui dentro.
    JaHospedando: "Esta janela já hospeda um servidor",
    PortaOcupada:
      "Outro programa já usa a porta 8383.\nQuase sempre é outro SEELE aberto — feche o outro e tente de novo.",
    NaoSubiu: "O servidor não ligou neste computador.\nTente de novo.",
    // A senha de um servidor novo chegou a um servidor que já tinha a porta
    // dele (uma senha, ou a portaria decidida): o Rust recusa e não muda nada.
    PortaJaEscolhida:
      "A senha nova não foi salva porque o servidor já tem uma regra de entrada.\n" +
      "Nada ligou. Hospede-o pela lista e troque a senha em Configurações › Entrada.",
    // ADR 0046: a lista de revogação que chegou não abriu, ou é mais velha que
    // a guardada nesta máquina — a forma de alguém esconder uma revogação é
    // servir uma lista antiga. O ato para em vez de seguir calado. A outra
    // recusa, a da versão revogada, traz o defeito e o conserto e é montada em
    // `fraseDeErro`, que é onde as recusas com campos são lidas.
    ListaDeRevogacaoRecusada:
      "Não foi possível verificar se esta versão do SEELE é segura.\n" +
      "A lista de segurança que chegou não abriu, ou é mais antiga que a que este computador já viu. Tente de novo mais tarde.",

    // O catálogo de MODs — ADR 0045.
    //
    // `AssinaturaRecusada` é a única desta lista em que a frase manda **parar**.
    // As outras convidam a tentar de novo, e esta não pode: um catálogo que não
    // passa na assinatura é um catálogo adulterado ou um endereço sequestrado,
    // e insistir é exatamente o comportamento que o atacante quer.
    AssinaturaDoCatalogoRecusada:
      "O catálogo de mods não é oficial e foi recusado.\n" +
      "A assinatura não é a que este SEELE espera. Não tente de novo: " +
      "avise quem publica.",

    // As saídas de quem hospeda com um MOD de API antiga, com o servidor parado
    // (`FalhaAoResolverModAntigo`, em `mods.rs`; tarefa 13 do plano da F3,
    // Step 5b). As que trazem o motivo são montadas em `fraseDeErro`.
    ServidorNoAr:
      "Pare de hospedar antes.\n" +
      "Com um servidor no ar nesta janela, o SEELE não atualiza nem desativa mod de servidor guardado.",
    ServidorDesconhecido:
      "Este servidor não está salvo neste computador.\nNada foi mudado.",
    NaoEDeApiAntiga:
      "Este mod não impede mais a hospedagem.\nNada foi mudado: tente hospedar de novo.",
    // Um MOD incorporado ao produto (0.19) não se atualiza nem se desliga por
    // aqui: a saída dele é seguir sem ele, e a subida traz os dados.
    IncorporadoAoProduto:
      "Este mod agora faz parte do SEELE.\nNão há versão dele para atualizar: hospede sem ele, e os dados dele serão trazidos.",
    NaoEIncorporado:
      "Este mod não faz parte do SEELE.\nNada foi mudado: atualize ou desative o mod.",

    // Instalar um MOD de uma pasta (`FalhaAoInstalarMod`, em `mods.rs`). A
    // única recusa sem campo; as outras três, que trazem o motivo ou o caminho,
    // são montadas em `fraseDeErro`. O engano mais provável de todos é apontar
    // para a pasta que **contém** o MOD, e a frase diz isso.
    SemManifesto:
      "Esta pasta não tem «mod.json».\nEscolha a pasta do mod, e não a pasta que a contém.",

    // A portaria — ADR 0030. As duas falam de uma porta que não existe daqui.
    //
    // `NaoEstaHospedando` não é engano de quem apertou: os comandos da portaria
    // mexem no servidor **desta** máquina, e quem está no servidor de outra pessoa não
    // tem porta nenhuma para mexer. A frase diz isso em vez de deixar a pessoa
    // procurando o que fez de errado.
    NaoEstaHospedando:
      "Nenhum servidor está sendo hospedado nesta janela.",
    BancoNaoRespondeu: "O servidor deste computador não respondeu",

    // Até onde o convite chega — a escada do ADR 0022. Vai junto do link, e não
    // numa tela de diagnóstico, porque é aí que a informação vale: um link que
    // só funciona na rede de casa e um link que funciona pela internet são o
    // **mesmo texto**. Sem estas frases o anfitrião manda o primeiro achando
    // que mandou o segundo, e quem descobre é o amigo, como "não conecta".
    //
    // Nenhuma promete alcance. Mesmo com a porta aberta o firewall do outro
    // lado pode recusar, e "deve funcionar" é o que dá para prometer.
    //
    // Uma frase, e uma segunda só quando ela muda o que a pessoa faz. Que o
    // link leva também o endereço da rede de casa era verdade em três destas
    // quatro e não fazia ninguém agir: quem está perto entra do mesmo jeito,
    // sem ler nada. Foi para `docs/alcance-pela-internet.md`, com o resto do
    // que estas frases carregavam — as marcas de VPN, o NAT simétrico, o
    // Tailscale.
    // Degrau 1 com endereço próprio: VPS, IP fixo, porta já encaminhada à mão.
    // O único degrau em que nada foi pedido a ninguém — nem ao roteador, nem a
    // um ponto de encontro —, e por isso o único sem ressalva nenhuma na
    // segunda linha. Nasceu de um defeito: antes dele uma VPS lia «ESTE LINK SÓ
    // FUNCIONA NA SUA REDE», que manda encaminhar a porta num roteador que não
    // existe, embaixo de um link que alcança o mundo inteiro.
    EnderecoDireto:
      "Este link deve funcionar de qualquer rede: este computador tem endereço próprio na internet.",
    PortaNoRoteador:
      "Este link deve funcionar de qualquer rede: o roteador liberou a porta para o SEELE.",
    // Degrau 4, o que faz «manda o link e funciona» valer numa casa com CGNAT
    // ou com o UPnP desligado. «Deve funcionar» como as outras: com NAT
    // simétrico dos dois lados o furo não abre, e o ADR 0022 deixou
    // retransmissão fora de escopo por decisão.
    //
    // A **única** da escada com um terceiro no meio. Um produto que se vende como
    // «sem serviço no meio» ganhou um serviço no meio, opcional, e o que ele
    // aprende é dito aqui — na tela em que o link aparece — porque a alternativa
    // é a pessoa descobrir depois.
    //
    // Este comentário dizia «a única que ainda gasta duas linhas cheias» e que
    // «isto não encolhe mais». Encolheu, em 2026-08-20, junto com as segundas
    // linhas do resto da escada. O que **não** encolheu é a divulgação: o guarda
    // `the_nat_punching_rung_names_its_cost_where_the_cost_is_paid` continua
    // cobrando que a frase diga o que o ponto de encontro aprende, e passou a
    // cobrar que ela não mande ninguém ler documentação para saber disso.
    // A segunda linha entrou no lugar de «você pode apontar para outro», e a
    // troca é deliberada: o guarda de tamanho aceita duas frases, e das três
    // que cabiam esta é a que muda o que a pessoa **faz hoje**. Apontar para
    // outro ponto de encontro é escolha de quem opera, e está em
    // `docs/ponto-de-encontro.md`.
    //
    // O que ela diz custou uma tarde de teste de campo: o endereço deste link
    // não é um endereço, é um buraco no roteador que existe enquanto este app
    // estiver aberto. Fechou e abriu, o buraco é outro, e todo link já mandado
    // aponta para o vazio — sem ninguém ser avisado. Três amigos bateram numa
    // porta morta enquanto o servidor estava no ar ao lado.
    FuroDeNat:
      "Deve funcionar fora da sua rede, pelo serviço de encontro.\n" +
      "Ele sabe quem se conectou, nunca o que foi dito; dá para apontar para outro. " +
      "Vale com o SEELE aberto; fechou, crie outro.",
    // Enquanto a pendência 26 estiver aberta, esta é a única frase da escada
    // que anunciava alcance sem ter alcance. A medição de 2026-08-24 mostrou o
    // firewall do roteador barrando a entrada, e o anfitrião não tem como saber
    // daqui — então a frase diz o que se sabe, e não o que se esperava.
    Ipv6Direto:
      "Este link pode não funcionar fora da sua rede.\n" +
      "Muitos roteadores bloqueiam a entrada. Teste com alguém antes de contar com ele.",
    // O degrau que nasceu de um defeito de campo: um Windows com Cloudflare
    // WARP tinha IPv6 global — do túnel —, e a escada declarava «alcança de
    // qualquer lugar» embaixo de um link que não aceita entrada nenhuma. Frase
    // própria porque a causa é diferente das outras três — é a VPN, e não o
    // roteador —, e é a única coisa que este degrau sabe e o `SoRedeLocal` não.
    // A frase dizia também o que fazer («desligue a VPN»); essa metade saiu em
    // 2026-08-20, com as segundas linhas de toda a escada.
    RedeLocalOuVpn:
      "Este link só funciona para quem está no mesmo Wi-Fi ou na mesma VPN que você.",
    SoRedeLocal:
      "Este link só funciona no mesmo Wi-Fi que você: quem está fora dela não entra.",
    // O servidor escutando só em 127.0.0.1 (o modo local da build de teste,
    // E9): nem a sua rede alcança — só esta máquina. Dizer «na sua rede» seria
    // prometer o que o endereço não entrega (achado do Codex no app nativo).
    SoEstaMaquina:
      "Este link só funciona neste computador: o servidor só aceita conexões deste próprio computador, e ninguém de outro aparelho entra.",

    // Escolher microfone **ou saída de som**, no Terminal Server. Duas frases e
    // não uma porque pedem coisas diferentes de quem lê: a primeira não tem
    // conserto na tela, e a segunda tem — a lista está logo acima, e o que
    // falhou pode ser trocado por outro sem sair daqui.
    NaoGravei: "O ajuste não foi salvo neste computador",
    // **Ela deixou de falar só de microfone, e deixou de falar só de sumiço.**
    //
    // O mesmo desfecho cobre a saída de som, e cobre um segundo caso que antes
    // não dizia nada: a troca voltar sem erro e o dispositivo aberto continuar
    // sendo o de antes. Era assim que ela aparecia em campo — «mostra EM USO num
    // e ESCOLHIDO no que eu escolhi, mas não muda» —, e um produto que grava a
    // ordem e não a cumpre, calado, é pior que um que recusa.
    //
    // Sem nomear a causa, porque desta tela não dá para distinguir: um
    // dispositivo desligado no meio do clique e um que o sistema não entrega
    // terminam no mesmo lugar. O que a frase precisa dar é o próximo passo, e
    // ele é o mesmo nos dois.
    DispositivoSumiu:
      "Não foi possível trocar para esse aparelho de som.\n" +
      "Ele pode ter sido desligado, ou estar preso a outro programa. " +
      "O de antes continua valendo; escolha outro na lista acima.",

    // ---- atualizar (ADR 0026) ----
    //
    // Seis variantes e seis frases, e a divisão não é zelo: elas pedem coisas
    // diferentes de quem está na frente da tela. Duas delas mandam **não**
    // tentar de novo — uma porque não há o que tentar neste executável, outra
    // porque tentar de novo é justamente o que não se faz com um pacote que
    // chegou assinado por outra pessoa. Escrever «não deu» nas seis mandaria
    // todo mundo apertar o botão de novo, inclusive nesses dois casos.
    //
    // Uma só ainda diz que **esta máquina continua como estava**: a que falha
    // depois de mexer em arquivo instalado. Nas outras seis nada chegou a ser
    // instalado, e dizê-lo era tranquilizar sobre um susto que a própria frase
    // inventava. Por que o pacote é conferido inteiro antes de qualquer arquivo
    // ser tocado: `docs/assinatura-e-atualizacao.md`.
    NaoConfigurado:
      "Esta instalação do SEELE não se atualiza sozinha.\n" +
      "Não adianta tentar de novo: baixe a versão nova em get.seele.sh.",
    NaoAlcancei:
      "Não foi possível procurar atualizações.\n" +
      "Confira a sua internet e tente de novo daqui a pouco.",
    // Separada da de cima, e a diferença é tudo para quem lê: ali a rede
    // falhou e tentar de novo faz sentido; aqui a rede funcionou e a resposta
    // foi «não há nada publicado». Mandar conferir a conexão seria mandar
    // procurar defeito onde não há — e foi assim que este caso apareceu, com o
    // botão dizendo que a página não respondeu sobre uma página que respondeu.
    NadaPublicado:
      "Ainda não há versão publicada para baixar.\n" +
      "Não é a sua conexão, e não adianta tentar de novo: este app é o mais recente que existe.",
    SemPacoteParaEsteSistema:
      "Há versão nova, mas ela não está disponível para o sistema ou processador deste computador.",
    AssinaturaRecusada:
      "A atualização foi descartada porque não passou na verificação de segurança.\n" +
      "Não tente de novo: baixe o SEELE direto em get.seele.sh.",
    NaoInstalei:
      "A atualização não foi instalada e o SEELE continua na versão de antes.\n" +
      "Feche qualquer outro SEELE aberto e tente de novo.",
    NadaEscolhido:
      "Nenhuma versão nova foi escolhida.\n" + "Procure de novo antes de instalar.",
    // Spec 0.16, D-linha-1: esta versão foi aberta pelo launcher de outra
    // versão do servidor, e o atualizador dela trocaria o app guardado lá. Sem
    // «linha» na frase: o ADR 0033 tirou a palavra da tela.
    AbertaPeloLancador:
      "Esta versão foi aberta por outro SEELE, que cuida das atualizações dela.\n" +
      "Quem a atualiza é ele: não há nada a fazer aqui.",
    // E4 da 0.17: instalar uma versão que muda a versão do servidor exige o sim
    // do aviso, com a versão dita. Sem ele o Rust recusa antes de baixar.
    TravessiaNaoConfirmada:
      "A atualização não foi feita porque muda a versão do servidor e o aviso não foi confirmado.\n" +
      "Nada foi baixado. Aperte «Instalar» de novo e leia o aviso antes de prosseguir.",
    // **O nome de um servidor** (`seele://serginho`, emenda de 03/12/2026 ao
    // ADR 0069), pelo `resolver_nome`: cada motivo diz o que fazer, e todos
    // lembram que o convite com o código continua abrindo.
    NomeNaoAchado:
      "Não encontramos esse nome.\n" +
      "Confira com quem te mandou, ou peça o convite com o código do servidor.",
    NomeSemServico:
      "Não deu para achar o nome agora.\n" +
      "O serviço de nomes do SEELE não respondeu. Tente de novo daqui a pouco, ou peça o convite com o código do servidor.",
    NomeLimite:
      "Muitas buscas de nome em pouco tempo.\n" +
      "Espere um minuto e tente de novo.",
    NomeNaoConfere:
      "Não foi possível confirmar esse nome.\n" +
      "A resposta não veio do serviço do SEELE, e o SEELE não a usou. Peça o convite com o código a quem te mandou.",
    NomeSemChave:
      "Esta versão do SEELE ainda não abre nomes.\n" +
      "Peça o convite com o código do servidor a quem te mandou.",
    NomeInvalido:
      "Esse nome não abre.\n" +
      "Peça o convite com o código do servidor a quem te mandou.",
    NomeSemResolver:
      "Esse nome não abre.\n" +
      "Peça o convite com o código do servidor a quem te mandou.",
};

// As frases da 0.17 do ui-ux moram DEPOIS de `const FRASES`: o guarda
// `os_pacotes_que_nao_voltam_nao_se_chamam_sincronizacao` lê o primeiro
// `const FRASES` do arquivo.

/**
 * **Por que a conversa direta acabou sem ninguém desligar** (a conversa pelo
 * código ou pelo link, na página: `pessoal-web-entrada.js`).
 *
 * O SEELE não tem servidor no meio da conversa (ADR 0063: «o que o direto não
 * alcança fica sem caminho, e isso é dito»). Até a 1.1.0 não era
 * dito: medido na página publicada em 13/11/2026, com um dos dois navegadores
 * sem UDP, eram 30 s de «Conectando…» e depois só «Conversa encerrada», nos
 * dois lados. A página já tinha na mão a etapa em que parou e quantos
 * candidatos cada lado juntou, e é isso que escolhe a frase: quem não juntou
 * nenhum é quem está atrás da rede que bloqueia.
 */
const FRASES_DA_CONVERSA_DIRETA = Object.freeze({
  semCaminhoDaqui:
    "Não foi possível conectar. Este navegador não achou por onde abrir uma conexão direta: a rede daqui bloqueia " +
    "(acontece com VPN, rede de empresa e extensão de privacidade). Tente por outra rede.",
  semCaminhoDeLa: (nome) =>
    `Não foi possível conectar. ${nome || "A outra pessoa"} não achou por onde abrir uma conexão direta: a rede de lá bloqueia ` +
    "(acontece com VPN, rede de empresa e extensão de privacidade). Peça para tentar por outra rede.",
  semCaminho:
    "Não foi possível conectar. As redes de vocês dois não deixam passar uma conexão direta entre elas, o que é comum em rede de celular e de empresa. " +
    "O SEELE não passa a conversa por um servidor no meio: tente com um dos dois em outra rede.",
  semCombinar: "Não foi possível conectar. A ligação foi atendida, mas a conexão não ficou pronta a tempo. Ligue de novo.",
  caiu: "A conexão caiu e não voltou. Ligue de novo.",
});

/**
 * O servidor que esta máquina hospeda, visto da entrada (`camada-hospedagem.js`).
 * O HOSPEDAR AQUI muda de rótulo com ele no ar: o clique leva a ele, e nunca
 * hospeda um segundo (revisão do Codex).
 */
const FRASES_DA_HOSPEDAGEM = Object.freeze({
  hospedarAqui: "Hospedar aqui",
  verOHospedado: "Ver o servidor hospedado",
  continuaHospedando: (nome) =>
    `Você continua hospedando ${nome}: ele está no ar neste computador, e quem está nele continua lá.`,
  // **A tela de quem acabou de apertar HOSPEDAR** (`camada-hospedando.js`). Dois
  // passos, e só os dois que esta janela vê acontecer: o `hospedar` do Rust
  // (cópia, MODs, servidor e a porta do roteador, numa chamada só, sem
  // andamento por dentro) e a entrada nele, com as etapas do `connect`. Nenhum
  // passo é marcado feito sem a resposta que o fecha.
  carregando: Object.freeze({
    rotulo: "Hospedar neste computador",
    titulo: Object.freeze({
      subindo: "Pondo o servidor no ar",
      entrando: "Entrando no seu servidor",
      naoSubiu: "O servidor não entrou no ar",
      naoEntrou: "O servidor está no ar, mas a entrada parou",
    }),
    subir: "Pôr o servidor no ar",
    subirAndando: "Confere os dados, liga o servidor e pede uma porta ao roteador. Leva alguns segundos.",
    subirFeito: "No ar.",
    entrar: "Entrar nele",
    entrarAntes: "Começa quando o servidor estiver no ar.",
    entrarAndando: "Conectando a este computador.",
    nota: "Não precisa apertar nada: esta tela some quando você estiver dentro.",
    // Medido depois da falha (`meu_servidor`), e não suposto.
    nadaNoAr: "Nada ficou no ar. Corrija o que a frase acima diz e hospede de novo.",
    ficouNoAr: "O servidor ficou no ar neste computador. Na tela inicial, «Voltar ao meu servidor» entra nele.",
    fechar: "Fechar",
  }),
});

/**
 * **Quem pode entrar num servidor novo**, escolhido na tela de preparar, antes
 * de ele subir (`tela-boot.js`; pedido do dono, 13/11/2026).
 *
 * Cada linha diz o que o servidor faz de verdade (`admissao.rs` e
 * `portaria.rs`, no `seele-server`):
 *
 * - **com a sua aprovação** é a portaria ligada, o que HOSPEDAR sempre fez:
 *   quem chega fica pendente, quem hospeda decide uma vez por pessoa, e a
 *   decisão vale nas próximas entradas;
 * - **com senha** é a senha gravada e a portaria desligada: a senha certa entra
 *   sem pedido nenhum, e sem ela a recusa vem antes de qualquer batida.
 *
 * As recusas têm os nomes de `senha_do_servidor::SenhaRecusada`, do Rust, que
 * confere de novo o que a tela conferiu. `NaoConfere` é só daqui: os dois
 * campos não chegam ao Rust. O mínimo vem da regra que o Rust manda
 * (`regras_da_senha_do_server`), e nenhum número é escrito à mão.
 */
/**
 * **ONDE O SERVIDOR RODA**, na tela de preparar (desenho de hospedagem, nomes
 * e Premium, 03/12/2026, pedaço F). A VPS do SEELE fica à vista mesmo sem o
 * Premium, desabilitada, com o selo e uma linha que diz por quê.
 */
const FRASES_DE_ONDE_O_SERVIDOR_RODA = Object.freeze({
  notaDaqui: "O servidor fica no ar enquanto este computador estiver ligado e com o SEELE aberto.",
  seloEmBreve: "Premium · em breve",
  seloPremium: "Premium",
  notaEmBreve: "Um servidor sempre ligado, numa máquina do SEELE. Chega com o Premium.",
  notaSemConta: "Um servidor sempre ligado, numa máquina do SEELE. Entre na sua conta para usar o Premium.",
  notaSemCota: "Um servidor sempre ligado, numa máquina do SEELE. O seu plano não inclui servidores na VPS.",
  notaPode: (n) =>
    `Sempre ligado, numa máquina do SEELE, e você entra como dono. O seu plano inclui ${n === 1 ? "1 servidor" : `${n} servidores`}.`,
  /** Com a VPS escolhida, no lugar da versão e da porta deste computador. */
  etapa: "Pedindo o servidor ao SEELE…",
  esperando: "O SEELE está ligando uma máquina para o seu servidor. Isso leva alguns minutos.",
  entrando: "O servidor está no ar. Entrando como dono…",
  recusas: Object.freeze({
    premium_em_breve: "A VPS do SEELE ainda não está disponível para a sua conta.",
    frota_desligada: "A VPS do SEELE ainda não abriu: Premium · em breve.\nHospede neste computador por enquanto.",
    sem_cota: "O seu plano já está com todos os servidores na VPS em uso.",
    sem_direito: "O seu plano não inclui servidores na VPS do SEELE.",
    credencial_invalida: "Não deu para confirmar o seu Premium.\nSaia e entre de novo na sua conta, e tente outra vez.",
    devagar: "Muitos pedidos em pouco tempo.\nEspere um minuto e tente de novo.",
    frota_sem_rede: "O SEELE não respondeu.\nConfira a sua internet e tente de novo.",
    frota_sem_endereco: "Esta versão do SEELE ainda não sabe onde pedir o servidor.",
    frota_demorou: "A máquina demorou demais para ficar pronta.\nTente de novo daqui a pouco.",
    frota_resposta: "A resposta do SEELE veio estranha, e nada foi usado.\nTente de novo daqui a pouco.",
    linha_indisponivel: "Esta versão do servidor ainda não roda na VPS do SEELE.\nEscolha outra versão e tente de novo.",
    porta_invalida: "O SEELE não aceitou a escolha de quem pode entrar.\nEscolha de novo e tente outra vez.",
    senha_invalida: "Esta senha não serve para o servidor.\nConfira a regra abaixo do campo e tente de novo.",
    senha_sem_hash: "Não deu para preparar a senha neste computador, e nada foi pedido.\nTente de novo.",
  }),
  /** Na lista de versões, com a VPS escolhida: a versão que a frota sobe. */
  versoes: Object.freeze({
    naVps: "roda na VPS do SEELE",
    foraDaVps: "ainda não roda na VPS do SEELE",
  }),
});

const FRASES_DA_PORTA_AO_HOSPEDAR = Object.freeze({
  notaDoPortao:
    "Quem chega pelo link pede para entrar e espera. Você aprova cada pessoa uma vez, e depois ela entra sozinha.",
  notaDaSenha:
    "Quem tem a senha entra direto, sem esperar a sua aprovação. Sem a senha, ninguém entra.",
  regra: (minimo) =>
    (Number.isFinite(minimo) ? `Pelo menos ${minimo} caracteres. ` : "") +
    "A senha não viaja no link: passe-a às pessoas por fora. Dá para trocá-la depois, em Configurações › Entrada.",
  // Junto dos links de copiar (`mostrarOAvisoDaSenha`, em `camada-portaria.js`),
  // só com senha: quem copia o link na hora de mandar é quem precisa ler isto.
  senhaAParte: "Este servidor tem senha. Mande a senha à parte: ela não vai no link.",
  mostrar: "Mostrar senha",
  ocultar: "Ocultar senha",
  recusas: Object.freeze({
    Vazia: () => "Digite a senha do servidor.\nPara hospedar sem senha, escolha «Com a sua aprovação».",
    ComEspacoNaPonta: () =>
      "A senha começa ou termina com espaço.\nQuem a recebe por mensagem não vê o espaço. Tire-o.",
    Curta: (minimo) =>
      "A senha é curta demais." + (Number.isFinite(minimo) ? `\nEla precisa de pelo menos ${minimo} caracteres.` : ""),
    Longa: () => "A senha é longa demais.\nEncurte-a.",
    NaoConfere: () => "As senhas digitadas são diferentes.\nDigite de novo, ou aperte «Mostrar» para conferir.",
  }),
  // O servidor não subiu, e a senha escolhida não foi gravada em lugar nenhum:
  // ele já está na lista, e a subida seguinte, por ela, não pergunta de novo.
  naoGravada:
    "A senha escolhida não foi gravada: o servidor não chegou a entrar no ar. " +
    "Hospedado de novo pela lista, ele nasce «Com a sua aprovação», e a senha se põe em Configurações › Entrada.",
});

/**
 * **O convite, na tela da portaria** (`camada-portaria.js`; ADR 0071).
 *
 * Quem cria escolhe, convite por convite, se ele **entra direto** (o «VIP»: a
 * portaria admite em nome do convite) ou **passa pelo porteiro** (como antes).
 * A nota de cada tipo diz o preço dele, porque é o que muda o que se faz com o
 * link: um link que entra direto, repassado, deixa entrar quem o receber, até
 * acabarem os usos — e por isso a lista mostra quem entrou e tem o REVOGAR.
 *
 * Os estados têm os nomes do `estado` do `ConviteNaTela`, no Rust.
 */
const FRASES_DO_CONVITE = Object.freeze({
  notaDoTipo: Object.freeze({
    direto:
      "Quem tiver o link entra sem esperar a sua aprovação, até acabarem os usos. " +
      "Se o link for repassado, quem o receber também entra.",
    porteiro: "Quem tiver o link pede para entrar e espera você aprovar, como quem chega sem convite.",
  }),
  tipo: (direto) => (direto ? "Entra direto" : "Espera a sua aprovação"),
  usos: (gastos, maximo) => `${gastos} de ${maximo} ${maximo === 1 ? "uso" : "usos"}`,
  semPrazo: "sem prazo",
  valeAte: (quando) => `vale até ${quando}`,
  venceu: (quando) => `venceu em ${quando}`,
  revogadoEm: (quando) => `desativado em ${quando}`,
  estados: Object.freeze({
    valendo: "Ativo",
    revogado: "Desativado",
    vencido: "Vencido",
    esgotado: "Usos esgotados",
  }),
  semObservacao: "convite sem observação",
  ninguemEntrou: "Ninguém entrou com ele ainda.",
  quemEntrou: "Entraram com ele:",
  semApelido: "sem apelido",
  copiar: "Copiar o link",
  copiado: "Link do convite copiado.",
  naoCopiou: (comoCopiar) => `Não deu para copiar daqui. O link foi para o campo «Convite»: ${comoCopiar}.`,
  revogar: "Desativar",
  tituloRevogar: "Desativar o convite",
  // O que a palavra não diz sozinha: que vale para todo mundo, que não volta
  // atrás, e que não tira ninguém de dentro.
  consequenciaRevogar: (observacao) =>
    `O convite ${observacao ? `«${observacao}» ` : ""}deixa de valer para qualquer pessoa, agora. ` +
    `Não dá para desfazer: para chamar alguém de novo, crie outro.\n` +
    `Quem já entrou com ele continua dentro e continua aprovado. ` +
    `Para tirar alguém, use a caixa de moderação.`,
  gerado: (direto) =>
    direto
      ? "Convite criado: quem tiver o link entra direto. O link está logo abaixo, para copiar."
      : "Convite criado: quem tiver o link espera a sua aprovação. O link está logo abaixo, para copiar.",
  // O campo do link, à vista no convite criado e em cada convite da lista.
  linkCriado: "Link do convite",
  linkDe: (observacao) => (observacao ? `Link do convite «${observacao}»` : "Link do convite"),
  usosInvalidos: "Digite quantas vezes o convite pode ser usado.\nUm número inteiro, de 1 para cima.",
  // O estado da camada COMO SE ENTRA, em palavras.
  camada: (valendo) =>
    valendo === 0
      ? "Nenhum convite valendo"
      : `${valendo} ${valendo === 1 ? "convite valendo" : "convites valendo"}`,
});

/**
 * **A senha do servidor, de quem entra**: o diálogo `#entrada-senha`
 * (`pedirASenhaNaEntrada`, em `tela-boot.js`) e a folha da entrada do celular
 * (`celular-entrada.js`). Até a 2.0.7 era uma linha vermelha com o campo
 * embaixo; o dono pediu um diálogo próprio, sem cara de erro.
 *
 * O servidor recusa igual a senha errada, o convite gasto, o vencido e a falta
 * de segredo (spec 08). O que a janela sabe é **o que ela mesma mandou**, e é
 * isso que escolhe o começo: sem segredo nenhum (o `#CÓDIGO`, o endereço, o
 * cartão), a recusa só pode ser de um servidor fechado, e a frase o afirma; com
 * um convite, não dá para saber se faltou a senha ou se o link já foi usado, e
 * a frase diz as duas coisas. Ela nunca afirma que o servidor tem senha.
 */
const FRASES_DA_SENHA_NA_ENTRADA = Object.freeze({
  semSegredo: Object.freeze({
    titulo: "Este servidor é fechado",
    texto: "Ele só deixa entrar com a senha ou com um convite. Se você tem a senha, digite aqui. Se não tem, peça ao dono do servidor um link de convite.",
  }),
  comSegredo: Object.freeze({
    titulo: "Este servidor pode pedir uma senha",
    texto: "O servidor não aceitou a entrada com este link. Ou ele pede senha, ou o link já foi usado ou venceu. Se você tem a senha, digite aqui. Se não tem, peça ao dono do servidor um link novo.",
  }),
  // Quem já entrou aqui e não tem senha guardada: a porta mudou, ou a pessoa não
  // quis guardá-la. A frase vale para os dois.
  conhecida: Object.freeze({
    titulo: "Este servidor está pedindo senha.",
    texto: "Digite a senha para entrar. Se você não a tem, peça ao dono do servidor.",
  }),
  // A guardada neste aparelho não abriu, e já foi apagada dele.
  guardada: Object.freeze({
    titulo: "A senha deste servidor mudou",
    texto: "O servidor não aceitou a senha guardada neste aparelho, e ela foi apagada daqui. Digite a nova. Se você não a tem, peça ao dono do servidor.",
  }),
  // A segunda recusa, depois da senha digitada: dentro do diálogo, sem
  // fechá-lo. Num servidor só de convites, toda senha é recusada.
  naoAceita: "A senha não foi aceita. Confira e tente de novo. Se o servidor não tem senha, peça ao dono um link de convite.",
  // Quem tem a senha é o dono do servidor, e a nota diz a quem pedir: o amigo
  // do relato de 29/11 não sabia que faltava a senha, nem com quem ela estava.
  nota: "A senha nunca vem no link: quem a tem é o dono do servidor.",
  rotulo: "Senha do servidor",
  lembrar: "Lembrar neste aparelho",
  // Só na página: o navegador pode ser de outra pessoa.
  lembrarNaPagina: "Não marque em computador de outra pessoa.",
  entrar: "Entrar",
  entrando: "Entrando…",
  cancelar: "Cancelar",
});

/**
 * **O `+` da trilha: entrar em mais um servidor sem sair deste** (desenho de
 * 01/12, «O + abre um modal»; `camada-servidores.js`). O modal fica por cima
 * da sessão, e nada fecha: a frase diz isso, porque o `+` de antes saía para a
 * tela inicial e quem o conhece pode achar que vai perder a conversa.
 *
 * As recusas não moram aqui: o modal diz as mesmas frases da tela inicial
 * (`fraseDeErro`, `ENTRADA_COLADA`, `fraseDoCodigoDoServidor`).
 */
const FRASES_DE_ENTRAR_EM_MAIS_UM = Object.freeze({
  titulo: "Entrar em mais um servidor",
  rotulo: "Cole o link ou o código do servidor. Os servidores abertos continuam abertos.",
  exemplo: "link seele:// ou código do servidor",
  entrar: "Entrar",
  cancelar: "Cancelar",
  entrando: "Entrando…",
  abriu: "Entrar em mais um servidor. Esc fecha.",
});

/**
 * A frase de uma senha de servidor recusada.
 *
 * `recusa` é o nome da recusa, quando quem recusou foi a tela (com o `minimo`
 * da regra que o Rust mandou), ou a recusa como o Rust a manda: o nome, ou
 * `{ Curta: { minimo } }`, que traz o número consigo.
 */
function fraseDaSenhaRecusada(recusa, minimo) {
  const nome = typeof recusa === "string" ? recusa : Object.keys(recusa ?? {})[0];
  const frase = FRASES_DA_PORTA_AO_HOSPEDAR.recusas[nome];
  return frase ? frase(Number(recusa?.[nome]?.minimo ?? minimo)) : "Esta senha não pode ser usada.";
}

/**
 * **A sala de espera da portaria, e a saída dela** (`tela-auth.js`,
 * `camada-sair-da-espera.js`; ADR 0030). Quem espera não está num erro: o
 * pedido é uma linha no banco de quem hospeda, durável, e sair desta tela não o
 * apaga (`portaria::pedido_pendente` perdoa a volta sem convite). A caixa diz
 * isso antes de a pessoa sair, para ela não sair achando que deu errado.
 */
const FRASES_DA_ESPERA = Object.freeze({
  // A cabeça da sala de espera, acima de tudo (decisão do dono, 31/10): só
  // falta a aprovação de quem hospeda — não é carregamento, nem erro.
  rotulo: "Sala de espera",
  titulo: "Esperando a aprovação do dono do servidor",
  naoEErro: "Não é carregamento nem erro: o seu pedido chegou ao servidor, e só falta o dono do servidor aprovar.",
  // A frase curta da folha do celular, que também confere sozinha
  // (`confereSozinho`, abaixo). O que fazer quando o dono aprovar fica na linha
  // embaixo (`FRASES_DO_CELULAR.entrada.entrarEm.aoAprovar`).
  naoEErroCelular: "Não é erro: o pedido chegou ao servidor, e o convite não foi gasto.",
  // O diálogo da espera (2.0.7): a mesma caixa diz a recusa, quando ela chega
  // enquanto se espera, e a saída muda de nome junto.
  tituloRecusada: "Sua entrada foi recusada",
  sairDaEspera: "Sair da espera",
  fecharRecusada: "Fechar",
  // A folha do celular (2.0.7) também confere sozinha, como o diálogo do desktop.
  confereSozinho: "Esta tela confere a aprovação automaticamente enquanto estiver aberta, e entra sozinha quando liberarem.",
  guardado: "Seu pedido fica guardado no servidor. Você pode voltar mais tarde ou avisar o dono do servidor por outro canal.",
  repique: (segundos) => `Tentando de novo em ${segundos} s`,
  // A caixa de sair.
  tituloSair: "Você só está esperando a aprovação",
  nadaErrado: "Nada deu errado. O pedido chegou, e o dono do servidor só ainda não decidiu.",
  // O desktop e a casca larga: a `#tela-auth` bate de novo sozinha.
  sair: "Sair não cancela o pedido: ele fica guardado no servidor, e esta tela só para de conferir.",
  fechar: "Fechar o SEELE não cancela o pedido: ele fica guardado no servidor.",
  voltar: "Para entrar depois, use o mesmo link ou endereço neste computador. Se você já tiver sido aprovado, entra sem pedir de novo.",
  // O celular: a «ENTRAR EM» não bate sozinha, e o servidor fica na lista do aparelho.
  sairCelular: "Sair não cancela o pedido: ele fica guardado no servidor, e o servidor fica na lista deste aparelho.",
  voltarCelular: "Volte por ela, ou pelo mesmo link, depois que o dono do servidor aprovar: você entra sem pedir de novo.",
  ficar: "Continuar esperando",
  sairMesmo: "Sair mesmo assim",
  fecharMesmo: "Fechar o SEELE",
});

/**
 * **O ATUALIZAR da gestão de MODs** (`camada-mods.js`, `instalarDoCatalogo`):
 * a frase sai do que aconteceu (QA-03), e sem servidor no ar ela diz o
 * estágio, e não «desligado» (P1 da 0.17, combinado com o hosting-lifecycle:
 * nenhum banco parado é tocado ao atualizar).
 */
const FRASES_DO_CATALOGO = Object.freeze({
  aplicadoAqui: (id, versao) =>
    `${id} ${versao} instalado e aplicado neste servidor. Quem estava dentro precisa entrar de novo e aceitar: a lista de mods mudou.`,
  naoLigadoAqui: (id, versao) =>
    `${id} ${versao} está neste computador. Este servidor não o tem ativado: ative quando quiser usá-lo aqui.`,
  soNestaMaquina: (id, versao) =>
    `${id} ${versao} está neste computador, e nenhum servidor mudou. Um servidor guardado que já usa este mod continua ` +
    "com a versão que tinha: hospede-o e atualize aqui com ele no ar — ou, se ele não entrar no ar por causa deste mod, " +
    "escolha «Atualizar» na tela «Preparar o servidor», que atualiza na hora de ligar.",
});

/**
 * **O túnel de jogo** (API 8, `SeeleUI.tunel`): o que a faixa das portas abertas
 * (`camada-tuneis.js`) diz de cada recusa e de cada queda. Os nomes são os do
 * Rust, em kebab-case (`nome_da_recusa_do_tunel` e `nome_da_queda`, em
 * `seele-ffi/src/types.rs`); a frase é daqui, como em toda fronteira.
 *
 * **`caminho-caiu` não acusa a rede.** É o que quem joga vê tanto quando a
 * ligação caiu quanto quando o jogo da máquina recusou a conexão (`JogoRecusou`
 * só é visto na máquina): a frase diz o que é certo nos dois casos, a conexão
 * com o jogo.
 */
const FRASES_DO_TUNEL = Object.freeze({
  recusas: Object.freeze({
    // As da casca, antes do Rust.
    "fora-de-um-clique":
      "a porta do jogo só abre com um clique seu, e o mod tentou abri-la sem ele (ou com um clique velho)",
    "so-no-app": "abrir a porta de um jogo só funciona no aplicativo",
    "tipo-desconhecido": "este mod não pediu permissão para abrir a porta de um jogo",
    "sessao-encerrada": "a conexão com o servidor caiu antes de a porta do jogo abrir",
    "falhou": "a porta do jogo não abriu, e o motivo está no seele.log",
    // As de `RecusaDeTunel`.
    "nao-existe": "nenhum computador está rodando esse jogo agora",
    "sem-permissao": "você não tem a permissão de entrar no jogo",
    "acao-nao-declarada": "o mod não declara a permissão de entrar no jogo, e ninguém poderia usar a porta do jogo",
    "mod-sem-porta": "o mod não está ativado neste servidor, ou não pediu permissão para abrir a porta do jogo",
    "nome-tomado": "outro computador já roda um jogo com esse nome neste mod",
    "maquina-saiu": "o computador do jogo saiu do servidor enquanto o pedido andava",
    "tuneis-demais": "o servidor já tem portas de jogo demais abertas",
    "canais-esgotados": "não há mais canais livres para o seu jogo neste servidor",
    "servidor-antigo": "este servidor é de uma versão que não leva jogo; peça ao dono do servidor para atualizá-lo",
    "porta-local-ocupada":
      "nenhuma das portas perto da do jogo está livre neste computador; feche o que as usa e tente de novo",
    "sem-resposta": "o servidor não respondeu a tempo",
    "fora-do-aceite": "este computador não aceitou rodar este jogo, ou a porta não é a que foi aceita",
  }),
  quedas: Object.freeze({
    "porta-ocupada": "nenhuma porta livre neste computador para o jogo ligar",
    "caminho-caiu": "a conexão com o jogo caiu",
    "jogo-recusou": "o jogo do outro computador recusou a conexão",
    "maquina-parou": "o computador parou de rodar este jogo",
    "maquina-saiu": "o computador do jogo saiu do servidor",
    "sem-permissao": "você perdeu a permissão de entrar no jogo",
    "mod-desligado": "o mod foi desativado neste servidor",
    "servidor-saiu": "a conexão com o servidor acabou",
    "fechado": "a conexão foi fechada",
    "sem-canais": "o servidor não tinha mais canais livres para o seu jogo e cortou uma conexão",
    "porta-falhou": "este computador não conseguiu aceitar a conexão do jogo na porta (o sistema pode ter chegado ao limite de arquivos abertos); feche programas e tente de novo",
    "anfitriao-saiu": "o dono do servidor saiu; quem passava por ele caiu",
  }),
  // **O fim de um túnel inteiro** (`encerrado` do último relatório). Quase todo
  // motivo diz a mesma coisa que diz como queda; `fechado` aqui é o túnel que
  // quem o abriu fechou (ou que o MOD fechou ao sair), e não uma conexão que
  // acabou como devia.
  fins: Object.freeze({
    "fechado": "a porta do jogo foi fechada, por você ou pelo mod ao sair",
    // A vista saiu da sessão (outro servidor na janela): os MODs dela saem, e
    // com eles a porta. A sessão segue viva lá; voltar a ela e jogar abre outra.
    "troca-de-vista": "a porta do jogo foi fechada porque você trocou de servidor; volte a ele e abra de novo",
  }),
  // O caminho **direto** só vale para as conexões novas: as que começaram antes
  // seguem pelo anfitrião até acabar, e a faixa não pode dizer «direto» sem
  // dizer quantas ainda passam por ele.
  aindaPeloAnfitriao: (n) =>
    n === 1 ? "1 conexão ainda pelo computador do dono do servidor" : `${n} conexões ainda pelo computador do dono do servidor`,
});

/**
 * **A máquina de jogo** (API 8, parte 3): o que a tela do aceite mostra antes de
 * este computador rodar o servidor de um jogo, a faixa das máquinas ligadas e a
 * lista de aceites com REVOGAR (`camada-maquina.js`).
 *
 * Maiúsculas só no título e nos botões, como a casca faz. `suaConta` é o aviso
 * que fica à vista sem rolar: o servidor de um jogo roda com a conta de quem
 * aceitou, e dizer isso só depois de uma rolagem seria não dizer.
 *
 * Os nomes de `paradas` e de `campos` são os do Rust (`maquina-estado.motivo` e
 * `maquina-pedido.mudou`); a frase é daqui, como em toda fronteira. O que o Rust
 * dirá e a lista não tiver aparece com o próprio nome, e o fato vai ao registro.
 */
/**
 * **Os jogos na barra de baixo** (0.19.2, `faixa-de-jogos.js`): o selo de cada
 * servidor de jogo e de cada porta aberta, na fileira da rede, no lugar das
 * faixas que tomavam o alto da sessão. O que cada palavra diz é o estado que a
 * faixa já dizia; o detalhe abre num painel acima da barra.
 */
const FRASES_DA_BARRA_DE_JOGOS = Object.freeze({
  rodando: "Em execução",
  pronto: "Pronto",
  esperando: "Esperando a aprovação do dono do servidor",
  desligado: "Desligado",
  parou: "Parado",
  sobrou: "Ficou rodando",
  aberta: "Porta aberta",
  fechada: "Porta fechada",
  recusada: "Recusada",
  painel: "Servidores de jogo",
  enderecoAqui: "para entrar deste computador",
  copiar: "Copiar",
  detalhes: (frase) => `${frase} — detalhes e ações`,
});

const FRASES_DA_MAQUINA = Object.freeze({
  titulo: (quem) => `${quem} pede para rodar um servidor de jogo neste computador`,
  // **A reserva diz que é a reserva** (API 8 parte 7): o pedido traz o papel,
  // e o resumo o amarra. Ser a reserva é guardar uma cópia do mundo e só rodar
  // o jogo se a principal sair — outra coisa que a pessoa aceita.
  tituloReserva: (quem) => `${quem} pede que este computador seja a reserva de um servidor de jogo`,
  papelReserva: "Reserva",
  comoReserva: "como reserva: este computador só roda o jogo se o computador principal sair, com uma cópia do mundo",
  // O nome só quando ele diz algo além do id (e2e de 31/10: «seele/multiplayer
  // (seele/multiplayer)»).
  mod: (nome, id) => (!nome || nome === id ? `Mod: ${id}` : `Mod: ${nome} (${id})`),
  jogo: (titulo, versao) => versao ? `jogo: ${titulo}, versão ${versao}` : `jogo: ${titulo}`,
  receita: (nome, versao) => `modelo de instalação: ${nome} ${versao}`,
  // O servidor do SEELE pelo nome; o do jogo já está na linha «jogo:», com o
  // título que o MOD deu (e2e de 31/10: «no servidor minecraft-1» era o id do
  // jogo dito como se fosse o servidor do SEELE).
  pedidoPor: (quem, servidorSeele) => `pedido por ${quem}, no servidor do SEELE «${servidorSeele}»`,
  // O nome do túnel, como o MOD o chama (revisão final, M2): um túnel de
  // cópia do mundo (`<servidor>-copia`) leva o mundo inteiro entre membros, e
  // a tela dizia só «o jogo escuta», como se fosse mais uma porta do jogo.
  porta: (nome, porta, protocolo) => `o jogo «${nome}» usa a porta ${porta} (${protocolo}); quem está no servidor chega a essa porta pelo SEELE`,
  baixar: (n, total) => `vai baixar ${n === 1 ? "1 arquivo" : `${n} arquivos`}, ${total} no total:`,
  artefato: (nome, origem, tamanho) => `· ${nome}, de ${origem}, ${tamanho}`,
  deOutrosSistemas: (n) => `${n === 1 ? "1 arquivo é" : `${n} arquivos são`} de outros sistemas, e este computador não ${n === 1 ? "o" : "os"} baixa`,
  podeBaixarDe: (origens) => `e pode baixar outros arquivos, cada um conferido pelo SEELE antes de usar (hash), de ${origens}`,
  nadaABaixar: "nada para baixar neste pedido",
  rodar: (linha) => `vai rodar: ${linha}`,
  // O passo de instalar (API 8 parte 6): o instalador do loader, uma vez, antes
  // do servidor. Os dois comandos são aceitos, e só eles.
  instalar: (linha) => `antes, para instalar, vai rodar: ${linha}`,
  comandosDeOutrosSistemas: (n) =>
    n === 1 ? "outro sistema tem comandos próprios, que não rodam aqui" : `${n} outros sistemas têm comandos próprios, que não rodam aqui`,
  // O pack do modpack, pelo hash: o que chega à máquina tem de ter este hash.
  pack: (algoritmo, inicio) => `o pacote de mods do jogo, conferido pelo ${algoritmo} ${inicio}…`,
  nadaARodar: "nenhum programa: este pedido só abre a porta do jogo",
  disco: (teto, pasta) => `ocupa até ${teto} de disco, em ${pasta}`,
  oJogoBaixaSozinho: (dominios) => `o jogo baixa por conta própria de ${dominios}, sem o SEELE conferir`,
  suaConta: "o servidor do jogo roda com a sua conta deste computador, e pode ler o que ela lê.",
  termo: (titulo) => `li e aceito: ${titulo}`,
  quemAceitaEVoce: "quem aceita os termos do jogo é você, e não o SEELE nem o mod",
  podeDesligar: "você desliga quando quiser, pela faixa no alto da tela",
  mudou: (campos) => `isto mudou desde o seu aceite: ${campos}. Por isso o SEELE pergunta de novo.`,
  aceitar: "Aceitar e ligar o servidor de jogo",
  recusar: "Recusar",
  // **A faixa diz se o jogo roda** (e2e de 31/10, passo 13): «serve» com a
  // metade de pé e nenhum processo era dizer o que não estava acontecendo (a
  // principal depois de passar à reserva, o jogo que caiu).
  faixa: (titulo, mod) => `este computador roda ${titulo} (${mod}): o jogo está rodando aqui`,
  faixaSemJogo: (titulo, mod) => `este computador está pronto para rodar ${titulo} (${mod}), e o jogo não está rodando aqui`,
  // **O jogo que sobrou** de um app que fechou sem desligá-lo (e2e de 31/10,
  // passo 14): achado ao abrir, parado, e dito com o desfecho. O MOD não roda
  // nessa hora: quem pede para salvar é o SEELE, pelo sinal de término.
  sobra: (titulo, mod, pid) => `${titulo} (${mod}) seguia rodando neste computador (processo ${pid}) desde que o SEELE fechou sem desligá-lo`,
  sobras: Object.freeze({
    // Ainda salvando (revisão da 0.19, I1): um jogo deste computador só sobe
    // depois que ele sai, para não dividir o mundo e a porta com ele.
    parando: () => "o SEELE pediu ao jogo para salvar e sair e espera ele sair; até lá, nenhum jogo liga neste computador",
    saiu: (segundos) => `o SEELE pediu ao jogo para salvar e sair, e ele saiu em ${segundos} s`,
    forcada: (segundos) => `o SEELE pediu ao jogo para salvar e sair; ele não saiu em ${segundos} s e foi encerrado à força, e o que não estava salvo se perdeu`,
    "nao-parou": (motivo) => `o SEELE não conseguiu pará-lo (${motivo}): ele segue rodando, com o mundo e a porta; encerre-o pelo ${ambienteDasInstrucoes() === "macos" ? "Monitor de Atividade" : ambienteDasInstrucoes() === "windows" ? "Gerenciador de Tarefas" : ambienteDasInstrucoes() === "web" ? "gerenciador de tarefas do navegador" : "gerenciador de processos do sistema"}`,
  }),
  desligar: "Desligar",
  revogar: "Retirar a permissão",
  semAnfitriao: "o dono do servidor saiu: o jogo segue rodando aqui, e quem joga conectado direto a este computador continua jogando; se ele não chamar este computador de volta em 10 minutos, o jogo é salvo e parado",
  // **Sem jogo de pé, não há o que siga rodando** (a reserva que esperava, o
  // jogo que caiu): a faixa diz o que acontece com a máquina, e não com um
  // jogo que não existe.
  semAnfitriaoSemJogo: "o dono do servidor saiu, e o jogo não está rodando aqui; se ele não chamar este computador de volta em 10 minutos, o jogo é desligado",
  paradas: Object.freeze({ "pelo-dono": "desligado por você", "revogada": "permissão retirada por você", "app-fechou": "o app fechou",
    "metade-falhou": "a parte do mod que roda neste computador falhou; veja o seele.log", "mod-desligado": "o mod foi desativado no servidor",
    "outro-pedido": "o servidor passou este jogo para outro computador", "sem-aceite": "o servidor não reconhece mais o seu aceite",
    "servidor-saiu": "você saiu do servidor",
    "sem-volta": "o dono do servidor não chamou este computador de volta em 10 minutos; o jogo foi salvo e parado",
    "dispensa-desconhecida": "o servidor parou o jogo neste computador por um motivo que este app não conhece; veja o seele.log",
    "pacote-diferente": "o pacote do mod não confere com o que você aceitou" }),
  campos: Object.freeze({ titulo: "o nome do jogo", receita: "o modelo de instalação", versao_da_receita: "a versão do modelo de instalação",
    versao_do_jogo: "a versão do jogo", tuneis: "as portas", artefatos: "o que se baixa", pack: "o pacote de mods do jogo",
    origens: "de onde se baixa", dominios_do_jogo: "de onde o jogo baixa sozinho", rodar: "o programa e as opções dele",
    disco_maximo: "o teto de disco", termos: "os termos", pacote: "a versão do mod",
    instalar: "o instalador e as opções dele", por_sistema: "os comandos de cada sistema",
    papel: "o papel deste computador (principal ou reserva)" }),

  // O que a brevidade do texto acima não cobre: a leitura dos termos, a lista de
  // aceites e a falha de cada verbo, dita em frase em vez do nome cru.
  ler: "Ver",
  dispensar: "Dispensar",
  quemSemNome: "alguém deste servidor",
  listaVazia: "Você ainda não aceitou rodar nenhum jogo",
  listaLigada: "ligada agora",
  listaDesligada: "desligada",
  listaLinha: (titulo, mod, servidor) => `${titulo} (${mod}) · servidor ${servidor}`,
  listaPedidoPor: (quem) => `pedido por ${quem}`,
  listaPortas: (portas) => `portas: ${portas}`,
  erros: Object.freeze({
    "sem-pedido": "este pedido não existe mais",
    "pedido-velho": "o servidor já mandou um pedido mais novo; a tela vai mostrá-lo",
    "sem-conexao": "a conexão com o servidor acabou",
    "sem-sessao": "a conexão com o servidor acabou",
    "sessao-encerrada": "a conexão com o servidor acabou",
    "conteudo-nao-bate": "o pacote do mod não confere com o que o servidor anunciou; nada foi ligado",
    "sem-metade-de-maquina": "este mod não tem a parte que roda no computador; nada foi ligado",
    "conteudo-de-outro-mod": "o pacote lido é de outro mod; nada foi ligado",
    "executor-nao-subiu": "o SEELE não conseguiu preparar a execução; nada foi ligado",
    "executor-nao-aceitou-o-codigo": "o código do mod não passou na conferência do SEELE; nada foi ligado",
    "nao-esta-ligada": "este computador já não estava rodando o jogo",
    "sem-aceite": "não havia permissão guardada para retirar",
    "so-no-app": "rodar um servidor de jogo só funciona no aplicativo",
  }),
  falhou: (frase) => `não deu certo: ${frase}`,
  falhouSemFrase: (codigo) => `não deu certo (${codigo}); o motivo está no seele.log`,
});

/**
 * **A tela que este navegador não compartilha** (caso 12 do browser-signaling,
 * medido no WebKit). Igual na 0.16: a transmissão do navegador precisa do
 * `MediaStreamTrackProcessor`, e o Safari não o tem. Não é a versão nem a
 * permissão — é o navegador —, e assistir à tela de outra pessoa funciona.
 */
const FRASES_DA_TELA_NO_NAVEGADOR = Object.freeze({
  diz: "Este navegador não compartilha a tela",
  nota:
    "",
  palco: "Compartilhamento indisponível neste navegador.",
  recusa: "este navegador não compartilha a tela: use o app do SEELE, ou o Chrome ou o Edge no computador",
});

/**
 * **A gravação de tela que o macOS não liberou**, na caixa de compartilhar
 * (`camada-compartilhar.js`).
 *
 * Relato do dono em 13/11/2026, com a 1.0.0: «mesmo que eu permita o
 * compartilhamento de tela nos Ajustes, ele não funciona, não habilita nunca,
 * fica num loop infinito». A frase de antes mandava «marcar o SEELE» numa
 * lista em que ele já estava marcado: a permissão era a de uma versão
 * anterior, que o macOS guarda junto da assinatura do app e não passa para a
 * versão nova (`gravacao_de_tela.rs` tem a medida). Estas dizem isso, e cada
 * estado tem uma saída que funciona.
 *
 * O nome da página é o que o macOS 27 escreve em português, lido da extensão
 * de Privacidade e Segurança em 13/11/2026: «Gravação do Áudio do Sistema e da
 * Tela». Até o macOS 14 ela se chamava «Gravação de Tela», e a frase diz os
 * dois: quem procura um nome que não está na tela não acha a página.
 *
 * Sem `**` nem outra marcação: tudo aqui é escrito com `textContent`. E cada
 * frase cabe no teto de `no_sentence_the_screen_writes_runs_past_the_length_
 * that_gets_read` (180), embora o guarda não leia este dicionário: o que não
 * coube numa frase virou um passo da lista, que se lê um por vez.
 */
const FRASES_DA_GRAVACAO_DE_TELA = Object.freeze({
  // Esta execução ainda não pediu, e o sistema não está deixando.
  ainda: Object.freeze({
    diz: "O macOS ainda não permitiu que o SEELE grave a tela",
    nota:
      "Aperte «Pedir permissão ao macOS», mesmo que o SEELE já apareça ligado nos Ajustes: " +
      "se o macOS negar, esta caixa mostra como destravar.",
  }),
  // O pedido desta execução voltou negado. Serve aos dois casos: quem acabou
  // de ser perguntado, e quem ficou com a permissão presa à versão anterior.
  negada: Object.freeze({
    diz: "O macOS não permitiu que o SEELE grave a tela",
    nota:
      "Se o SEELE já aparece ligado nos Ajustes e não grava, a permissão ficou presa à versão anterior: " +
      "depois de uma atualização, o macOS pode não passá-la para a versão nova.",
    passos: Object.freeze([
      "Abra Ajustes do Sistema › Privacidade e Segurança › Gravação do Áudio do Sistema e da Tela " +
        "(«Gravação de Tela» em versões anteriores do macOS).",
      "Se o SEELE não está na lista, ou está desligado: ligue a opção ao lado dele.",
      "Se já está ligado e não funciona: tire-o da lista com o «−» e ponha de novo com o «+». " +
        "Desligar e ligar a opção pode não bastar.",
      "Reabra o SEELE. A permissão só vale depois de reabrir.",
    ]),
  }),
  // Depois de REDEFINIR: a decisão antiga foi apagada, e este processo
  // continua com a resposta velha até reabrir.
  redefinida: Object.freeze({
    diz: "A permissão de gravar a tela foi redefinida",
    nota:
      "Reabra o SEELE, volte a esta caixa e aperte «Pedir permissão ao macOS»: ele pergunta de novo. " +
      "Depois de permitir, reabra mais uma vez.",
  }),
  // O que cada botão faz, dito antes do aperto.
  oQueFazem:
    "«Redefinir a permissão» apaga só a decisão do macOS sobre o SEELE gravar a tela, e o macOS volta a " +
    "perguntar. «Reabrir o SEELE» fecha e abre o app: você sai da sala.",
  ajustesAbertos:
    "Os Ajustes do Sistema foram abertos na página da gravação de tela. Depois de mudar lá, reabra o SEELE.",
  // Reabrir com um servidor no ar: a mesma pergunta de fechar a janela.
  reabrirComServidor: Object.freeze({
    titulo: "Reabrir o SEELE",
    consequencia: (nome) =>
      `${nome} desliga quando o SEELE fecha, e todo mundo que estiver nele sai.`,
    rotulo: (nome) => `Reabrir e desligar ${nome}`,
  }),
});

/**
 * **Refazer a permissão de gravar a tela** (relato do dono em 05/12/2026, com a
 * 2.0.5: «em Privacidade está permitido, mas não compartilha»). A caixa
 * `#refazer-tela` (`camada-refazer-tela.js`) abre sozinha na primeira abertura
 * depois de uma atualização que trocou a assinatura do app, e pela caixa de
 * compartilhar quando a pessoa diz que já permitiu. `diz` tem uma frase por
 * motivo, com os nomes que `gravacao_de_tela.rs` (`MotivoDeRefazer`) manda,
 * mais o da caixa de compartilhar.
 */
const FRASES_DO_REFAZER_A_PERMISSAO = Object.freeze({
  marca: "macOS · Gravação de tela",
  titulo: "Refaça a permissão de gravar a tela",
  diz: Object.freeze({
    AssinaturaMudou:
      "O SEELE foi atualizado, e o macOS não passou para a versão nova a permissão de gravar a tela. " +
      "Ela pode continuar aparecendo ligada nos Ajustes, mas não vale mais: compartilhar a tela não " +
      "funciona até ela ser refeita.",
    PrimeiraVersaoQueLembra:
      "Esta versão do SEELE chega com uma assinatura nova. Se você já tinha deixado o SEELE gravar a " +
      "tela, essa permissão não vale para ela, mesmo aparecendo ligada nos Ajustes. Refaça uma vez: " +
      "nas próximas atualizações ela continua valendo.",
    PedidoDaPessoa:
      "Se o SEELE aparece ligado nos Ajustes e mesmo assim não compartilha a tela, a permissão ficou " +
      "presa a uma versão anterior. Refazê-la resolve.",
  }),
  oQueFaz:
    "«Refazer a permissão» apaga só a decisão do macOS sobre o SEELE gravar a tela (nenhuma permissão " +
    "de outro app muda), pede de novo e abre os Ajustes na página certa.",
  // Uma versão que saiu sem o certificado do SEELE volta a ter um requisito
  // por versão: a próxima atualização pede de novo, e dizer isso agora evita
  // a surpresa.
  semAssinaturaFixa:
    "Esta versão saiu sem a assinatura fixa do SEELE: na próxima atualização o macOS vai pedir de novo.",
  refazer: "Refazer a permissão",
  refazendo: "Refazendo…",
  agoraNao: "Agora não",
  fechar: "Fechar",
  reabrir: "Reabrir o SEELE",
  feito: Object.freeze({
    titulo: "Agora é nos Ajustes",
    diz:
      "A permissão antiga foi apagada, e os Ajustes do Sistema abriram na página da gravação de tela.",
    passos: Object.freeze([
      "Se o macOS mostrar um aviso sobre gravar a tela, escolha «Abrir Ajustes do Sistema».",
      "Em Privacidade e Segurança › Gravação do Áudio do Sistema e da Tela («Gravação de Tela» em " +
        "versões anteriores do macOS), ligue a opção ao lado do SEELE.",
      "Quando o macOS oferecer «Sair e Reabrir», aceite, ou aperte «Reabrir o SEELE» aqui. " +
        "A permissão só vale depois de reabrir.",
    ]),
    nota: "Se o SEELE não aparecer na lista, ponha-o com o «+»: ele fica na pasta Aplicativos.",
  }),
  // O link da caixa de compartilhar, para quem já permitiu e não funciona.
  jaPermiti: "Já permiti nos Ajustes e não funciona",
});

/**
 * **A câmera** (1.0, protocolo 13): no lugar da tela, pelo mesmo caminho dela.
 *
 * Cada estado do controle tem a frase dele, e nenhum é mudo: pedindo a
 * permissão, negada (com o que fazer), sem câmera, sem codificador nesta
 * janela, no ar, parada pelo sinal, e o servidor que ainda não a conhece. O
 * rótulo do que se assiste também sai daqui: «câmera» ou «tela» pelo que a
 * abertura do fluxo declarou, e nenhum dos dois antes de ela chegar.
 */
/**
 * A tela compartilhada como um quadro da grade da chamada (protótipo aprovado
 * da 2.0, `Room.tsx`; pedido do dono em 03/12/2026). Os nomes dos botões são os
 * do protótipo: «Ver tela» amplia o quadro dentro da chamada, «Ver todos na
 * sala» volta à grade.
 */
const FRASES_DA_TELA_NA_GRADE = Object.freeze({
  ver: "Ver tela",
  // A câmera (a de alguém no palco, ou a própria, no quadro dela).
  verCamera: "Destacar",
  verTodos: "Ver todos na sala",
  dicaDeVer: "pôr no palco da chamada (clique na imagem de novo ou Esc para voltar à grade)",
  dicaDeVerTodos: "voltar para a grade com todos na sala (Esc)",
  // O quadro de uma tela que a sala oferece e que não está na imagem agora:
  // uma pessoa assiste a uma por vez (`palco-imagem.js`).
  verOutra: "Ver tela",
  // O selo no cartão de quem transmite e ninguém assiste aqui (o tipo ainda
  // não chegou, ou é a câmera da pessoa): clicar abre no palco.
  seloAoVivo: "Ao vivo · assistir",
  seloCamera: "Câmera · assistir",
  nomeDaOutra: (rotulo) => `${rotulo}: não está na imagem agora`,
});

/**
 * **O palco enquanto a imagem não chegou** (prova das janelas no Mac,
 * 21/12/2026).
 *
 * Quem assistia via «Ninguém está compartilhando a tela» com alguém
 * compartilhando: na troca de tela e quando a fonte ainda não tinha mandado
 * imagem. E quem compartilhava uma janela minimizada, ou parada na lateral do
 * Stage Manager, via a prévia preta sem explicação nenhuma: a captura dessa
 * janela não entrega quadro.
 *
 * `esperando` vale para quem assiste, antes de a imagem abrir e depois de
 * aberta sem quadro. `semVer` é para quem apertou «Parar de ver». `varias` é
 * só sem uma pessoa escolhida. `minhaSemImagem` é para quem compartilha.
 */
const FRASES_DO_PALCO_SEM_IMAGEM = Object.freeze({
  esperando: (nome) => `${nome} está compartilhando a tela. A imagem ainda não chegou.`,
  // O motivo, quando o aplicativo o sabe (`ScreenWithoutPicture`): os nomes são
  // os de `seele_ffi::motivos_de_tela_sem_imagem`.
  porque: Object.freeze({
    NadaChegou: (nome) => `${nome} está compartilhando a tela, mas nenhuma imagem chegou até aqui. ` +
      `Peça para ${nome} parar e compartilhar de novo.`,
    SemChave: (nome) => `A imagem de ${nome} chega trancada, e a chave do grupo ainda não está neste aparelho. ` +
      "Ela chega assim que alguém que tem a chave estiver conectado.",
    NaoAbre: (nome) => `A imagem de ${nome} chega, mas não abre neste aparelho. ` +
      `Peça para ${nome} atualizar o SEELE e compartilhar de novo.`,
  }),
  semVer: (nome) => `${nome} está compartilhando a tela.`,
  varias: (n) => `${n} pessoas estão compartilhando a tela.`,
  minhaSemImagem: (noMac) => (noMac
    ? "A imagem ainda não apareceu. Se a janela estiver minimizada ou na lateral do Stage Manager, " +
      "traga a janela para a frente ou escolha outra."
    : "A imagem ainda não apareceu. Se a janela estiver minimizada, abra a janela de novo ou escolha outra."),
});

/** O X de um aviso que se pode fechar (`escreverOAviso`, em `base.js`). */
const FECHAR_AVISO = "Fechar aviso";

const FRASES_DA_CAMERA = Object.freeze({
  // O rótulo do controle, em palavras, para quem não vê o ícone.
  ligar: "Ligar a câmera",
  desligar: "Desligar a câmera",
  // O `title` do controle, por estado.
  dicaDeLigar: (sala) => `mostrar a sua câmera para quem está em ${sala}`,
  dicaDeLigarNoLugarDaTela: "ligar a câmera: ela entra no lugar da tela que você está compartilhando",
  dicaDeDesligar: "parar de mostrar a sua câmera",
  // O estado, escrito ao lado do controle.
  pedindo: "Pedindo permissão para usar a câmera…\nSe aparecer uma pergunta, responda que sim.",
  ligando: "Abrindo a câmera…",
  noAr: "Sua câmera está ligada na sala.",
  noLugarDaTela: "A câmera substituiu a tela compartilhada.\nUma pessoa mostra uma imagem por vez: a tela que você compartilhava parou.",
  negada:
    "O sistema bloqueou a câmera para o SEELE.\n" +
    "Libere a câmera para o SEELE nos ajustes de privacidade do sistema, ou nas permissões do navegador, e ligue de novo.",
  semCamera: "Nenhuma câmera encontrada.\nLigue uma câmera ao computador e tente de novo.",
  ocupada: "A câmera não abriu.\nOutro programa pode estar usando a câmera: feche o programa e ligue de novo.",
  semCaptura: "Esta janela não tem acesso a câmeras.\nA sua câmera não vai para a sala por aqui; assistir às dos outros funciona.",
  semCodificador:
    "Esta janela não consegue preparar o vídeo da câmera.\n" +
    "Falta no sistema o componente que prepara o vídeo (H.264). A sua câmera não vai para a sala; assistir às dos outros funciona.",
  servidorAntigo:
    "Este servidor é de uma versão antiga e ainda não aceita câmera.\n" +
    "A câmera chega quando o dono do servidor atualizar o SEELE. Compartilhar a tela funciona.",
  dicaDoServidorAntigo: "este servidor é de uma versão antiga e ainda não tem câmera",
  semConfirmacao: "O servidor não confirmou a câmera.\nEla foi desligada. Confira se você pode compartilhar nesta sala e ligue de novo.",
  encerrada: "A câmera foi desligada.\nO servidor encerrou a transmissão, ou a conexão caiu. Ligue de novo quando quiser.",
  filaCheia: (quantos) =>
    `Sua internet está lenta para a câmera.\n${quantos} ${quantos === 1 ? "imagem ficou" : "imagens ficaram"} para trás; a câmera se refaz sozinha.`,
  // As duas paradas do teto (`PARADAS`, da tela), ditas da câmera.
  paradas: Object.freeze({
    SinalCritico: "A câmera foi pausada para manter a voz clara.\nEla volta sozinha quando o sinal melhorar.",
    AbaixoDoPiso: "A câmera foi pausada: a conexão está fraca demais para qualquer imagem.\nEla volta sozinha quando o caminho abrir.",
  }),
  paradaDesconhecida: "A câmera foi pausada.\nEla volta sozinha.",
  // As quedas (`QUEDAS`, da tela), ditas da câmera: ela não volta sozinha.
  quedas: Object.freeze({
    Codificador: "Sua câmera parou de ser transmitida porque o sistema não conseguiu preparar a imagem.\nNinguém a está vendo. Ligue a câmera de novo para recomeçar.",
    Captura: "Sua câmera parou de ser transmitida porque a câmera deixou de enviar imagem.\nNinguém a está vendo. Ligue a câmera de novo para recomeçar.",
    Fluxo: "Sua câmera parou de ser transmitida porque a conexão do vídeo caiu.\nNinguém a está vendo; a voz continua. Ligue a câmera de novo para recomeçar.",
    SemResposta: "O servidor não respondeu ao pedido, e a sua câmera não começou.\nA voz continua. Saia deste servidor, entre de novo e ligue a câmera de novo.",
  }),
  quedaDesconhecida: "Sua câmera parou de ser transmitida.\nNinguém a está vendo. Ligue a câmera de novo para recomeçar.",
  // A transmissão desta página que parou sozinha, pelo passo em que parou
  // (`fraseDaTransmissaoQueParou`, em `compartilhar-web.js`).
  parou: Object.freeze({
    abrir: "Não foi possível abrir a transmissão da câmera. Ligue a câmera de novo.",
    ler: "Não foi possível ler a imagem da câmera. Ligue a câmera de novo.",
    codificar: "O sistema parou de preparar a imagem da câmera. Ligue a câmera de novo.",
    escrever: "A conexão da transmissão parou. Ligue a câmera de novo.",
    continuar: "Não foi possível continuar lendo a câmera. Ligue a câmera de novo.",
    terminar: "A câmera parou de entregar imagem. Ligue a câmera de novo.",
  }),
  // O que se assiste: o tipo vem da abertura do fluxo, e antes dela não se sabe.
  rotulos: Object.freeze({ camera: "Câmera", monitor: "Tela", window: "Tela" }),
  rotuloSemTipo: "Ao vivo",
  titulos: Object.freeze({ camera: "Câmera", monitor: "Tela compartilhada", window: "Tela compartilhada" }),
  tituloSemTipo: "Ao vivo nesta sala",
  sua: Object.freeze({ camera: "Sua câmera", monitor: "Sua tela", window: "Sua tela" }),
  suaSemTipo: "Sua imagem",
  verDe: Object.freeze({
    camera: (quem) => `ver a câmera de ${quem}`,
    monitor: (quem) => `ver a tela de ${quem}`,
    window: (quem) => `ver a tela de ${quem}`,
  }),
  verSemTipo: (quem) => `ver o que ${quem} está mostrando`,
  // O rótulo do quadro na grade (protótipo aprovado da 2.0: «Tela de Bia»).
  // Sem o tipo, que só a abertura do fluxo declara, ele não afirma «tela» nem
  // «câmera»: diz de quem é, e que está no ar.
  deQuem: Object.freeze({
    camera: (quem) => `Câmera de ${quem}`,
    monitor: (quem) => `Tela de ${quem}`,
    window: (quem) => `Tela de ${quem}`,
  }),
  deQuemSemTipo: (quem) => `${quem} · Ao vivo`,
  previa: "A sua câmera, como ela sai daqui",
  // A conversa pessoal do navegador (`pessoal-web.js`).
  pessoalLigar: "Ligar a câmera",
  pessoalDesligar: "Desligar a câmera",
  pessoalDica: "Mostrar a sua câmera; ela entra no lugar da tela compartilhada",
});

/** A frase de uma falha do `getUserMedia` da câmera, pelo nome dela. */
function fraseDaFalhaDaCamera(falha) {
  const nome = falha?.name;
  if (nome === "NotAllowedError" || nome === "SecurityError") return FRASES_DA_CAMERA.negada;
  if (nome === "NotFoundError" || nome === "OverconstrainedError") return FRASES_DA_CAMERA.semCamera;
  return FRASES_DA_CAMERA.ocupada;
}

/**
 * **As várias sessões** (E3 da 0.17): a trilha, a voz e a volta pela entrada.
 * O estado vai em palavra no nome acessível e no `title` de cada placa; o
 * desenho (as marcas VOZ, AQUI, o número) é a metade que se vê de relance.
 */
const FRASES_DAS_SESSOES = Object.freeze({
  // A casinha no alto da trilha (04/12): volta à tela de boas-vindas sem
  // sair de servidor nenhum. «Meus servidores» é do menu do servidor e do «+».
  voltarAoInicio: "Início",
  marcaVoz: "Voz",
  marcaAqui: "Neste servidor",
  /** A vista dedicada da ligação pessoal (0.17). */
  foraDaSala: (quem) =>
    `Você está fora da sala${quem ? ` da ligação com ${quem}` : " da ligação"}. A ligação continua aberta, mas você não ouve nem fala até entrar.`,
  entrarNaSala: "Entrar na sala de voz",
  voltarAChamada: "Voltar à chamada",
  lendoASala: "Conferindo se você está na sala…",
  aindaNaSala: (quem) =>
    `A grade da chamada está fechada, mas você continua na sala${quem ? ` da ligação com ${quem}` : ""}: o microfone segue como estava.`,
  semLeitura: "Não deu para ler se você está na sala da ligação.",
  // **A ligação entra direto na chamada** (pedido do dono): depois de LIGAR e
  // a outra pessoa atender, ou de ATENDER, a casca entra sozinha na sala de
  // voz da ligação (`entrarSozinhoNaSala`, em `camada-sessoes.js`). Enquanto
  // entra, o painel diz isto, sem botão; se não der, diz por quê, e o ENTRAR
  // NA SALA fica para a pessoa tentar com um toque.
  entrandoNaSala: (quem) => `Entrando na sala${quem ? ` da ligação com ${quem}` : " da ligação"}…`,
  // A ligação sem sala de voz no retrato (`SemSalaDaLigacao`, do ENTRAR e da
  // entrada sozinha), que não tem frase do Rust.
  semSalaDaLigacao: "Esta ligação está sem sala de voz agora.",
  // Na página, na tela CHAMANDO: o microfone é pedido no clique de LIGAR, e só
  // é usado depois do atendimento (`avisarDoMicrofoneDaLigacao`).
  microfoneNoLigar: Object.freeze({
    pedido: "O navegador pede o microfone agora. Ele só é usado depois que atenderem.",
    negado:
      "O navegador não liberou o microfone. Se atenderem, libere o microfone desta página e toque em «Entrar na sala» para entrar na chamada.",
  }),
  naoEntrouSozinho: Object.freeze({
    // O navegador negou (ou não abriu) o microfone pedido no clique de LIGAR.
    semMicrofone:
      "Não deu para entrar na chamada sozinho: o navegador não liberou o microfone desta página. Libere o microfone e toque em «Entrar na sala».",
    // O som da página não abriu: o navegador só o deixa começar dentro de um
    // toque, e o do LIGAR já tinha passado (ou nada foi aberto nele).
    semSom:
      "Não deu para entrar na chamada sozinho: o navegador só deixa o som da chamada começar depois de um toque na página. Toque em «Entrar na sala».",
    // O prazo da entrada sozinha passou: esperando o microfone do navegador,
    // ou a sala que não respondeu.
    prazoDoMicrofone:
      "Não deu para entrar na chamada sozinho: o navegador não liberou o microfone a tempo. Libere o microfone e toque em «Entrar na sala».",
    prazo: "Não deu para entrar na chamada sozinho: a sala não respondeu a tempo. Toque em «Entrar na sala» para tentar de novo.",
    // A pessoa está numa sala de voz de outra sessão: a casca não a tira de lá
    // sozinha, e o ENTRAR NA SALA é a troca.
    outraSala: (nome) =>
      `Você está em outra sala de voz${nome ? ` (${nome})` : ""}. Toque em «Entrar na sala» para trocar para esta ligação.`,
    // A pessoa foi a outra conversa enquanto a chamada abria: nada entrou.
    outraVista: "Você saiu desta ligação enquanto a chamada abria, e ela não entrou sozinha. Toque em «Entrar na sala».",
    // A leitura de que a conversa é uma ligação falhou (a lista das sessões
    // não respondeu): sem ela a casca não entra sozinha, e diz isso.
    semConfirmar:
      "Não deu para entrar na chamada sozinho: não foi possível confirmar que esta conversa é uma ligação. Toque em «Entrar na sala».",
    // A chave de quem atendeu ainda não foi conferida por ninguém (o primeiro
    // contato): sem a tela «Entrar no servidor», que saiu em 04/12/2026, a
    // casca não abre o microfone sozinha para uma chave que ninguém leu.
    chaveNaoConferida:
      "A chamada não abriu sozinha: é a primeira vez que você fala com esta pessoa, e a chave dela ainda não foi conferida. Toque em «Entrar na sala» se é quem você espera.",
    // A entrada foi recusada: a frase do produto para o motivo, no meio.
    recusada: (porque) => {
      const dito = String(porque ?? "").replace(/\.?\s*\n\s*/g, ". ").trim();
      const comPonto = dito === "" || /[.!?…]$/.test(dito) ? dito : `${dito}.`;
      return `Não deu para entrar na chamada sozinho. ${comPonto} Toque em «Entrar na sala» para tentar de novo.`.replace(/\s+/g, " ");
    },
  }),
  // Os dois fazem o mesmo, e só isto: saem DESTA sessão (`encerrar_sessao`).
  // Nenhum fecha a sala pessoal desta máquina nem toca em outra sessão.
  desligar: "Desligar",
  sairDestaLigacao: "Sair desta ligação",
  soEstaSessao: "Isto sai só desta ligação: os outros servidores abertos e a sua sala pessoal continuam.",
  voltar: "Voltar",
  ligacaoPessoal: (quem) => `Ligação com ${quem}`,
  chatDaLigacao: "Mensagens da ligação",
  // O que cada botão da barra faz, em duas frases (a barra da ligação pessoal).
  dicaDaBarra:
    "«Sair da chamada» para a sua voz e a ligação continua aberta. «Desligar» encerra a ligação e sai só dela.",
  // CONVIDAR (ADR 0068): o grupo cresce com mais alguém ligando para o código
  // de quem hospeda a ligação. A frase diz o que foi copiado, de quem é o
  // código e quem atende, porque é essa pessoa que decide quem entra.
  convidar: "Copiar convite",
  convidarCopiou: (link, meu) =>
    meu
      ? `Link copiado: ${link}. É o seu código: quem ligar para ele toca aqui, e entra nesta ligação quando você atender.`
      : `Link copiado: ${link}. É o código de quem hospeda esta ligação: quem ligar para ele entra quando essa pessoa atender.`,
  convidarNaoCopiou: (tecla) =>
    `Não foi possível copiar automaticamente: o link desta ligação está selecionado aqui embaixo. Copie com ${tecla}.`,
  convidarSemCodigo: "Não foi possível ler o código desta ligação, e nada foi copiado.",
  estadoDaLigacao: Object.freeze({
    naSala: "Na sala de voz",
    fora: "Fora da sala de voz",
    reconectando: "Reconectando…",
    encerrada: "Ligação encerrada",
  }),
  marcaNoAr: "Hospedando",
  naoLidas: (n) => (n > 99 ? "99+" : String(n)),
  enlace: Object.freeze({
    online: "conectada",
    reconectando: "voltando: a conexão caiu e está sendo refeita",
    encerrada: "encerrada pelo servidor",
  }),
  placa: ({ nome, endereco, enlace, naoLidas, voz, aqui, naVista, sala }) => [
    nome ? `${nome} · ${endereco}` : endereco,
    FRASES_DAS_SESSOES.enlace[enlace] ?? enlace,
    naVista ? "na tela agora" : null,
    naoLidas > 0 ? `${naoLidas} ${naoLidas === 1 ? "mensagem nova" : "mensagens novas"}` : null,
    voz ? `com a voz deste aparelho${sala ? `, na sala ${sala}` : ""}` : null,
    aqui ? "hospedado neste computador" : null,
  ].filter(Boolean).join(" · "),
  hospedando: (nome) => `${nome}: hospedado neste computador, no ar. Sair das conversas não o tira do ar.`,
  /** O servidor da vista, no topo do celular, e quantas conversas estão abertas. */
  naVistaDoCelular: (nome, n) => `${nome} · ${n} abertas`,
  /** A linha do operador numa vista sem a voz: aonde a tecla e o microfone vão. */
  teclaFalaEm: (tecla, servidor) => `${tecla} fala em ${servidor}`,
  microfoneDe: (servidor) => `o microfone é de ${servidor}`,
  aquiSemVoz: "aqui sem microfone nem som",
  /**
   * **A chamada que muda de servidor** (Interface 2.0): entrar numa sala daqui
   * tira a voz da sala de lá, sem tela no meio. Quando a troca não pode ser
   * feita, e isso se sabe antes, a pessoa fica onde estava e lê por quê; quando
   * o servidor daqui recusa depois (senha, permissão), o aviso dele diz também
   * de onde ela saiu. `la` é `{ sala, servidor }`, a chamada de antes. O
   * título da caixa é o `entrarNaSala`, lá em cima.
   */
  trocaSalaCheia: (sala, la) =>
    `A sala ${sala} está cheia. Você continua na chamada em ${la.sala}, ${la.servidor}.`,
  trocaSemConexao: (servidor, la) =>
    `${servidor ? `${servidor} está` : "Este servidor está"} sem conexão agora. Você continua na chamada em ${la.sala}, ${la.servidor}.`,
  saiuDaChamadaLa: (la) => `Você saiu da chamada em ${la.sala}, ${la.servidor}.`,
  /**
   * O cartão do servidor de uma conversa aberta, na entrada (2.0.3): só a
   * marca «conectado». O botão é «Abrir →» como o de qualquer servidor, e
   * abrir volta à conversa aberta (decisão do dono: nem «Voltar» nem
   * «Desconectar» no cartão; desconectar é o «Sair do servidor» da sessão).
   */
  conectado: "conectado",
  abrirNoCartao: "Abrir →",
  abrirConectado: (nome) => `abrir ${nome}, que já está conectado`,
  ligacaoNoCartao: "ligação",
  /**
   * A queda recuperável (`CaiuComMotivo`): a conexão volta sozinha. Honesta:
   * diz que foi esta ponta que não acompanhou, e que nada precisa ser feito.
   */
  ficouParaTras: Object.freeze({
    FellBehind: "Você ficou para trás do servidor: a conexão não acompanhou. Reconectando sozinha…",
    outro: "A conexão caiu e está voltando sozinha. Reconectando…",
  }),
  trocando: (nome) => `abrindo ${nome}…`,
});

/*
 * **Antes de hospedar** (E2 da 0.17): as frases da tela que separa os dados, a
 * versão do servidor e os MODs. Os estados são palavras, e não cores
 * (`specs/06-clientes-gui.md`). Nenhuma diz «linha»: o ADR 0033 tirou a
 * palavra da tela.
 */

/** Onde a cópia de segurança fica: a pasta, quando o Rust a diz; senão, em palavras. */
function ondeFicaACopia(caminho) {
  return caminho
    ? `Ela fica em ${caminho}.`
    : "Ela fica nos dados do SEELE deste computador, separada deste servidor.";
}

/** Uma data do Rust (segundos), para gente: «24/10/2026». */
function dataDaCopia(segundos) {
  return segundos ? new Date(segundos * 1000).toLocaleDateString("pt-BR") : null;
}

/** O nome que a tela dá a uma linha do launcher: «1» é o Servidor 1.0. */
function servidorDaLinha(linha) {
  return ({ 1: "1.0", 2: "2.0" })[linha] ?? linha;
}

/** A faixa de avisos do pé da sessão no celular: os avisos recolhidos numa linha, e o botão que os abre. */
/**
 * A tecla de falar com outra janela na frente (`src/tecla_global.rs`).
 *
 * **Um estado do Rust, uma frase.** `estado` tem uma entrada por variante de
 * `Estado`, com o mesmo nome, e o `tests/frontend.rs` confere as duas listas:
 * um estado novo sem frase aqui seria o produto sabendo e não contando.
 *
 * As três falhas (`Indisponivel`, `SemAtalho`, `Recusada`) dizem o que não
 * vale e o que fazer. `Recusada` não afirma o motivo: o sistema diz só que
 * recusou, e outro programa com a mesma tecla é o caso comum, não o único.
 */
const FRASES_DA_TECLA_GLOBAL = Object.freeze({
  estado: Object.freeze({
    Desligada: () => "Desligada: a tecla de falar só vale com a janela do SEELE na frente.",
    Indisponivel: () =>
      "Este sistema não deixou o SEELE registrar atalhos. A tecla de falar só vale com a janela do SEELE na frente.",
    SemAtalho: (tecla) =>
      `${tecla} não serve de atalho do sistema sozinha, e fora da janela não abre o microfone. Troque a tecla de falar acima: letra, número ou F1 a F12 servem.`,
    Recusada: (tecla) =>
      `O sistema recusou ${tecla} como atalho, e fora da janela ela não abre o microfone. O comum é outro programa já usar a tecla: troque a tecla de falar acima.`,
    ForaDeSala: (tecla) => `Ligada. ${tecla} passa a valer fora da janela quando você entrar numa sala de voz.`,
    OutroModo: () =>
      "Ligada, mas o microfone não abre por tecla. Escolha «Segurar tecla» em «Microfone e som» para ela valer fora da janela.",
    NaJanela: (tecla) => `Ligada. Quando outra janela estiver na frente, ${tecla} abre o microfone.`,
    Valendo: (tecla) => `${tecla} está valendo fora da janela.`,
  }),
  /** O estado que o Rust mandar e esta lista não conhecer: dito, e não calado. */
  desconhecido: "Não sei dizer se a tecla de falar vale fora da janela. Com a janela do SEELE na frente ela vale.",
  naoGravou: "Não consegui gravar a escolha neste computador. A tecla de falar fora da janela continua como estava.",
  /** A linha do operador, na sessão: curta, ao lado de «microfone abre enquanto segura F». */
  linhaValendo: "vale fora da janela",
  linhaFalhou: "fora da janela não vale: veja «Atalhos»",
});

/**
 * A notificação do sistema (`notificacao-do-sistema.js`, `src/notificacao.rs`).
 *
 * **`texto` é o que aparece fora do SEELE**, inclusive na tela bloqueada, e por
 * isso diz só **o que foi e onde**: o nome do servidor, ou quem liga. Nunca o
 * corpo de uma mensagem, que a pessoa não escolheu mostrar a quem estiver
 * olhando a tela dela. A menção não diz quem chamou nem em que canal porque o
 * aviso que o core levanta (`Mentioned`) não carrega nenhum dos dois.
 *
 * O nome do servidor e o apelido de quem liga são de outra pessoa: entram com
 * teto e sem quebra de linha no Rust (`notificacao::limpar`) e na ponte.
 *
 * **`estado` tem uma frase por permissão** (`Permissao` no Rust, mais as que só
 * a página de navegador sabe ler). `NaoSeSabe` é a do app, e é a honesta: o
 * plugin não deixa ler o que o sistema decidiu, então a frase diz onde olhar em
 * vez de afirmar «permitidas». Nenhuma delas diz que uma notificação saiu.
 */
const FRASES_DA_NOTIFICACAO = Object.freeze({
  texto: Object.freeze({
    mencao: ({ servidor } = {}) => ({
      titulo: "Mencionaram você",
      corpo: servidor ? `em ${servidor}` : "numa conversa do SEELE",
    }),
    porta: ({ quantos = 1, servidor } = {}) => ({
      titulo: quantos > 1 ? `${quantos} pessoas pedem para entrar` : "Alguém pede para entrar",
      corpo: servidor ? `do servidor ${servidor}` : "do servidor que você hospeda",
    }),
    ligacao: ({ nome, apelido } = {}) => {
      const quem = nome || (apelido ? `«${apelido}»` : null);
      return { titulo: "Ligação chegando", corpo: quem ? `${quem} está ligando` : "Alguém está ligando para você" };
    },
  }),
  /** O caminho nos ajustes do sistema, pelo nome que `plataforma` responde. */
  caminho: Object.freeze({
    macos: "Ajustes do Sistema › Notificações › SEELE",
    windows: "Configurações › Sistema › Notificações › SEELE",
    outro: "os ajustes de notificação do sistema",
  }),
  estado: Object.freeze({
    desligadas: () => "Desligadas: o SEELE só avisa dentro da janela.",
    NaoSeSabe: (caminho) =>
      `Ligadas. O SEELE não consegue ler daqui se o sistema deixa: se nenhuma notificação aparecer, veja em ${caminho}.`,
    Concedida: () => "Ligadas. O navegador deixa esta página notificar.",
    Negada: () =>
      "O navegador bloqueou as notificações desta página, e nada vai aparecer. " +
      "Libere as notificações deste site nas permissões do navegador (o cadeado ao lado do endereço) e ligue de novo.",
    PorPedir: () =>
      "O navegador ainda não respondeu se esta página pode notificar, e nada vai aparecer. Desligue e ligue de novo para ele perguntar.",
    NaoHa: () =>
      "Este navegador não tem notificações para esta página. No iPhone e no iPad, e no Chrome do Android, o SEELE só avisa com a página aberta.",
  }),
  /** A permissão que esta lista não conhecer: dita, e não calada. */
  desconhecido: "Não sei dizer se o sistema deixa o SEELE notificar.",
  naoGravou: "Não consegui gravar a escolha neste computador. As notificações continuam como estavam.",
  /** A confirmação que a página de navegador mostra no gesto de ligar: é ela que prova que o navegador notifica. */
  ligadasNaPagina: Object.freeze({ titulo: "Notificações do SEELE ligadas", corpo: "É assim que o SEELE avisa com esta página fora da frente." }),
});

const FRASES_AVISOS_DO_CELULAR = Object.freeze({
  faixa: (n) => `${n} ${n === 1 ? "aviso" : "avisos"}`,
  abrir: "Abrir",
  fechar: "Fechar",
  // A impressão digital no aviso: a forma curta (o começo e o fim) e o botão que mostra a inteira, no próprio aviso.
  verInteira: "ver inteira",
  ocultar: "ocultar",
  // O nome acessível dos botões: a forma curta está abreviada e NÃO é a impressão; o botão diz isso.
  verInteiraRotulo: "Mostrar a identificação inteira (a do aviso está encurtada)",
  ocultarRotulo: "Voltar à identificação encurtada",
});

const FRASES_ANTES_DE_HOSPEDAR = Object.freeze({
  estado: Object.freeze({ ok: "Pronto para hospedar", leia: "Leia antes de hospedar", resolva: "Resolva antes de hospedar" }),
  // No celular, o bloco que não pede nada vem recolhido, com um botão que o abre e fecha.
  recolher: Object.freeze({ abrir: "Abrir", fechar: "Fechar" }),
  // **O texto principal é estado, consequência e ação** (revisão de UI do
  // Codex). O caminho da cópia, as APIs e os esquemas ficam nos «mais»
  // fechados e nos detalhes técnicos; o aviso material fica sempre à vista.
  // **Sem «nada foi mudado»** (P1 do Codex, no app nativo): a tela dizia isso
  // com o banco já convertido pela atualização de um MOD. Ela não tem como
  // provar o estado do disco; diz o que está escolhido e o que o botão aplica.
  resumoBloqueia: "Resolva as pendências para hospedar.",
  resumoLeia: "Confira o que muda antes de hospedar.",
  resumoOk: "Pronto para hospedar.",
  resumoEscolhas: (n) =>
    `${n === 1 ? "Uma escolha de mod está" : `${n} escolhas de mod estão`} guardada${n === 1 ? "" : "s"} nesta tela: ` +
    "o botão do fim as aplica, depois da cópia de segurança.",
  pendencias: Object.freeze({
    mods: (n) => `${n} ${n === 1 ? "Mod precisa" : "Mods precisam"} de atenção`,
    dados: "os dados precisam de atenção",
    dadosNaoVerificados: "os dados não foram verificados",
    converte: "hospedar converte os dados",
  }),
  /** O servidor, como a lista o mostra, e a versão que o criou. */
  servidor: (nome, criadoNa) => (criadoNa ? `${nome} · criado na ${criadoNa}` : nome),
  dadosNoFormato: "Os dados já estão no formato desta versão. Nada é convertido.",
  dadosConverte: (de, servidorDesta) =>
    `Gravados pelo Servidor ${de}. Hospedar aqui os converte para o Servidor ${servidorDesta}; ` +
    `depois disso, o Servidor ${de} não os abre mais. As conversas, os canais e os dados dos mods continuam.`,
  dadosConverteSemDetalhe: (criadoNa) =>
    `Criado na ${criadoNa}. Hospedar por uma versão mais nova converte os dados para o formato dela.`,
  dadosSemVersao: "O servidor de sempre deste computador.",
  dadosDoFuturo: () =>
    "Gravados por uma versão mais nova do SEELE: esta não os abre, para não estragá-los. Atualize e hospede de novo.",
  // **A leitura falhou, e isso não é «nada a fazer»**: a pré-conferência só
  // lê, e sem ela não se sabe se há conversão nem cópia.
  dadosNaoVerificados:
    "Não foi possível verificar os dados deste servidor. Sem isso, não dá para saber se hospedar muda o formato deles " +
    "nem se há cópia de segurança.",
  verificarDeNovo: "Verificar de novo",
  // **«Do estado atual» só com a comprovação**: a cópia que o backend criou e
  // verificou nesta tela (o retorno do `preparar_copia`, com
  // `do_estado_atual`). Nome de arquivo e data de modificação não provam nada — o
  // Codex mediu o erro com o WAL e com cópia corrompida.
  copiaDoEstadoAtual: (servidor, data) =>
    `Cópia de segurança do estado atual criada e verificada${data ? ` em ${data}` : ""}, para o Servidor ${servidor}: ` +
    "ele continua abrindo as conversas como estão agora.",
  copiaAFazer: (servidor) =>
    `O SEELE faz uma cópia de segurança para o Servidor ${servidor} antes de converter.`,
  // As cópias de antes: histórico, com a linha e a data, sem prometer nada.
  copiaAnterior: (servidor, data) =>
    `Cópia anterior para o Servidor ${servidor}${data ? `, de ${data}` : ""}. É histórico: não garante o estado atual.`,
  historicoDeCopias: "Cópias de segurança anteriores",
  // Toda conversão cria uma cópia nova e a verifica antes de converter (o
  // backend faz isso sempre); o aviso fica à vista.
  semCopiaAinda: (servidor) =>
    `Antes de converter, o SEELE cria uma cópia de segurança nova destes dados para o Servidor ${servidor} e a ` +
    "verifica; sem ela verificada, nada é convertido.",
  copiaNaoDeu: (servidor) =>
    // A segunda linha (`copiaParou`, pela etapa) diz que nada foi convertido.
    `A cópia de segurança para a versão ${servidor} falhou, então nada foi alterado.`,
  tentarACopiaDeNovo: "Tentar a cópia de segurança de novo",
  criandoCopia: "criando a cópia de segurança e conferindo…",
  copiaCriada: (caminho, data) =>
    `Cópia de segurança criada e conferida${data ? ` em ${data}` : ""}${caminho ? `: ${caminho}` : ""}.`,
  // A etapa em que a cópia parou (`FalhaNaCopia.etapa`, do backend); o motivo
  // cru vai a «Detalhes técnicos» e ao seele.log.
  copiaParou: Object.freeze({
    Conferir: "Não deu para ler os dados do servidor. Nada foi copiado nem alterado.",
    Copiar: "O disco recusou a cópia: libere espaço ou feche o que usa a pasta e tente de novo. Nada foi alterado.",
    Verificar: "A cópia foi escrita e não passou na verificação. Ela foi descartada; nada foi alterado. Tente de novo.",
  }),
  copiaParouSemEtapa: "A cópia não ficou pronta. Nada foi alterado; tente de novo.",
  ondeFica: (caminho) => ondeFicaACopia(caminho),
  detalhes: "Detalhes técnicos",
  detalhe: Object.freeze({
    servidor: "servidor guardado",
    criadoNa: "criado na versão",
    linhaDosDados: "versão do servidor dos dados",
    esquemaGravado: "esquema gravado",
    esquemaDesta: "esquema desta versão",
    converte: "hospedar converte",
    copia: (linha) => `cópia para o Servidor ${linha}`,
    copiaComprovada: "cópia criada e verificada agora",
    copiaFalhou: "cópia que não ficou pronta",
    banco: "banco",
    recusa: "motivo da recusa",
    semPreconferencia: "pré-conferência (antes_de_hospedar)",
  }),
  procurarAtualizacao: "Procurar atualizações",
  // **Só a linha deste servidor, e nada sobre o futuro** (revisão do Codex):
  // dizer «ou uma mais nova» prometeria uma compatibilidade que ninguém mediu.
  versaoDesta: (servidor) =>
    `Entra no ar como Servidor ${servidor}: entra quem usa um SEELE do Servidor ${servidor}, no app ou no navegador. ` +
    "Quem usa uma versão anterior não entra.",
  versaoForcada: (servidor, mods) =>
    `${mods} só roda${mods.includes(",") ? "m" : ""} no Servidor ${servidor}.`,
  versaoOutra: (servidor, app) =>
    `Abre ${app ? `o SEELE ${app}` : "a versão dele"} noutra janela, com a cópia dos dados dele.`,
  versaoAnteriores: (n) => (n === 1 ? "Hospedar pela versão anterior" : `Hospedar por uma das ${n} versões anteriores`),
  versaoSoEsta: "Só esta versão hospeda este servidor.",
  versaoNestaJanela: "esta janela",
  versaoBaixar: "será baixado",
  versaoSemPacote: "sem pacote para este sistema",
  hospedarPor: (servidor) => `Hospedar com o Servidor ${servidor}`,
  modsNenhum: "Nenhum mod ativado impede o servidor de entrar no ar.",
  modsPendentes: "Feitos para uma versão antiga dos mods: impedem o servidor de entrar no ar. Atualize ou desative cada um; os dados dele ficam.",
  modsResolvidos: "Resolvidos. Nada nos mods impede o servidor de entrar no ar.",
  modsEscolhidos: "Cada mod tem uma escolha, a aplicar quando você hospedar. Nada foi aplicado ainda.",
  modAAtualizar: (versao) => `Será atualizado para a ${versao} quando você hospedar`,
  modADesligar: "Será desligado quando você hospedar",
  modAAtualizarSemVersao: "Será atualizado quando você hospedar",
  /**
   * **Um MOD que o produto incorporou** (0.19; `mods_incorporados` do
   * `antes_de_hospedar`): no lugar de ATUALIZAR e DESLIGAR, a frase. O 4.0.0 do
   * PERFIS existe no catálogo, e o servidor desta versão o recusa.
   */
  modIncorporado: (id, desde) => (id === "seele/perfis"
    ? `Perfis agora faz parte do SEELE (${desde ?? "0.19"}). Os perfis deste servidor serão trazidos.`
    : `${id} agora faz parte do SEELE (${desde ?? "0.19"}). Os dados dele serão trazidos.`),
  modsSoIncorporados: "Nenhum mod impede o servidor de entrar no ar. O que um mod fazia agora é do SEELE, e os dados dele vêm junto.",
  modDesfazer: "Desfazer",
  modDesfazerDe: (id) => `Desfazer a escolha para ${id}: nada foi aplicado, e o mod volta a pedir uma escolha.`,
  modTemVersao: (versao) => `há versão para esta: ${versao}`,
  modSemVersao: "ainda sem versão para esta",
  modSemPacote: "o pacote não está neste computador",
  modApi: (id, api, desta, doLegado) =>
    `${id}: ${api ? `API ${api}` : "API não lida (o pacote não está aqui)"} · este app roda as APIs ${desta}` +
    (api && doLegado ? ` · o Servidor 0.15 roda as APIs ${doLegado}` : ""),
  modAtualizado: (versao) => `Atualizado para a ${versao}`,
  modDesligado: "Desligado. Os dados continuam guardados",
  // Sem o nome no botão: ele já está no alto da tela, e um nome comprido
  // quebrava o rótulo em duas linhas no celular.
  hospedar: () => "Hospedar",
  converterEHospedar: () => "Atualizar os dados e hospedar",
  criarCopiaConverterEHospedar: () => "Fazer cópia de segurança, atualizar os dados e hospedar",
  aplicarEHospedar: () => "Aplicar as escolhas e hospedar",
  /** Por que o HOSPEDAR está apagado, ou o que ele vai fazer, ao lado dele. */
  motivo: Object.freeze({
    mods: (n) => `Bloqueado: ${n} ${n === 1 ? "mod impede" : "mods impedem"} o servidor de entrar no ar (veja Mods, acima).`,
    futuro: "Bloqueado: os dados são de uma versão mais nova (bloco 1).",
    semCopia: "Bloqueado: a cópia de segurança falhou (bloco 1). Nada é convertido sem ela.",
    naoVerificado: "Bloqueado: os dados não foram verificados (bloco 1).",
    criaCopia: "Primeiro uma cópia de segurança nova, verificada; só então a conversão.",
    escolhas: (n) =>
      `Aplica ${n === 1 ? "a escolha de mod" : `as ${n} escolhas de mod`} depois da cópia de segurança, junto da conversão.`,
  }),
});

/**
 * **O aviso antes de atualizar para além da quebra** (E4 da 0.17; o contrato
 * do compat em `pedidos.md`). Os nomes das linhas são os do launcher ("0.15",
 * "1", "2"); a tela diz o servidor ("Servidor 1.0"), e nunca «linha» (ADR
 * 0033).
 */
const FRASES_DA_TRAVESSIA = Object.freeze({
  servidor: (linha) => ({ 1: "1.0", 2: "2.0" })[linha] ?? linha,
  titulo: "Esta atualização muda a versão do servidor",
  tituloNaoSabe: "Não é possível saber se esta versão é compatível com a sua",
  resumo: (instalada, versao) => `Da ${instalada} para a ${versao}. Leia antes de instalar: isto não se desfaz pelo botão de atualizar.`,
  itens: (instalada, versao, de, para) => [
    `A ${versao} não conversa com a ${instalada} nem com as anteriores: quem ficar na ${instalada} não entra nos servidores da ${versao}, e por esta janela você deixa de entrar nos da ${instalada}.`,
    `A ${instalada} continua guardada: o SEELE a abre sozinho quando um link ou um servidor pedir.`,
  ],
  conversas: (n) => (n === 1
    ? "A conversa aberta agora cai com a troca."
    : n > 1 ? `As ${n} conversas abertas agora caem com a troca.` : "As conversas abertas agora caem com a troca."),
  hospedando: "Se você hospeda um servidor nesta janela, ele sai do ar, e quem usa a versão anterior não volta a entrar nele.",
  naoSabe: "A lista de versões não diz que servidor esta versão fala. Leia as notas antes de instalar.",
  adiadaAntes: "Você já adiou esta atualização uma vez. Ela continua aqui quando quiser.",
  cancelada: "Atualização cancelada. Nada foi baixado.",
  adiada: (versao) => `Atualização para a ${versao} adiada. Nada foi baixado; procure de novo quando quiser.`,
  cancelar: "Cancelar",
  adiar: "Adiar a atualização",
  prosseguir: (versao) => `Entendi, instalar a ${versao}`,
});

/**
 * Por que um arquivo não foi aceito, ou não vem. ADR 0027.
 *
 * Dez variantes e dez frases, e a divisão não é zelo: elas mandam coisas
 * diferentes de quem está esperando. Uma diz «tente de novo daqui a pouco»,
 * outra diz «este arquivo nunca vai caber», e uma terceira diz «os bytes já
 * foram embora, e o que sobrou é o nome». Escrever «não deu» nas dez faria
 * todo mundo tentar de novo, inclusive nos casos em que tentar de novo é a
 * coisa errada a fazer.
 */
const ANEXOS = {
  NotAllowed:
    "Você não tem permissão para anexar arquivos neste servidor.\n" +
    "Peça a permissão ao dono do servidor.",
  TooLarge:
    "O arquivo passa do limite deste servidor.\n" +
    "Tentar de novo com o mesmo arquivo dá no mesmo.",
  NoRoom:
    "O servidor está sem espaço por causa de outros envios em andamento.\n" +
    "Tente de novo daqui a pouco.",
  SizeMismatch:
    "O arquivo chegou incompleto e não foi publicado.\n" +
    "Mandar de novo manda o arquivo inteiro outra vez, do começo.",
  HashDidNotMatch:
    "O arquivo chegou corrompido e o servidor o recusou.\n" +
    "Nada foi publicado no canal. Tente de novo.",
  RateLimited:
    "Você enviou arquivos rápido demais para este servidor.\n" +
    "Espere um pouco e mande de novo.",
  Unavailable: "Este servidor não aceita arquivos.",
  NotFound: "Arquivo não encontrado.",
  Expired:
    "Este arquivo venceu, e o servidor o apagou para liberar espaço.\n" +
    "Peça a quem mandou para mandar de novo.",
  Malformed:
    "O arquivo não foi publicado por incompatibilidade de versão.\n" +
    "Atualize o SEELE, peça ao dono do servidor que atualize o dele, e tente de novo.",
};

/**
 * O que aconteceu com um arquivo que estava subindo.
 *
 * `Caiu` é a que só existe porque o ADR 0027 mandou dizê-la: **não há
 * retomada.** Uma transferência que cai recomeça do zero, e isso precisa ser
 * dito a quem está esperando em vez de descoberto pela barra voltando ao
 * começo.
 */
const TRANSFERENCIAS = {
  Sent: "Arquivo enviado",
  Refused: "Arquivo recusado pelo servidor",
  Fell:
    "O envio do arquivo foi interrompido e não pode continuar de onde parou.\n" +
    "Mandar de novo manda o arquivo inteiro outra vez, do começo.",
  Saved: "Arquivo salvo",
};

/**
 * Por que um arquivo que chegou não foi salvo. O `Transfer::NotSaved` diz qual.
 *
 * Quatro, porque mandam coisas diferentes. Um nome recusado não adianta tentar
 * de novo: só quem mandou resolve, mandando com outro nome. Uma gravação que
 * falhou no meio adianta. Uma frase só para as quatro mandaria tentar de novo o
 * que vai ser recusado de novo.
 */
const NAO_SALVOS = {
  NomeRecusado:
    "O arquivo não foi salvo porque o nome dele não é aceito " +
    "no Windows, no Mac nem no Linux.\n" +
    "Peça a quem mandou que mande de novo com outro nome.",
  AnexoDesconhecido:
    "O arquivo não foi encontrado no canal aberto e não foi salvo.",
  SemPasta:
    "O arquivo não foi salvo: as pastas Downloads e pessoal não estão disponíveis.\n" +
    "Nem a pasta Downloads nem a sua pasta pessoal estão disponíveis.",
  Falhou:
    "Não foi possível salvar o arquivo.\n" +
    "O SEELE apaga o que começou a gravar e, se não conseguir, diz no seele.log; tente de novo.",
};

/**
 * A confirmação de salvar, com o lugar que o Rust escolheu.
 *
 * `onde` é o que `destino_do_anexo` devolveu: a pasta, o nome, e o nome que o
 * arquivo ganha ao lado se o primeiro estiver tomado. Esta janela não monta
 * caminho nenhum; ela só escreve o que o Rust disse que vai fazer — e na hora de
 * gravar o Rust deriva tudo de novo, sem ler nada daqui.
 *
 * As duas linhas do fim são as que o ADR 0027 manda dizer antes do ato, e não
 * numa página de ajuda: o SEELE não varre vírus, e nenhuma tela dele abre o
 * arquivo.
 */
function fraseDeSalvar(onde) {
  return (
    `Salvar «${onde.file_name}» em ${onde.folder}.\n` +
    `Se o nome já existir, usa «${onde.beside}»: não substitui nada.\n` +
    "O SEELE não procura vírus. Abra apenas arquivos de quem você confia."
  );
}

/**
 * A frase de um arquivo que não foi, ou não seria, salvo.
 *
 * Recebe o motivo sozinho, como ele chega no `Transfer::NotSaved`, ou a recusa
 * inteira de `destino_do_anexo`, que traz também o nome que veio e a pasta. Com
 * os dois, um nome recusado é citado: a pessoa vê o que veio — com o caractere
 * invisível escrito por extenso, que o Rust já fez — e onde ele teria gravado.
 * Em duas linhas, como as outras compostas deste arquivo.
 *
 * A tela não sabe qual regra pegou o nome (isso vai para o `seele.log`), então
 * a frase cobre todas sem afirmar o que só uma delas faz. Nomes comuns caem
 * aqui também — «Notas 04:10.txt», que é como o Finder grava uma barra digitada
 * no nome, ou «Por quê?.pdf», que o Mac e o Linux aceitam —, e a frase não pode
 * descrevê-los como ataque.
 */
function fraseDeNaoSalvo(recusa) {
  const motivo = typeof recusa === "string" ? recusa : recusa?.reason;
  if (motivo === "NomeRecusado" && recusa?.claimed && recusa?.folder) {
    return (
      "O arquivo não foi salvo porque o nome dele não é aceito " +
      "no Windows, no Mac nem no Linux.\n" +
      `«${recusa.claimed}» tem um caminho, um caractere ou nome que o Windows ` +
      "não aceita, um caractere invisível que disfarça o nome, ou é comprido " +
      `demais. Para gravar em ${recusa.folder}, peça outro nome a quem mandou.`
    );
  }
  return NAO_SALVOS[motivo] ?? `Não foi possível salvar o arquivo.\nO motivo não é conhecido por esta versão; tente de novo. (${motivo})`;
}

/**
 * Por que um arquivo não foi desenhado. ADR 0027.
 *
 * Seis, e a primeira é a que este caminho inteiro existe para poder dizer.
 * As `NOTAS-DE-RELEASE` deste projeto separam duas perguntas — «o arquivo
 * chegou inteiro?» e «como sei que ele é o que diz ser?» — e um anexo só
 * alcançava a primeira. O hash respondeu sim a ela; a segunda tem resposta
 * agora, e quando a resposta é não ela merece a frase própria em vez de virar
 * um silêncio que se lê como defeito.
 *
 * **Não desenhar não é esconder.** Em todas elas o arquivo continua na
 * tela, com nome, tamanho e o botão de salvar. O que ele perde é a figura.
 *
 * `TooManyPixels` é o teto que o de bytes não dá (11/11/2026): um arquivo de
 * poucos megabytes pode declarar dezenas de milhares de pixels de lado, e
 * aberto pediria gigabytes a esta janela. As medidas e o máximo entram no
 * título, como o máximo do `TooBig` (`fraseDePrevia`).
 */
const PREVIAS = {
  TooBig:
    "O arquivo é grande demais para a prévia.\n" +
    "Salve-o e abra no seu sistema, fora daqui.",
  TooManyPixels:
    "A imagem é grande demais para a prévia.\n" +
    "Salve-a e abra no seu sistema, fora daqui.",
  Unreadable:
    "Esta imagem não abriu e pode estar corrompida.\n" +
    "Ele pode estar estragado. Continua aqui para você salvar.",
  NotAPicture:
    "Não há prévia para este tipo de arquivo.\n" +
    "Ele continua aqui, com nome e tamanho, para salvar.",
  DidNotArrive: "A prévia não chegou.",
};

/**
 * A frase de uma prévia que não virou figura.
 *
 * `Disagrees` é montada e não fixa, porque as duas metades da discordância são
 * o conteúdo: o que o arquivo **disse** que era e o que os primeiros bytes dele
 * **são**. Uma frase genérica aqui mandaria a pessoa tentar de novo, e tentar
 * de novo é a coisa errada a fazer com um arquivo que se apresentou como uma
 * coisa e é outra.
 */
function fraseDePrevia(previa) {
  const razao = previa?.refusal;
  const nome = razao?.kind;
  if (nome === "Disagrees") {
    const achado = previa.found
      ? `o começo dele é de um arquivo «${previa.found}»`
      : "o começo dele não é de imagem nenhuma";
    return (
      "O tipo deste arquivo não corresponde ao nome.\n" +
      `Ele chegou inteiro, se apresentou como «${previa.claimed}», e ${achado} ` +
      "— continua aqui, para salvar."
    );
  }
  // O número entra no título, e não numa linha nova. Uma terceira linha é a
  // redação que esta tela acabou de perder, e o máximo é justamente o que
  // qualifica o «grande demais» — ele pertence à frase que o diz.
  if (nome === "TooBig" && typeof razao.limit === "number") {
    return PREVIAS.TooBig.replace(".\n", `: o máximo é ${emBytes(razao.limit)}.\n`);
  }
  // As medidas e o máximo, pela mesma razão: «pixels demais» sem número não
  // diz a ninguém quanto a imagem tem nem quanto caberia.
  if (nome === "TooManyPixels" && [razao.width, razao.height, razao.limit].every((n) => typeof n === "number")) {
    const megapixels = Math.round(razao.limit / 1e6);
    return PREVIAS.TooManyPixels.replace(
      ".\n",
      `: ela tem ${razao.width} × ${razao.height} pixels, e o máximo é ${megapixels} megapixels.\n`,
    );
  }
  return PREVIAS[nome] ?? `Não foi possível mostrar a prévia deste arquivo.\nEle continua aqui para você salvar. (${nome})`;
}

/**
 * A frase de uma recusa de anexo.
 *
 * `TooLarge` chega com o limite dentro, porque «grande demais» sem número manda
 * a pessoa tentar de novo com um arquivo que também é grande demais. Ele entra
 * no título, e não numa linha nova: é o que qualifica o «demais».
 */
function fraseDeAnexo(razao) {
  if (razao && typeof razao === "object") {
    const nome = Object.keys(razao)[0];
    const base = ANEXOS[nome];
    if (!base) return `O servidor recusou o arquivo por um motivo que esta versão não conhece.\nAtualize o SEELE e tente de novo. (${nome})`;
    if (nome === "TooLarge" && typeof razao[nome]?.limit === "number") {
      return base.replace(".\n", `: o limite é ${emBytes(razao[nome].limit)} por arquivo.\n`);
    }
    return base;
  }
  return ANEXOS[razao] ?? `O servidor recusou o arquivo por um motivo que esta versão não conhece.\nAtualize o SEELE e tente de novo. (${razao})`;
}

/**
 * Uma taxa em bits por segundo do jeito que alguém lê uma: em kbps, com o
 * ponto dos milhares e, se pedidas, `casas` decimais depois da vírgula.
 * `6480000` vira `6.480 kbps`; com uma casa, `4000400` vira `4.000,4 kbps`.
 *
 * Os separadores escritos à mão, e não `toLocaleString`: a frase é desta casa,
 * e o número não pode mudar de forma com a língua do sistema de quem lê. `null`
 * quando o valor não é um número — e quem chama escreve a frase sem ele.
 */
function emKbps(bps, casas = 0) {
  const numero = Number(bps);
  if (!Number.isFinite(numero) || numero <= 0) return null;
  const [inteira, fracao] = (numero / 1000).toFixed(casas).split(".");
  const milhares = inteira.replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  return fracao ? `${milhares},${fracao} kbps` : `${milhares} kbps`;
}

/**
 * Duas taxas em kbps, para pôr lado a lado, que **nunca saem iguais quando são
 * diferentes** (M-6 da rodada 1 do lote I-b).
 *
 * Inteiros quando bastam. Dois valores a menos de 500 bps um do outro
 * arredondavam para o mesmo número, e a frase dizia «pede 4.000 kbps, e envia
 * cerca de 4.000 kbps» sobre números que não eram iguais. Então ganham casas
 * decimais, uma de cada vez, até se separarem — com três, o kbps é o bps
 * exato. Iguais de verdade saem iguais.
 */
function doisEmKbps(a, b) {
  let par = [emKbps(a), emKbps(b)];
  for (let casas = 1; casas <= 3; casas += 1) {
    if (par[0] === null || par[1] === null || par[0] !== par[1] || Number(a) === Number(b)) {
      break;
    }
    par = [emKbps(a, casas), emKbps(b, casas)];
  }
  return par;
}

/**
 * Um número de bytes do jeito que alguém lê um.
 *
 * Binário, como o teto que quem hospeda escolheu: dizer «1 GB» para 2^30 seria
 * mentir sobre o número que a pessoa digitou.
 */
function emBytes(bytes) {
  const GIB = 1024 * 1024 * 1024;
  const MIB = 1024 * 1024;
  const KIB = 1024;
  if (bytes >= GIB) return `${(bytes / GIB).toFixed(1)} GB`;
  if (bytes >= MIB) return `${(bytes / MIB).toFixed(1)} MB`;
  if (bytes >= KIB) return `${Math.round(bytes / KIB)} KB`;
  return `${bytes} B`;
}

/**
 * As mensagens de apps mais novos que o servidor desta janela pulou (a P12 do
 * plano F1b), para a seção ESTE SERVIDOR das configurações.
 *
 * **O zero também é dito**, e não escondido: uma linha que só aparece quando
 * há problema deixa quem hospeda sem saber se o número existe. E o número
 * vem com o que fazer, porque saber sem dizer o remédio é contar pela metade.
 * Sem «linha» e sem «protocolo»: para pessoas, é a versão do SEELE.
 */
function fraseDasMensagensDeAppsMaisNovos(mensagens, sessoes) {
  const titulo = "Mensagens de versões mais novas do SEELE";
  if (!mensagens) return `${titulo}: 0`;
  const emSessoes = `${sessoes} ${sessoes === 1 ? "conexão" : "conexões"}`;
  return (
    `${titulo}: ${mensagens} em ${emSessoes}.\n` +
    "Quem usa um SEELE mais novo está mandando o que esta versão não entende; " +
    "atualizar o SEELE daqui resolve."
  );
}

// ------------------------------------------- a sala pessoal (F7, 23 a 29)
//
// As frases de quem recebe ligações pelo SEU CÓDIGO (spec de 23/09, «Erros e
// frases», «Quem recebe»). O Rust manda enums (`sala::EstadoDaSala`,
// `sala::Registro`, `sala::FalhaDaSala`, `sala::FalhaAoAtender`,
// `sala::FalhaNaAgenda`) e o desfecho do toque numa palavra; a frase é daqui.
// O guarda `toda_variante_da_sala_pessoal_tem_frase` confere cada nome contra o
// Rust. As que não têm nada a dizer estão com `null`, de propósito: a sala
// subindo, o código esperando a primeira resposta do ponto, o código achável.
//
// Só o desktop lê isto: o navegador não tem sala, e as peças dela levam
// `data-sala-pessoal`, que as duas cascas do navegador escondem.

const SALA_PESSOAL = Object.freeze({
  /** O nome que a pessoa lê, o mesmo da lista SÓ NO APP DO SEELE da F8. */
  nome: "Receber ligações pelo seu código",

  /** `EstadoDaSala`: o que a linha da sala diz; `NoAr` diz pelo registro. */
  estado: Object.freeze({
    Subindo: null,
    Desligada: "Ligações pelo seu código desligadas",
    NoAr: null,
    Falhou: null,
  }),

  /** `FalhaDaSala`: por que a sala não subiu. */
  falhou: Object.freeze({
    PortaOcupada:
      "Ligações pelo código paradas: a porta 8385 está em uso, talvez por outro SEELE aberto neste computador.",
    IdentidadeIndisponivel:
      "Ligações pelo código paradas: o SEELE não conseguiu abrir a sua identidade neste computador.",
    // A sala sobe com o app: fechá-lo e abrir de novo é a nova tentativa.
    NaoSubiu:
      "Ligações pelo código paradas: o recebimento de ligações não ligou. Feche e abra o SEELE para tentar de novo.",
  }),

  /**
   * `Registro`: se quem liga pelo código acha este computador. A frase é
   * «SEU CÓDIGO NÃO ESTÁ ACHÁVEL AGORA» e o motivo (`fraseDaSala`).
   */
  naoAchavel: "Quem liga pelo seu código não encontra você agora",
  registro: Object.freeze({
    SemPonto:
      "o serviço de encontro está desligado neste computador, e só quem está na mesma rede chega até você",
    Esperando: null,
    Registrado: null,
    // O sinal diz para que lado: positivo, o relógio daqui está adiantado.
    RelogioTorto: (diferencaS) => {
      const minutos = Math.max(1, Math.round(Math.abs(diferencaS) / 60));
      const lado = diferencaS > 0 ? "adiantado" : "atrasado";
      return `o relógio deste computador está ${minutos} min ${lado}. Acerte o relógio, e o código volta a ser achado`;
    },
    // O motivo como o fio o escreve (`Motivo::texto`).
    Recusado: Object.freeze({
      velho: "outro computador com a sua identidade passou a receber as ligações no lugar deste",
      cheio: "o serviço de encontro está cheio agora",
      taxa: "a sua rede fez pedidos demais ao serviço de encontro, e ele volta a aceitar em instantes",
      relogio: "o relógio deste computador está fora da hora",
    }),
    CookieRecusado:
      "a sua internet usa mais de um endereço ao mesmo tempo, e o serviço de encontro não consegue confirmar você (tente outra rede)",
    SemResposta:
      "o serviço de encontro não respondeu. Ele pode estar fora do ar, ou ser de uma versão anterior",
    // Conta SEELE, decisão M: vale o último aparelho que ligou «receber».
    OutroAparelho:
      "suas ligações estão chegando em outro aparelho seu, o último que passou a receber. Para receber neste, desligue e ligue «Receber ligações» aqui",
  }),

  /**
   * O firewall do Windows sem a regra deste SEELE (D-sala-1): a frase do Rust
   * vem antes desta, que diz para que serve a 8385.
   */
  firewall:
    "A porta 8385 é por onde quem liga pelo seu código entra. Sem liberar essa porta no firewall do Windows, quem liga de fora da sua rede pode não chegar.",
  abrirAPorta: "Permitir conexões de fora",

  /** A faixa `#toque`: o apelido entre aspas, porque é o que a pessoa diz. */
  ligando: ({ apelido, codigo, nome_na_agenda: nome }) => {
    const quem = nome ? `${nome} («${apelido}»)` : `«${apelido}»`;
    return `${quem} · ${codigo} está ligando`;
  },
  /**
   * A mesma faixa com uma ligação em curso (ADR 0068): quem recebe já está na
   * própria sala, e atender põe quem liga na mesma ligação.
   */
  ligandoNaConversa: ({ apelido, codigo, nome_na_agenda: nome }) => {
    const quem = nome ? `${nome} («${apelido}»)` : `«${apelido}»`;
    return `${quem} · ${codigo} quer entrar na ligação em curso`;
  },
  atenderNaConversa: "Adicionar à ligação",
  /**
   * Atendido, e não coube: a ligação já tem o teto de pessoas, contando quem
   * recebe (`TETO_DA_LIGACAO`, ADR 0059). Quem ligava lê «a ligação está cheia».
   */
  conversaCheia: ({ apelido, nome_na_agenda: nome }) => {
    const quem = nome ? `${nome} («${apelido}»)` : `«${apelido}»`;
    return `A ligação está cheia (limite de 6 pessoas): ${quem} não entrou. Alguém precisa sair antes.`;
  },
  semSom: "Sem som de toque: nenhuma saída de som abriu, então esta faixa é o único aviso da ligação.",
  atenderSaiDe: (daqui) => `Ao atender, você sai de ${daqui}`,
  naoEntrou: "Você atendeu, mas a ligação não abriu neste computador. Tente de novo.",
  tentarDeNovo: "Tentar de novo",
  encerrada: "A ligação foi encerrada: você não conseguiu entrar na sua sala, e ninguém ficou lá sozinho.",

  /** `FalhaAoAtender`. */
  aoAtender: Object.freeze({
    SemSala: "Você não está recebendo ligações agora",
    JaParou: "Essa ligação já parou de tocar",
  }),

  /** O bloco SEU CÓDIGO da entrada: a verdade da sala, sem promessa a mais. */
  codigo: Object.freeze({
    recebendo: "Recebendo ligações.",
    procurando: "Conferindo se dá para achar você…",
    subindo: "Iniciando o recebimento de ligações…",
    desligada: "Ligações pelo código desligadas.",
    falhou: "Ligações pelo código paradas.",
    // No navegador (2.0.7): sem tom de erro. A página recebe pelo código pelo
    // ponto de encontro (ADR 0068); sem ele, as conversas pelos servidores
    // seguem, e a página tenta de novo sozinha (`pessoal-web-entrada.js`).
    falhouNoNavegador: "Agora ninguém consegue ligar para você pelo código nesta página. Seus amigos continuam falando com você pelos servidores.",
    tentarReceberDeNovo: "Tentar receber de novo",
    semNoticia: "Conferindo o recebimento de ligações…",
  }),

  /** `FalhaNaAgenda`. */
  naAgenda: Object.freeze({
    CodigoInvalido: "O código tem um erro de digitação",
    SeuCodigo: "Este é o seu próprio código: não dá para se adicionar aos amigos",
    NaoGravou: "A lista de amigos não foi salva. O motivo está no seele.log.",
  }),

  /** A lista de AMIGOS da entrada (0.17): sem presença, que não há de onde saber. */
  amigos: Object.freeze({
    vazia: "Sem amigos.",
    ligar: "Ligar",
    adicionar: "Adicionar amigo",
    adicionarAosAmigos: "Adicionar aos amigos",
    jaAmigo: "Já é seu amigo",
    tirar: "Remover dos amigos",
    bloqueado: "Desbloqueie na Agenda para ligar.",
    // O que tirar dos amigos faz, e o que NÃO faz.
    tirarDiz: "",
    ligarA: (quem) => `Ligar para ${quem}`,
    tirarDe: (quem) =>
      `Remover ${quem} dos amigos`,
  }),

  /** O desfecho de um toque, dito quando a faixa some. */
  desfecho: Object.freeze({
    atendida: "Ligação atendida",
    recusada: "Ligação recusada",
    ninguem_atendeu: "Ligação perdida",
    caiu_antes: "A pessoa desligou antes de você atender",
    cheia: "A ligação está cheia (limite de 6 pessoas)",
    sala_fechou: "Sua sala de ligações fechou",
  }),
});

/**
 * A frase da linha da sala, ou `null` quando não há o que dizer.
 *
 * Um estado que a casca não conhece também é `null`: a peça fica escondida, e
 * não mostra um estado que esta versão não sabe ler.
 */
function fraseDaSala(estado) {
  switch (estado?.estado) {
    case "Desligada":
      return SALA_PESSOAL.estado.Desligada;
    case "Falhou":
      return SALA_PESSOAL.falhou[estado.motivo] ?? null;
    case "NoAr": {
      const registro = estado.registro ?? {};
      let motivo = SALA_PESSOAL.registro[registro.registro] ?? null;
      if (typeof motivo === "function") motivo = motivo(registro.diferenca_s ?? 0);
      if (motivo && typeof motivo === "object") motivo = motivo[registro.motivo] ?? null;
      return motivo ? `${SALA_PESSOAL.naoAchavel}: ${motivo}.` : null;
    }
    default:
      return null;
  }
}

/**
 * O que a sala pessoal faz AGORA, para o bloco SEU CÓDIGO da entrada. Ao
 * contrário de `fraseDaSala`, diz algo em todo estado: o código está na tela
 * mesmo com a sala desligada, e a pessoa precisa saber se ele recebe ligação.
 * Só afirma «recebendo» quando a sala está no ar E registrada; sem registro
 * diz o que é verdade (só quem está na mesma rede chega, ou ninguém).
 */
function fraseDoCodigo(estado) {
  switch (estado?.estado) {
    case "Subindo":
      return SALA_PESSOAL.codigo.subindo;
    case "Desligada":
      return SALA_PESSOAL.codigo.desligada;
    case "Falhou":
      if (typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI) return SALA_PESSOAL.codigo.falhouNoNavegador;
      return fraseDaSala(estado) ?? SALA_PESSOAL.codigo.falhou;
    case "NoAr": {
      const achavel = estado.registro?.registro === "Registrado";
      if (achavel) return SALA_PESSOAL.codigo.recebendo;
      const porque = fraseDaSala(estado);
      return porque ?? SALA_PESSOAL.codigo.procurando;
    }
    default:
      return SALA_PESSOAL.codigo.semNoticia;
  }
}

/**
 * **O link do navegador na porta de quem hospeda** (D-web-6), ao lado do
 * convite. O rótulo e o botão estão no `index.html`, como os do convite; aqui
 * fica o que muda com o link.
 *
 * A nota diz três coisas, e cada uma tem motivo: **para quem** é (quem entra
 * sem o app, e no celular é este), porque os dois links levam ao mesmo
 * servidor e quem tem o app usa o de cima; **que é o mesmo convite**, porque um
 * convite de uso único dá uma entrada só, por qualquer dos dois; e **até
 * quando vale**, porque os certificados que ele nomeia vencem, e antes disso
 * o campo já traz o seguinte.
 */
const LINK_DO_NAVEGADOR = Object.freeze({
  // `data` em dd/mm e `hora` em hh:mm, no relógio desta máquina.
  // **Na 0.17 o link do navegador não vence** (browser-signaling): o navegador
  // confere a impressão do servidor no DTLS, como o app, e não há mais
  // certificados curtos. A validade só é dita se o Rust ainda mandar uma.
  nota: (data, hora) =>
    "Para quem entra pelo navegador, sem o app — no celular, é este. É o mesmo convite de cima." +
    (data ? ` Vale até ${data}, às ${hora}; antes de vencer, este campo já mostra o próximo.` : ""),
  // `SemJanelas` era a validade dos certificados curtos da WebTransport, que
  // saíram na 0.17; fica a frase para um servidor anterior que ainda a mande.
  SemJanelas:
    "Sem link do navegador para este servidor. O convite de cima continua valendo.",
  // **Quem de fora entra pelo navegador** (D-web-7, saída C): o nome vem do
  // `AlcanceDoNavegador` do servidor, e a frase fica ao lado do botão. O
  // navegador não abre UDP e perde só o furo pelo ponto de encontro (o degrau
  // 4); nos outros degraus, alcança quem o convite alcança. O link nunca se
  // esconde: quem está na mesma rede entra por ele em todos os casos.
  alcance: Object.freeze({
    Alcanca: () => "Quem tiver este link entra pelo navegador de qualquer rede, como pelo convite.",
    // A única que diz o que fazer, porque é a única que tem conserto de quem
    // hospeda e que o convite de cima não acusa: ele entra pelo ponto de
    // encontro, e o navegador não.
    // **Na 0.17 o navegador também passa pelo ponto de encontro** (D7, o
    // CHAMA pelo HTTPS do ponto): quem está fora entra como pelo convite, e o
    // caminho pode não abrir entre duas redes do tipo que muda o endereço.
    SoPeloEncontro: (porta) =>
      "Quem está fora da sua rede entra pelo serviço de encontro, como pelo convite.\n" +
      "Em algumas redes (celular, empresa), a conexão pode não abrir. " +
      `Para garantir, libere a porta ${porta} no roteador (tipo UDP), ou ligue nele o IPv6, se a sua operadora oferecer.`,
    SoNaRede: () => "Este link, como o convite, só funciona na sua rede.",
    // Só 127.0.0.1: o navegador de outro aparelho não chega, nem na sua rede.
    SoEstaMaquina: () => "Este link, como o convite, só funciona neste computador.",
    NaoSeSabe: () =>
      "Este link pode não funcionar fora da sua rede.\n" +
      "O roteador pode bloquear a entrada. Teste com alguém de fora da sua rede antes de contar com ele.",
  }),
});

/**
 * **O link curto na porta de quem hospeda** (ADR 0069): `https://<origem>/#` e
 * o código do servidor, para mandar numa conversa. Ele vem primeiro, e o link
 * do navegador fica logo abaixo como reserva. O rótulo e o botão estão no
 * `index.html`; aqui, o que muda com ele.
 */
const LINK_CURTO = Object.freeze({
  // O título da reserva, com o convite e o link do navegador completos logo
  // abaixo (emenda de 30/11/2026: com link curto, as linhas de cima são as
  // curtas).
  reserva: "Se o convite ou o link do navegador acima não abrir, mande um destes, que são mais longos e abrem por outro caminho:",
  // O código sozinho, para ditar ou digitar no SEELE.
  codigo: (codigo) => `Código do servidor: ${codigo}. Dá para ditar, ou digitar no SEELE.`,
  // Debaixo do campo do código, na configuração (o código já está no campo).
  ondeDigitar: "Quem recebe o código pode digitá-lo em «Adicionar um servidor», no SEELE. Dá para ditar.",
  // Sem link curto, uma linha só, discreta: o convite e o link do navegador,
  // completos, continuam nas linhas de cima.
  ForaDoPontoPadrao: "Para este servidor, o convite e o link do navegador acima são os únicos: não há versões mais curtas.",
});

/**
 * O que a porta escreve junto do link do navegador: o aviso de quem entra por
 * ele e a nota de até quando vale. `link` é a resposta do `link_do_navegador`
 * (`{ alcance, porta, ate }`), e `data`/`hora` a validade já escrita no relógio
 * desta máquina. Um alcance que esta casca não conhece cai no «não se sabe»,
 * que é o que ele é: a casca não sabe.
 */
function fraseDoLinkDoNavegador(link, data, hora, alcanceDoConvite = null) {
  // Um servidor só em 127.0.0.1 não alcança nem a sua rede, diga o link o que
  // disser: «só na sua rede» ao lado de «só nesta máquina» é uma contradição.
  const qual = alcanceDoConvite === "SoEstaMaquina" ? "SoEstaMaquina" : link.alcance;
  const aviso = LINK_DO_NAVEGADOR.alcance[qual] ?? LINK_DO_NAVEGADOR.alcance.NaoSeSabe;
  return { aviso: aviso(link.porta), nota: LINK_DO_NAVEGADOR.nota(data, hora) };
}

// ---------------------------------------------- as cascas do navegador (P10)
//
// As frases da casca do celular e da casca larga (F8; o spec da F8, §13, e a
// matriz de paridade). Os scripts delas não escrevem frase nenhuma: o
// `tests/celular.rs` confere. O desktop não lê nada daqui.

/** Para onde vai quem quer o app do SEELE (decisão da orquestradora, 09/10). */
const PAGINA_DO_APP = "https://get.seele.sh/#baixar";

/**
 * A página de apoio (GitHub Sponsors e Pix), no mesmo site. Lá e não no app:
 * a chave Pix e o QR mudam sem que ninguém precise de uma versão nova.
 */
const PAGINA_DE_APOIO = "https://get.seele.sh/#apoie";

/**
 * O aviso de fone no navegador (P9; matriz, achado E-6).
 *
 * O do desktop diz que o SEELE não cancela eco, o que no navegador conta só
 * metade: a voz pede o `echoCancellation` do navegador. **Mas pedir não é
 * cancelar**, e isso não foi medido (F4, 09/10): a voz do SEELE toca pelo Web
 * Audio, e não por um `RTCPeerConnection`, e se o cancelador do navegador usa
 * essa saída como referência varia por motor. Dizer «cancela» sem a medida
 * convenceria a tirar o fone justamente quem faz o outro lado ouvir a própria
 * voz. Até a medida da F4 (a 3.3 dela), a frase pede o fone sem afirmar o que o
 * navegador faz.
 */
/**
 * O microfone que o navegador só deu SEM o cancelamento de eco: a faixa com ele
 * chegou encerrada, e o motor abriu sem (`semEcoPorque`, voz-web.js). A pessoa
 * precisa saber o que fazer, e não o porquê técnico.
 */
const SEM_CANCELAMENTO_DE_ECO =
  "Microfone sem cancelamento de eco.";

const AVISO_DE_FONE_CELULAR = "";

/**
 * O aviso do microfone por voz, no celular: nenhum.
 *
 * O do desktop (`AVISO_DO_MICROFONE_POR_VOZ`) manda trocar para SEGURAR TECLA, e
 * o celular não tem tecla; o padrão dele já era a voz desde a F8, e o botão do
 * microfone fica na faixa de voz, sempre à vista. Vazia, a faixa não acende.
 */
const AVISO_DO_MICROFONE_POR_VOZ_NO_CELULAR = "";

/**
 * O que só o app do SEELE faz, a lista canônica da matriz: a mesma nas duas
 * cascas, e só o aparelho que não repassa a tela muda de nome. O terceiro campo
 * põe o link para baixar o app ao lado da frase.
 */
const SO_NO_APP_DO_SEELE = (aparelho) => Object.freeze({
  hospedar: ["Hospedar um servidor", "Disponível só no app do SEELE, instalado num computador.", true],
  portaria: ["Quem entra no seu servidor", "Disponível só no app do SEELE do dono do servidor: aprovar pedidos, a senha e os convites."],
  mods: ["Instalar e ligar mods", "Disponível só no app do SEELE do dono do servidor: instalar, ativar, desativar e aplicar mods."],
  pacotes: ["Pacotes de mod", "Disponível só no app do SEELE."],
  codigo: ["Ligar por código", "Disponível só no app do SEELE."],
  receber: ["Receber ligações pelo seu código", "Disponível só no app do SEELE."],
  versoes: ["Várias versões instaladas", "O navegador abre a versão que o link pede. Guardar e abrir outras versões: disponível só no app do SEELE."],
  telaEntrePessoas: ["A tela entre pessoas", `No navegador, a tela de quem transmite vem só pelo servidor: ${aparelho} não a repassa a ninguém.`],
});

/**
 * O que acontece com as conversas quando um servidor de outra versão abre noutra
 * janela do SEELE: uma frase só, para as três telas que a dizem.
 */
const CONVERSAS_NAO_PASSAM = "O que você escreveu aqui não aparece lá, e o que estiver lá não aparece aqui.";

/** O link de um servidor antigo: uma frase só, no cartão do link e na falha. */
const SERVIDOR_ANTIGO = Object.freeze({
  titulo: "Este link é de um servidor antigo",
  corpo: "Abra no app do SEELE.",
});

const FRASES_DO_CELULAR = Object.freeze({
  ferramentas: Object.freeze({
    autores: "Para quem escreve MODs",
    guia: "Guia para autores",
    detalheGuia: "O que um MOD pode mudar em cada parte · só leitura",
    resumo: "O MOD descreve o que vai aparecer. O SEELE desenha os controles. Abrir este guia não instala nem liga nada.",
    leitura: (origem) => `${origem} · só leitura`,
    voltarPara: (pagina) => `Voltar para ${pagina}`,
    avisoGuia: "Os exemplos mostram as versões do computador e do celular. Uma ferramenta exclusiva do computador não roda no celular.",
    guiaRotulo: "Partes da interface",
    guiaAntes: "O que a pessoa vê",
    guiaDepois: "O que o MOD pode mudar",
    partes: [
      ["Trilho e navegação", "A pessoa encontra a ferramenta", "O servidor pode acrescentar uma entrada que abre uma ferramenta. Início, troca de servidor, Amigos e Você continuam no trilho.", "Canais de texto", "Uma entrada do MOD junto dos canais"],
      ["Cabeçalho do servidor", "A identidade do servidor", "O nome e a imagem são do servidor. Um tema pode dar cor ao cabeçalho. O selo da conexão continua visível.", "Nome e imagem", "Cores do tema"],
      ["Salas de voz", "A sala continua reconhecível", "O MOD pode acrescentar informações à sala. O SEELE mantém a entrada e informa onde você está.", "Sala e participantes", "Placar da rodada"],
      ["Chamada", "A pessoa conserva os controles", "Um painel pode acompanhar a sala. Microfone, som, alertas e saída continuam sob controle do SEELE.", "Participantes", "Painel da sala"],
      ["Conversa", "O texto continua legível", "Um MOD pode decorar o cabeçalho e oferecer ações. O texto e a autoria das mensagens continuam os mesmos.", "Nome do canal", "Cabeçalho com tema"],
      ["Ficha da pessoa", "A identidade fica visível", "Uma ação ou um detalhe pode aparecer na ficha. O perfil da pessoa continua identificável.", "Nome e retrato", "Uma ação na ficha"],
      ["Início", "O tema fica no servidor", "Cada servidor tem suas próprias ferramentas. A aparência de um servidor não muda a lista de lugares do aparelho.", "Lugares", "Os mesmos lugares"],
      ["Janelas e folhas", "O SEELE mantém a saída", "Um MOD pode pedir uma janela. O SEELE identifica a origem e dá um caminho para fechar.", "Conversa", "Folha com a origem do MOD"],
    ],
    antes: "Antes",
    exemplo: "Exemplo com MOD",
    instalados: "Instalados",
    mais: "Mais",
    fora: "Em outra plataforma",
    pc: "Pelo computador",
    abrirNoApp: "Abra este servidor no aplicativo do computador para usar esta ferramenta. A conversa e a voz continuam disponíveis aqui.",
    abrirNoNavegador: "Abra este servidor no navegador para usar esta ferramenta.",
    peloApp: "só funciona no app",
    titulo: "Jogos e ferramentas",
    aba: (servidor) => servidor ? `MODs · ${servidor}` : "MODs",
    vazioOriginal: "Nenhum mod instalado neste computador",
    semPacotes: "Nenhum MOD instalado neste aparelho.",
    detalhe: "Ver detalhes",
    convite: "Este servidor usa MODs",
    imagem: "Arraste a imagem ampliada ou use a pinça para mudar o zoom.",
  }),
  // **O que o celular diz quando não alcança o servidor** (sessao-android, 3).
  // A frase do desktop nomeia as duas máquinas que podem calar o caminho (a
  // permissão de rede local, a porta no roteador), e é certa para quem
  // hospeda; no celular quem lê quase sempre é quem foi convidado, e não tem
  // roteador nem porta a conferir. O diagnóstico continua a um toque, no
  // TESTAR A CONEXÃO logo abaixo, que leva o caminho inteiro ao dono.
  semResposta: "O servidor não respondeu.\nEle pode estar desligado agora. Tente de novo daqui a pouco; se continuar, avise o dono do servidor.",
  // **Os dados deste aparelho** (`avisos_dos_dados_locais`): a frase para
  // gente, e o caminho do arquivo só em «Detalhes técnicos», fechado.
  dadosLocais: Object.freeze({
    recuperados: "Alguns dados deste aparelho estavam incompletos e foram refeitos pela cópia de segurança. Nada se perdeu.",
    preservados: "Alguns dados deste aparelho não abriram. Eles foram guardados como estavam: não desinstale o app antes de recuperá-los.",
    detalhes: "Detalhes técnicos",
  }),
  // A tela do fim, no celular (design-celular, D8).
  fim: Object.freeze({ voltarAoInicio: "Voltar ao início", entrarDeNovo: "Entrar de novo" }),
  // **O trilho de lugares e o Início do protótipo** (2.0.7, marco 2; decisão
  // do Alexandre de 11/12: «o protótipo manda»). Só o que o protótipo do
  // celular escreve (`portfolio-design-2026-12-11/celular/app.js` e
  // `folhas.js`), na mesma palavra; o resto vem das frases de sempre.
  trilho: Object.freeze({
    lugares: "Lugares",
    inicio: "Início",
    novo: "Novo",
    novoServidor: "Novo servidor",
    amigos: "Amigos",
    voce: "Você",
    voceRotulo: "Você: perfil e ajustes",
    servidoresAbertos: "Servidores abertos",
    sessaoAberta: "Sessão aberta",
    suaChamada: (sala) => `Sua chamada · ${sala}`,
    // A linha de um servidor fechado, como a do protótipo («Da sua conta · sem
    // imagem · visto há 2 dias»): cada parte só quando é verdade.
    daSuaConta: "Da sua conta",
    semImagem: "sem imagem",
    vistoHa: (n, unidade) => {
      if (unidade === "agora") return "visto agora há pouco";
      const nomes = { dia: ["dia", "dias"], hora: ["hora", "horas"], minuto: ["minuto", "minutos"] }[unidade];
      return `visto há ${n} ${n === 1 ? nomes[0] : nomes[1]}`;
    },
    sobreOServidor: (partes) => partes.join(" · "),
    ver: "Ver",
    entrarPorConvite: "Entrar por convite",
    entrarPorConviteSub: "Código, endereço ou link",
    hospedar: "Hospedar",
    hospedarExplica: "Hospedar fica no computador: o servidor roda na máquina de quem hospeda. No celular, você entra pelo convite e guarda os servidores aqui.",
    comoHospedar: "Como hospedar",
    comoHospedarSub: "O que fazer no computador",
    // A folha «Novo servidor»: o `+` de sempre (`#entrar-mais`), vestido de folha.
    conviteRotulo: "Convite, endereço ou código",
    conviteDica: "Cole o link inteiro, um endereço, o código do servidor ou o código de uma pessoa (para ligar).",
    conferirConvite: "Conferir convite",
    entrarEm: (nome) => `Entrar em ${nome}`,
    criarUmServidorSeu: "Criar um servidor seu",
    criarNota: "O servidor funciona num computador, que fica ligado enquanto as pessoas usam.",
    comoCriarNoComputador: "Como criar no computador",
    // A folha «Hospedar»: os passos no computador.
    passos: Object.freeze([
      "No computador, abra o SEELE e vá a Início › Hospedar.",
      "Dê um nome e escolha Criar e hospedar.",
      "Em Convidar, copie o convite e mande para o celular.",
    ]),
    amigosEscopo: "Sua agenda, neste aparelho",
    detalhesDoAmigo: (nome) => "Opções de " + nome,
    adicionarAosAmigos: "Adicionar aos amigos",
    codigoDaPessoa: "Código da pessoa",
    nomeNaAgenda: "Nome na sua agenda",
    seuPerfil: "Seu perfil",
    seuPerfilSub: "Nome, foto, cor, status e bio",
    ajustes: "Ajustes",
    ajustesSub: "Conta, áudio, aparência, avisos, MODs",
    conta: "Conta",
    contaSub: "entrar e sair",
    sobreEAjuda: "Sobre e ajuda",
    sobreEAjudaSub: "Palavras, teclas e apoio",
    fechar: "Fechar",
    voltar: "Voltar",
  }),
  // O microfone de quem joga no celular (design-celular, jornada 3;
  // `celular-microfone.js`). Sem jargão: «o celular desligou», e o porquê em
  // palavras de todo dia.
  microfone: Object.freeze({
    cortado: "O celular desligou seu microfone",
    motivos: Object.freeze({
      ligacao: "Por causa de uma ligação. Ele volta quando ela acabar.",
      "outro-app": "Outro app está usando o microfone.",
      sistema: "O sistema pausou o som. Volte ao SEELE para religar.",
      desconhecido: "Ele volta sozinho quando o celular deixar.",
    }),
    voltou: "Seu microfone voltou",
    continuou: (sala) => `Você continuou em ${sala}`,
    pedirTitulo: "O SEELE vai pedir o microfone",
    pedirCorpo: "É para as pessoas da sala ouvirem você. Dá para ficar no mudo quando quiser.",
    continuar: "Continuar",
    bloqueadoTitulo: "O microfone está bloqueado",
    bloqueadoCorpo: "Para falar, libere o microfone do SEELE nos ajustes do celular. Você também pode entrar só ouvindo.",
    abrirAjustes: "Abrir ajustes do celular",
    entrarOuvindo: "Entrar só ouvindo",
  }),
  // A tela cheia do celular é o cinema em CSS (a ponte recusa a Fullscreen API):
  // a saída é um botão sempre à vista, e não o Esc, que o iPhone não tem.
  cinema: Object.freeze({
    sair: "Sair da tela cheia", girar: "Vire o celular para ampliar.",
    deitar: "Deitar", retrato: "Em pé", proxima: "Próxima tela", parar: "Parar de assistir",
    // O selo da barra de cima do visualizador do protótipo (`celular-tela`).
    aoVivo: "Ao vivo",
    voltar: "Voltar à imagem", abrir: "Abrir em tela cheia", preparando: "Preparando…",
    indisponivel: "Ampliado na página; tela cheia indisponível neste navegador.",
  }),
  voz: Object.freeze({
    // Os nomes do protótipo aprovado (`main.tsx`, `ss-mobile-dock`): a primeira é a gaveta dos canais.
    abas: { servidor: "Canais", conversa: "Conversa", pessoas: "Pessoas", ajustes: "Ajustes" },
    secoes: "seções",
    mic: "Microfone",
    mudo: "Microfone desligado",
    mudoCurto: "Mudo",
    conexaoFraca: (servidor) => (servidor ? `${servidor} · Conexão fraca` : "Conexão fraca"),
    som: "Som",
    surdo: "Sem som",
    sair: "Sair",
    // Mostrar a tela, só no app nativo que pode (design-celular; t19c): o
    // pedido do sistema vem depois do toque, e o rótulo diz para quem vai.
    // No ar, o mesmo botão para (botao-tela-android); enquanto o aviso do
    // Android está aberto, ele espera a resposta da pessoa.
    tela: "Tela",
    mostrarTela: "Mostrar a sua tela para a sala",
    pararTelaCurto: "Parar",
    pararTela: "Parar de mostrar a sua tela",
    telaEsperando: "Esperando você responder ao aviso do celular",
    salaDeVoz: (nome) => `Sala de voz ${nome}`,
    // A chamada noutro servidor (Interface 2.0): a faixa diz onde, e o toque
    // leva até lá.
    salaDeVozEm: (nome, servidor) => `Sala de voz ${nome}, em ${servidor}`,
    abrirChamada: (nome) => `${nome}: abrir a chamada`,
    abrirChamadaEm: (nome, servidor) => `${nome}, em ${servidor}: ir até a chamada`,
    sairDaSala: "Sair da sala de voz",
    // O nome lido começa pela palavra que se vê no botão (WCAG 2.5.3).
    micAberto: "Microfone ligado. Tocar deixa no mudo.",
    micFechado: "Mudo. Tocar liga o microfone.",
    somLigado: "Som ligado. Tocar desliga.",
    somDesligado: "Som desligado. Tocar liga.",
    segure: "Segure",
    noAr: "Falando",
    segurarParaFalar: "Segure para falar",
    falandoSolte: "Falando. Solte para parar.",
    vozAoFalar: "O microfone liga sozinho quando você fala. Dá para mudar em Ajustes › Áudio.",
    fala: (quem) => `${quem} fala`,
    naSala: (n) => `${n} na sala`,
    // A linha de estado da CHAMADA, como no protótipo («3 na chamada»).
    naChamada: (n) => `${n} na chamada`,
    sinal: (n) => `sinal ${n}`,
    // Com o enlace caído (spec §2.5), no lugar de quem fala.
    reconectando: "Sem som. Reconectando…",
    recolher: "Recolher",
    recolherChamada: "Recolher a chamada e voltar à conversa",
    // **A barra «Sua chamada» do protótipo** (2.0.7, marco 3; `app.js`,
    // `renderBarra` e `renderControles`; `folhas.js`, `modos`, `camera` e
    // `compartilhar`). Recolhida: a sala, quem transmite e o microfone; a seta
    // abre os outros controles, e o Sair fica num lugar só.
    suaChamada: "Sua chamada",
    ligado: "Ligado",
    desligado: "Desligado",
    transmite: (quem) => `${quem} transmite`,
    telas: (n) => `${n} telas`,
    detalhe: (partes) => partes.filter(Boolean).join(" · "),
    voltarAChamada: (sala, detalhe) => `Sua chamada ${sala} ${detalhe}. Voltar à chamada`,
    camera: "Câmera",
    soNoComputador: "Só no computador",
    cameraSoNoComputador: "Por enquanto, ligar a câmera só pelo computador. No celular dá para ver a câmera dos outros.",
    modos: "Modos",
    modosDoMicrofone: "Modos do microfone",
    modoAoFalarExplica: "O microfone liga sozinho quando você fala",
    modoSegurarExplica: "O microfone liga só enquanto o dedo está em «Segure para falar»",
    modosNota: "Muda na hora. Sensibilidade, microfone e medidor ficam em Ajustes › Áudio.",
    compartilharTela: "Compartilhar tela",
    soAssistir: "Só assistir",
    compartilharOnde: "Aqui você pode assistir às telas da sala. Para compartilhar a sua, use o SEELE no computador, pelo app ou pelo navegador.",
    sairDaSalaCurto: "Sair da sala",
    controlesDaChamada: "Sua chamada",
    // **A chamada aberta do protótipo** (2.0.7, fatia E; `app.js`,
    // `renderChamada`, e `folhas.js`, `somTela`): a linha de quantos e do que
    // se transmite, os títulos «Na sala» e «Trocar de tela», e a folha do som
    // da tela, que aperta o Silenciar e o volume do palco de sempre.
    participantes: (n) => (n === 1 ? "1 participante" : `${n} participantes`),
    semTransmissao: "sem transmissão",
    naSalaTitulo: "Na sala",
    trocarDeTela: "Trocar de tela",
    escolherTela: "Escolha uma tela para assistir.",
    somDaTela: "Som da tela",
    silenciarATela: "Silenciar a tela",
    volumeDaTela: "Volume da tela",
    somDaTelaNota: "Só o som da transmissão. A voz das pessoas não muda.",
  }),
  servidor: Object.freeze({
    // O selo do topo (núcleo de confiança): o nome do servidor com o ponto da
    // cor do estado. O estado bom não é dito (como no desktop desde a 0.19.1);
    // os dois ruins continuam escritos, que são o aviso (design-celular).
    selo: (servidor, padrao) => {
      const nome = servidor || "Servidor";
      if (padrao === "Offline") return `${nome} · Sem conexão`;
      if (padrao === "Unverified") return `${nome} · Ainda não confirmado`;
      return nome;
    },
    ajustes: "Ajustes",
    aqui: "Você está aqui",
    comSenha: "Pede senha",
    lotada: "Cheia",
    mudo: "Mudo",
    entrarMudo: (sala) => `Mudo: entrar em ${sala} sem microfone`,
    entrarNaChamada: "Entrar na chamada",
    entrarNaChamadaDe: (sala) => `Entrar na chamada: ${sala}`,
    mudoNaoRespondeu: "O botão «Mudo» não respondeu, e a entrada na sala não foi feita.",
    // A gaveta dos canais (protótipo aprovado, `main.tsx`): o X e o véu fecham.
    fecharCanais: "Fechar canais",
    fecharRetorno: "Fechar aviso da sala",
    canaisDeTexto: "Canais de texto",
    personalizarPerfil: "Tocar para mudar o seu perfil",
    // A tela do servidor sem abas (2.0.7, fatia B; protótipo `renderMapa`): as
    // ferramentas sob o nome, as salas com a espiada, e o voltar ao servidor.
    ferramentas: "Ferramentas do servidor",
    pessoas: "Pessoas",
    convidar: "Convidar",
    mods: "MODs",
    servidor: "Servidor",
    configuracoesDoServidor: "Configurações do servidor",
    detalhesDoMenu: {
      "menu-servidor-configuracoes": "Nome, imagem e banner",
      "menu-servidor-convidar": "Convite para entrar",
      "menu-servidor-cargos": "Cargos e permissões",
      "menu-servidor-moderacao": "Expulsar, banir ou mover",
      "menu-servidor-meus": "No Início",
      "menu-servidor-senha": "Este aparelho deixa de lembrar",
      "menu-servidor-sair": "A sessão se fecha neste aparelho",
    },
    salas: (n) => (n === 1 ? "1 sala" : `${n} salas`),
    procurarSalas: "Procurar salas",
    procurar: "Procurar",
    filtrarSalas: "Filtrar salas",
    minhaSala: "Minha sala",
    todasAsSalas: (n) => `Ver todas as ${n} salas`,
    resultadoSalas: (n, total) => `${n} de ${total}`,
    nenhumaSala: "Nenhuma sala com esse nome.",
    salaLotada: (sala, n, total) => `${sala} está cheia (${n} de ${total}).`,
    saiuDe: (sala) => `Você saiu de ${sala}.`,
    conectouA: (sala) => `Você se conectou a ${sala}.`,
    trocouDe: (antes, sala) => `Você saiu de ${antes} e se conectou a ${sala}.`,
    lugares: (n) => (n === 0 ? "Vazia" : n === 1 ? "1 pessoa" : `${n} pessoas`),
    cheiaCom: (n, limite) => `Cheia · ${n}/${limite}`,
    conectar: "Conectar",
    conectarA: (sala) => `Conectar a ${sala}`,
    verSala: "Ver sala",
    verSalaDe: (sala) => `Ver sala ${sala}`,
    espiando: (sala) => `Espiando · ${sala}`,
    naSala: (sala) => `Na sala · ${sala}`,
    lugaresDe: (n, limite) => `${n} de ${limite} lugares`,
    conectarMudo: "Conectar mudo",
    conectarMudoA: (sala) => `Conectar mudo a ${sala}, sem microfone`,
    renomear: "Renomear",
    voltarAo: (servidor) => `Voltar a ${servidor || "o servidor"}`,
    // A gestão das salas e dos canais na folha «Servidor» (2.0.7, fatia C;
    // protótipo `folhas.js`, «Salas e canais»): fora das linhas.
    salasECanais: "Salas e canais",
    salasECanaisSub: "Renomear e apagar",
    salasDeVoz: "Salas de voz",
    apagar: "Apagar",
  }),
  conversa: Object.freeze({
    escrever: (canal) => `Escrever em #${canal}`,
    anexar: "Anexar uma foto, um vídeo ou um arquivo",
    salaDe: (nome) => `Na sala · ${nome}`,
    paraEnviar: (tamanho) => `${tamanho} · pronto para enviar`,
    tirarAnexo: "Tirar o anexo",
    buscar: "Buscar",
    termo: "Palavra",
    canal: (nome) => `#${nome}`,
  }),
  folhas: Object.freeze({
    // A prévia do tema (D-estilo-1): o diálogo recolhido num selo do núcleo.
    verNaSessao: "Ver na conversa",
    seloDaPrevia: "Prévia visível só neste aparelho",
    voltarAoDialogo: "Voltar",
    senhaDaSala: "Senha da sala",
    pedeSenha: (sala) => `${sala} pede senha para entrar.`,
    senha: "Senha",
    entrar: "Entrar",
    agoraNao: "Agora não",
    fechar: "Fechar",
    mensagemDe: (quem, hora) => `${quem} · ${hora}`,
    // O título das folhas da conversa (2.0.7, fatia C; protótipo `folhas.js`).
    mensagem: "Mensagem",
    anexarEscopo: "Uma foto, um vídeo ou um arquivo",
    copiar: "Copiar o texto",
    responder: "Responder",
    editarMinha: "Editar minha mensagem",
    apagarMinha: "Apagar minha mensagem",
    remover: "Remover",
    removerDeOutro: "Remover a mensagem",
    podeModerar: "Você tem permissão para moderar mensagens.",
    sinal: "Qualidade da conexão",
    volume: (n) => `Volume desta pessoa: ${n}%`,
    volumeDe: (quem) => `volume de ${quem}`,
    moderar: "Moderar",
    verPerfil: "Ver perfil",
    anexar: "Anexar",
    midia: "Foto ou vídeo",
    arquivo: "Arquivo",
  }),
  ajustes: Object.freeze({
    ajustes: "Ajustes",
    voltarAosAjustes: "Voltar à lista de ajustes",
    inicio: "Início",
    voltarAoInicio: "Fechar os ajustes e voltar ao início",
    seuPerfil: "Seu perfil",
    conta: "Conta",
    entrarNaConta: "Entrar",
    editarPerfil: "Editar perfil",
    audio: "Áudio",
    avisos: "Avisos",
    mencoesELigacoes: "Menções e ligações",
    notasAvisos: "Com o SEELE em segundo plano, o aviso informa o que aconteceu e onde, sem mostrar o texto das mensagens. Vale só neste aparelho.",
    esteServidor: "Este servidor",
    // Os nomes do glossário do celular (design-celular): o que a pessoa vê.
    modsDesteServidor: "Jogos e ferramentas (mods)",
    seuPerfilAqui: "Seu perfil neste aparelho",
    seuNome: "Seu nome",
    // A frase do desktop sobre o nome (`tela-server.js`), dita sem
    // «identidade»: [servidor que reserva o nome, servidor que não reserva].
    nomeReservado: "Neste servidor, seu nome fica reservado para você: ninguém mais pode usá-lo.",
    nomeLivre: "Seu perfil fica neste aparelho e é o mesmo em todos os servidores. O nome que aparece pode mudar de um servidor para outro.",
    perfilAquiNota: "Seu perfil fica guardado neste aparelho. Se ele se perder, o SEELE cria outro, e cada servidor vai precisar liberar seus acessos de novo.",
    // **O que o celular não faz** (design-celular, 05/12, regra do dono): só
    // hospedar. Mostrar a tela depende do aparelho: o app de Android mostra
    // (a ponte diz `podeMostrarTela`, botao-tela-android), e aí a linha some;
    // no app do iPhone ainda não (a captura de outros apps é da conta paga da
    // Apple); o navegador do celular não deixa. Moderar, salas, canais,
    // cargos e MODs são do celular.
    foraDoCelular: "O que o celular não faz",
    foraDoCelularSub: "Criar um servidor seu",
    baixar: "Baixar o SEELE para computador",
    gruposFora: (plataforma, podeMostrarTela) => Object.freeze([
      ["No computador", Object.freeze({
        hospedar: ["Criar um servidor seu", "O servidor funciona num computador, que fica ligado enquanto as pessoas usam. Entrar, conversar, falar, moderar e cuidar das salas e dos canais dá pelo celular.", true],
      })],
      ...(podeMostrarTela ? [] : [["Neste celular", Object.freeze({
        tela: ["Mostrar a sua tela", plataforma === "ios"
          ? "No iPhone, o SEELE ainda não mostra a sua tela. A tela dos outros você vê normalmente."
          : "O navegador do celular não deixa mostrar a tela. A tela dos outros você vê normalmente."],
      })]]),
    ]),
    instalar: "Adicionar à tela inicial",
    instalarSub: "O SEELE com ícone próprio no celular, sem loja.",
    instalarAgora: "Instalar",
    instalarJaEsta: "O SEELE já está na tela inicial deste aparelho, e é por ela que você abriu.",
    instalarFeito: "Pronto: o SEELE está na tela inicial.",
    instalarDesistiu: "Nada foi instalado. Dá para tentar de novo quando quiser.",
    instalarNoIos: "No Safari, toque em Compartilhar e depois em «Adicionar à Tela de Início». O ícone abre o SEELE no Safari, onde a voz segue com a tela bloqueada.",
    instalarPeloMenu: "No menu do navegador, escolha «Instalar app» ou «Adicionar à tela inicial».",
    comoAbre: "Versão para computador",
    comoAbreSub: "Abrir o SEELE como no computador, na próxima vez.",
    abrirComoComputador: "Usar a versão para computador",
    pelaTela: "Automático pelo tamanho da tela",
    valeNaProxima: "Vale na próxima vez que a página abrir. Abrir de novo agora sai do servidor.",
    naoGuardou: "Este navegador não deixou guardar a escolha: a página continua abrindo pelo tamanho da tela.",
    sobre: "Sobre",
    // A camada dos cargos (G): quem pode o quê neste servidor, e por quê.
    cargos: "Quem pode o quê",
    // O diretório dos perfis (0.19): a folha com a grade de cartões.
    perfis: "Perfis",
    sairDoServidor: "Sair do servidor",
    segurarParaFalar: "Segurar para falar",
    // O modo VOZ, dito pelo que acontece (design-celular, D17).
    aoFalar: "Liga sozinho quando você fala",
    // A Aparência dita sem jargão (design-celular, D16): o tema e o contraste.
    temaNome: "Cores do SEELE",
    temaNota: "A escolha vale neste aparelho. Dentro de um servidor, um MOD de aparência pode mudar as cores.",
    opcoesDoTema: [["claro", "Claro"], ["escuro", "Escuro"], ["sistema", "Igual ao sistema"]],
    temaAutomatico: "Acompanha o modo do celular",
    temaSemGuardar: "A cor mudou por enquanto. Não foi possível guardar a escolha.",
    esteAparelho: "Este aparelho",
    aparelhoNota: "Instalação e recursos do aparelho",
    appInstalado: "Aplicativo instalado",
    cabecalhoCargos: "Quem pode o quê",
    ajudaDeUso: "Abra um convite em Novo e escolha Conectar na sala desejada. A barra Sua chamada leva você de volta à sala.",
    servicosNoCelular: "Use Novo para entrar num servidor. Para criar e hospedar um, abra o SEELE no computador.",
    versao: (v) => "SEELE " + v,
    ajuda: "Ajuda",
    recursosDoApp: "Neste aparelho",
    recursosNativos: "O aplicativo já está instalado. Para voltar ao início, toque na Chama no alto da tela.",
    recursosPagina: "Abra pelo ícone na tela inicial ou escolha a versão para computador.",
    secoes: {
      "secao-conta": "Entrar, servidores e amigos da conta",
      "secao-conta-web": "Entrar, servidores e amigos da conta",
      "secao-audio": "Microfone, modo e sensibilidade",
      "secao-aparencia": "Claro, Escuro ou igual ao sistema",
      "cel-secao-avisos": "Alertas sonoros e notificações",
      "secao-servidor": "Nome, imagem e banner",
      "secao-mods": "MODs",
      "secao-identidade": "Nome e onde o perfil fica guardado",
      "cel-secao-fora": "O que exige um computador",
      "cel-secao-casca": "Abrir como no computador",
      "cel-secao-instalar": "Usar pelo ícone do celular",
      "cel-secao-aparelho": "Instalação e recursos",
    },
    detalheCargos: "Funções e acessos no servidor",
    detalhePerfis: "Diretório do servidor",
    detalheSobre: "Palavras, teclas e apoio",
    detalheSaida: "O servidor continua guardado",
    palavraPessoa: "Buscar pessoa",
    semPessoas: "Nenhuma pessoa encontrada. Tente outro nome ou filtro.",
    contrasteNota: "Liga junto com o «Aumentar contraste» dos ajustes do celular.",
    // Na faixa de contexto de CONFIGURAÇÕES, no lugar do «segura ESPAÇO».
    modoSegurar: "o microfone liga só enquanto o dedo está em «Segure para falar»",
  }),
  // A entrada (Tarefa 10; spec §2.1): a tela de início, a «ENTRAR EM», a de
  // conectar e os desfechos. Os estados e os desfechos são os nomes da
  // `identidade-web.js` (F4); as frases vêm do protótipo aprovado e, no que ele
  // não cobria, da matriz (N-10, N-11, N-12 e a PA-53).
  entrada: Object.freeze({
    inicio: Object.freeze({
      // Remover da lista pede um segundo toque (design-celular, D13): o
      // primeiro troca a palavra, e ela volta sozinha se ninguém tocar.
      removerConfirmar: "Tocar para confirmar",
      removerConfirmarDe: (nome) => `Tocar para confirmar: tirar ${nome} da lista`,
      removerDe: (nome) => `Remover ${nome} da lista`,
      titulo: "Servidores deste aparelho",
      vazio: "Nenhum servidor salvo.",
      entrar: "Entrar",
      servidor: (versao) => `Servidor ${versao}`,
      // No lugar do ENTRAR, quando os hashes guardados do servidor venceram.
      linkVencido: "Link vencido",
      colar: "Colar um link",
      conversar: "Conversar por link",
      campoDoLink: "Link recebido",
      continuar: "Continuar",
      identidade: "Seu perfil mora neste navegador, neste aparelho.",
      hospedarRotulo: "Hospedar",
      hospedar: "Só no computador.",
    }),
    // O que o COLAR UM LINK recusa antes de abrir a «ENTRAR EM».
    // O código do servidor que não abre (ADR 0069): o título da «ENTRAR EM»;
    // o corpo é a frase do motivo (`fraseDoCodigoDoServidor`).
    codigoDoServidor: Object.freeze({
      titulo: "Este código de servidor não funciona",
    }),
    colado: Object.freeze({
      // As mesmas palavras do `connect` da casca larga (`RECUSA_ENDERECO_SOZINHO`,
      // em `ponte-web.js`), sem «chave» nem «conferir» (relato do dono, 29/11).
      soEndereco: Object.freeze(["Só o endereço não basta",
        "Para entrar pelo navegador, abra o link que o dono do servidor mandou."]),
      doApp: Object.freeze(["Este link abre só no app do SEELE",
        "Ele não abre no navegador. Abra-o no app, ou peça ao dono do servidor o link do navegador."]),
    }),
    entrarEm: Object.freeze({
      // A espera da aprovação (t6f): o formulário sai, e fica o que acontece.
      // Desde a 2.0.7 a espera é uma folha que bate sozinha a cada 15 s, como
      // a do desktop (`esperarNaFolha`), e o ENTRAR AGORA saiu.
      aoAprovar: (apelido) => apelido
        ? `Quando o dono aprovar, você entra como ${apelido}, sem pedir de novo.`
        : "Quando o dono aprovar, você entra sem pedir de novo.",
      titulo: "Entrar em",
      endereco: "Endereço do servidor",
      impressao: "Identificação do servidor",
      impressaoNota: "É a mesma que o SEELE do dono do servidor mostra. Quem atender com outra é recusado.",
      versao: "Versão",
      vale: "Validade do link",
      // O convite do protótipo aprovado (`main.tsx`, a tela de entrar pelo
      // link): a linha de cima, a frase de onde o servidor mora, a pergunta e
      // a caixa do navegador. O título continua com o endereço: antes de
      // conectar o app não sabe o nome do servidor.
      sobre: "Você recebeu um convite",
      // O título com o nome do servidor quando o link o traz (design-celular).
      tituloDe: (nome) => (nome ? `Entrar em ${nome}` : "Entrar no servidor"),
      naoEntrou: "Não deu para entrar",
      ondeMora: "Conversa por voz e por texto. Sem cadastro: basta um nome.",
      temConta: "Já tem conta no SEELE?",
      entrarNaConta: "Entrar na conta",
      detalhes: "Detalhes técnicos",
      pergunta: "Como você quer aparecer?",
      apelido: "Seu nome",
      apelidoAjuda: "É o nome que as pessoas do servidor vão ver.",
      noNavegador: "No navegador você entra por convite.",
      paraHospedar: "Para hospedar um servidor seu, use o app do SEELE no computador.",
      primeiraEntrada: "Sem conta, seu perfil fica guardado só neste aparelho.",
      entrar: "Entrar",
      // A senha do servidor, pedida depois de uma credencial recusada, é a
      // folha da entrada desde a 2.0.7, com as palavras do diálogo do app
      // (`FRASES_DA_SENHA_NA_ENTRADA`).
      agoraNao: "Agora não",
      servidores: "Servidores deste aparelho",
    }),
    // **O endereço novo do SEELE no navegador começa identidades novas.** Dita uma vez na tela de início, até a pessoa dispensar, sem prometer
    // migração: a identidade do navegador mora na origem, e a anterior não vem junto.
    novaOrigem: Object.freeze({
      titulo: "Sobre seu perfil",
      // A explicação fica no disclosure de identidade, fechado por padrão.
      detalhes: "Detalhes",
      ocultar: "Ocultar",
      linhas: Object.freeze([
        "Neste endereço, seu perfil é novo.",
        "Cargos e acessos ligados ao perfil anterior do navegador não vêm com ele.",
        "Quem administra o servidor pode aprovar você de novo, com um convite novo.",
        "O aplicativo de computador mantém o perfil próprio dele.",
      ]),
    }),
    // O botão do aviso da resposta na sessão: o mesmo dos avisos do pé ao lado
    // dele (o de fone e o do áudio, do desktop).
    dispensar: "dispensar",
    // A resposta do `navigator.storage.persist()` (ADR 0057), dita.
    persistencia: Object.freeze({
      concedida: "Este navegador guarda o seu perfil neste aparelho.",
      negada: "Este navegador pode apagar o seu perfil se faltar espaço. Instalado na Tela de Início, ele guarda.",
      "sem-suporte": "Este navegador não diz se guarda o seu perfil neste aparelho.",
    }),
    // Os estados da tentativa, antes do ENTRAR: [título, corpo].
    estados: Object.freeze({
      "armazenamento-indisponivel": Object.freeze({
        titulo: "O navegador não conseguiu abrir o seu perfil",
        corpo: "Toque em «Tentar de novo» antes de entrar. Nada foi perdido nem criado de novo.",
        tentar: "Tentar de novo",
      }),
      "numa-aba": Object.freeze({
        titulo: "Você está numa aba do navegador",
        comoInstalar: "Pôr o SEELE na tela inicial (opcional)",
        corpo: "Dá para usar assim. Se depois puser o SEELE na tela inicial, abra este link por lá.",
        passos: Object.freeze(["Se preferir instalar: Compartilhar, Adicionar à Tela de Início.", "Abra pelo ícone e cole este link antes de usá-lo nesta aba."]),
        copiar: "Copiar o link",
        copiado: "Link copiado. Cole na tela de início do SEELE instalado.",
        naoCopiou: "O navegador não deixou copiar. Copie o link da mensagem em que ele chegou.",
        instalar: "Instalar",
      }),
      vencido: Object.freeze({
        titulo: (data) => `Este link venceu em ${data}`,
        corpo: "Peça um link novo ao dono do servidor.",
      }),
      "servidor-0.15": Object.freeze({
        titulo: SERVIDOR_ANTIGO.titulo,
        corpo: SERVIDOR_ANTIGO.corpo,
      }),
      incompleto: Object.freeze({
        titulo: "O link está incompleto",
        corpo: "Copie-o de novo, inteiro, da mensagem original; se continuar assim, peça o link de novo.",
      }),
      "outra-origem": Object.freeze({
        titulo: "Este link é de outro endereço do SEELE no navegador",
        corpo: "Cada endereço guarda um perfil diferente: entrando pelo outro, você seria outra pessoa, sem os seus acessos daqui.",
      }),
      "ja-conhecido": Object.freeze({
        titulo: "Este aparelho já tem acesso a este servidor",
        corpo: "Você entra com o perfil que já tem aqui, e o convite não é usado.",
      }),
    }),
    // Os desfechos do ENTRAR que não abrem a sessão: [título, corpo].
    desfechos: Object.freeze({
      "preparacao-expirada": Object.freeze(["A entrada demorou demais",
        "A preparação da entrada demorou demais. Tente de novo nesta página."]),
      "armazenamento-indisponivel": Object.freeze(["O navegador não salvou o seu perfil",
        "A entrada parou para não perder o seu perfil. Mantenha esta página aberta e toque em «Entrar» de novo."]),
      "apelido-tomado": Object.freeze(["Este apelido já está em uso neste servidor",
        "Escolha outro. Se o apelido era seu, este aparelho perdeu o seu perfil: peça ao dono do servidor para liberar o apelido. O link continua valendo."]),
      // O servidor recusa igual o convite já usado e a senha errada (spec 08).
      // Desde a 2.0.7 quem pede a senha é a folha (`pedirASenhaNaFolha`), e
      // esta frase só fala onde não há folha: a recusa de um servidor da lista
      // que a identidade já não tem aberto.
      "segredo-recusado": Object.freeze(["O servidor não aceitou esta entrada",
        "Ou o servidor tem senha, ou este convite já foi usado. Peça ao dono do servidor a senha ou um link novo."]),
      "convite-vencido": Object.freeze(["Este convite venceu",
        "Peça um link novo ao dono do servidor."]),
      // O código do servidor (ADR 0069): quem respondeu não tem a chave que o
      // código promete. Encerra, como a chave que não confere.
      "codigo-nao-confere": Object.freeze(["Não foi possível confirmar o servidor deste código",
        "Sua senha e seu convite não foram enviados. Confira o código com quem te mandou, por um meio em que você confia."]),
      // O código do servidor achou o servidor, e o serviço que apresenta vocês
      // é de uma versão anterior: a página não tem como conferir a chave dele.
      "servidor-sem-impressao": Object.freeze(["Este link ainda não funciona no navegador",
        "Peça a quem te mandou o link reserva do navegador, ou entre pelo app do SEELE."]),
      // A PA-53: o navegador não separa servidor fora do ar de chave trocada.
      "sem-rede": Object.freeze(["Não foi possível conectar ao servidor",
        "Ele pode estar desligado, ou o link ser antigo. Tente de novo; se continuar, peça um link novo ao dono do servidor."]),
      recusado: Object.freeze(["O servidor recusou a entrada", "O motivo que ele deu:"]),
      // O motivo que o SEELE não sabe dizer em palavras (design-celular, D5):
      // o caminho, e o motivo cru fica em «Detalhes técnicos».
      recusadoSemFrase: Object.freeze(["O servidor recusou a entrada",
        "Tente de novo daqui a pouco. Se continuar, peça um convite novo a quem convidou você."]),
      // A portaria de quem hospeda (ADR 0030): a batida ficou na fila dele. A
      // espera NÃO encerra a tentativa: o convite não foi gasto, e o ENTRAR
      // continua na tela.
      "espera-de-admissao": Object.freeze(["O dono do servidor ainda não aprovou",
        "Nada deu errado: o seu pedido está guardado no servidor. Quando ele aprovar, toque em «Entrar» de novo: o convite não foi gasto."]),
      "admissao-recusada": Object.freeze(["O dono do servidor recusou esta entrada",
        "Fale com ele por outro canal se for engano."]),
      // Um servidor da lista cujo apelido este aparelho não guardou: a entrada
      // não conecta com o nome vazio, e pede o apelido no mesmo campo da «ENTRAR EM».
      "pede-apelido": Object.freeze(["Escolha um apelido para entrar",
        "Este aparelho não guardou o seu apelido neste servidor. Digite o que quer usar e toque em «Entrar»: o seu perfil é o mesmo."]),
      // Os hashes guardados de um servidor deste aparelho venceram (os
      // certificados do navegador são curtos), e a sessão não trouxe novos.
      "link-vencido": Object.freeze(["O link deste servidor venceu",
        "Este aparelho só entra com um link em dia. Peça um link novo ao dono do servidor, e cole aqui."]),
      "sem-tentativa": Object.freeze(["Este link foi fechado",
        "Abra o link de novo, ou cole-o na tela de início."]),
      // Enquanto a página não cria a identidade dela (a 3.4 e a 2.6 da F4), um
      // link colado não tem onde abrir.
      "sem-identidade": Object.freeze(["Esta página não conseguiu iniciar a entrada",
        "Recarregue a página e tente de novo; se continuar, entre pelo app do SEELE."]),
    }),
    conectando: "Conectando a",
    conectandoA: (nome) => (nome ? `Entrando em ${nome}…` : "Entrando…"),
    // Na espera da portaria, o que o celular faz com ela (spec §2.1).
    esperaPausa: "Com a página fora da tela, a verificação para e volta quando você volta.",
    // O registro e o anúncio da entrada sem o aperto (D-celular-3, P11).
    entradaDireta: Object.freeze({
      registro: "Identificação do servidor conferida. Entrando",
      anuncio: "Identificação conferida. Entrando no servidor.",
    }),
  }),
});

const FRASES_DA_LARGA = (() => {
  const soNoApp = SO_NO_APP_DO_SEELE("este computador");
  return Object.freeze({
      proposito: "Voz, vídeo e texto entre pessoas, sem servidor de ninguém no meio. Entre no servidor de alguém pelo link que a pessoa mandou.",
      hospedar: "Hospedar um servidor é pelo app do SEELE. ",
      baixar: "Baixar o SEELE",
      atualizacao: "Esta página é carregada do site do SEELE: uma versão nova chega ao abrir a página de novo.",
      versoes: soNoApp.versoes[1],
      malha: soNoApp.telaEntrePessoas[1],
      tecla: "No navegador, a tecla de falar só vale com esta aba na frente: o navegador não tem atalho para o computador inteiro.",
      comoAbre: "Versão desta página",
      comoAbreSub: "Como computador ou como celular, na próxima vez que ela abrir.",
      abriuComoComputador: "Esta página abriu como computador.",
      abrirComoCelular: "Usar a versão para celular",
      pelaTela: "Automático pelo tamanho da tela",
      valeNaProxima: "Vale na próxima vez que a página abrir. Abrir de novo agora sai do servidor.",
      naoGuardou: "Este navegador não deixou guardar a escolha: a página continua abrindo pelo tamanho da tela.",
      foraTitulo: "Disponível só no app",
      foraSub: "O que fica no app do SEELE, instalado num computador.",
      grupo: "Só no app do SEELE",
      itens: soNoApp,
  });
})();

// --- transporte 0.17 (browser-signaling) ---
//
// As frases do enlace WebRTC da página (`rtc-web.js`; contrato da 0.17, D8).
// Uma por motivo de `FALHA_DO_ENLACE`, e cada uma diz o que se mediu e o que
// fazer, sem prometer conectividade: a página só não entra quando o caminho
// direto não abre e o ponto de encontro não consegue apresentar as duas
// máquinas. O porquê longo está em `docs/alcance-pela-internet.md`.
const FRASES_DO_TRANSPORTE = Object.freeze({
  falha: Object.freeze({
    // **O navegador só sabe que a verificação falhou** (revisão do Codex): o
    // ICE abre e o DTLS não termina, sem dizer por quê (`rtc-web.js`). A frase
    // não afirma «impressão diferente» nem «outro servidor», que a página não
    // mediu; ela lista as causas possíveis, sem escolher uma, e diz o que fazer.
    // O texto é da ui-ux (o tom); a chave é do browser-signaling.
    ImpressaoDiferente:
      "Não foi possível confirmar o servidor.\n" +
      "Sua senha e seu convite não foram enviados. O link pode ser de outro servidor ou estar velho: " +
      "peça um link novo ao dono do servidor, por um meio em que você confia.",
    // O nome do motivo que o `rtc-web.js` dá (`FALHA_DO_ENLACE.verificacaoFalhou`):
    // a mesma frase, sem acusar.
    get VerificacaoDaConexaoSegura() {
      return this.ImpressaoDiferente;
    },
    SemCaminho:
      "O servidor não respondeu.\n" +
      "Ele pode estar desligado, ou a internet dele não aceita conexão de fora. Peça um link novo ao dono do servidor.",
    // O link só tinha nomes (um DNS dinâmico, por exemplo), e nenhum ponto de
    // encontro: a página não sabe se o nome não resolveu ou se o servidor não
    // respondeu nele, e diz as duas.
    NomeSemResposta:
      "Nenhum servidor respondeu no endereço deste link.\n" +
      "Peça um link novo ao dono do servidor, copiado do app do SEELE.",
    SemRefletido:
      "Esta rede bloqueou a conexão.\n" +
      "Tente de outra rede, como a do celular.",
    NinguemNoPonto:
      "O servidor não está disponível agora.\n" +
      "Ele pode estar desligado, ou o link ser de outro serviço de encontro. Pergunte ao dono do servidor se ele está no ar e peça um link novo.",
    AnfitriaoCalado:
      "O servidor não atendeu.\n" +
      "Ele pode ter acabado de fechar. Tente de novo em alguns segundos.",
    PontoRecusou:
      "O serviço de encontro recebeu pedidos demais da sua rede e recusou este.\n" +
      "Outras pessoas da sua rede podem estar usando o mesmo limite. Espere um pouco e tente de novo.",
    SinalMudo:
      "Servidor não encontrado.\n" +
      "O serviço de encontro não respondeu, e a conexão direta também não abriu. Tente mais tarde, ou de outra rede.",
    // A sala pessoal de um código (ADR 0068): o ponto a achou e não disse a
    // impressão DTLS dela. A casca troca este motivo pelo `NaoLocalizou` de
    // quem liga (`motivoDaLigacaoPeloCodigoWeb`); a frase fica para quem o ler
    // cru.
    SalaSemImpressao:
      "Esta página não consegue entrar na ligação desta pessoa.\n" +
      "O SEELE do outro lado, ou o serviço de encontro, é de uma versão anterior. Peça para a pessoa atualizar o SEELE, ou ligue pelo app.",
    // **O código do servidor** (ADR 0069): quem respondeu pelo código não é o
    // servidor dele. A mesma gravidade da conexão que não se verifica: o pedido
    // ao serviço de encontro já saiu, e o convite e a senha, não (nenhum
    // `Hello`), e a tentativa acaba.
    CodigoDoServidorNaoConfere:
      "Não foi possível confirmar o servidor deste código.\n" +
      "Quem respondeu não é o servidor deste código. Sua senha e seu convite não foram enviados. " +
      "Confira o código com quem te mandou, por um meio em que você confia.",
    // O servidor do código foi achado, e o serviço que apresenta vocês é de
    // uma versão anterior: sem a chave dele, a página não tem como conferir.
    ServidorSemImpressao:
      "Este link ainda não funciona no navegador.\n" +
      "Peça a quem te mandou o link reserva do navegador, ou entre pelo app do SEELE.",
    CaminhoNaoAbriu:
      "Não foi possível conectar você ao servidor.\n" +
      "Tente por outra rede (ex.: dados do celular), ou peça ao dono do servidor para liberar a porta do SEELE no roteador.",
    // A mesma situação de `AnfitriaoCalado`: o servidor não atendeu.
    get HandshakeTimeout() {
      return this.AnfitriaoCalado;
    },
    ProtocoloDoEnlace:
      "Este servidor usa uma versão do SEELE incompatível com esta página.\n" +
      "Recarregue a página; se continuar, avise o dono do servidor.",
    SemWebRtc:
      "Este navegador não é compatível.\n" +
      "Abra num Chrome, Edge, Firefox ou Safari atualizado.",
  }),
  // Um link de um Servidor de outra linha (`OutraLinha`): `versao` é o `v=`
  // dele, quando o link o traz.
  outraLinha: () => `${SERVIDOR_ANTIGO.titulo}.\n${SERVIDOR_ANTIGO.corpo}`,
  // A permissão de rede local do Chrome (Local Network Access), quando o
  // candidato do link é da rede de casa e a página vem da origem pública.
  redeLocal:
    "O navegador vai pedir acesso à sua rede local.\n" +
    "Permita quando ele perguntar; sem isso, a página só entra por fora.",
});

// --- o teste de conexão (lacuna 8 da análise para a 1.0) ---
//
// A página `diagnostico-rede.html` mede o caminho de um navegador até um
// servidor, pelo convite dele, e dá um texto para copiar. Ela existia desde a
// 0.18 e **nada na interface levava a ela**: quem não conectava lia uma frase
// e ficava sem caminho. Este bloco é a ligação: quais falhas a oferecem, o
// nome do botão e o que a tela diz quando ele abre e quando não abre.

/**
 * **As falhas de conexão que são da rede, e que o teste sabe medir.**
 *
 * Lista fechada, e do que **oferece**: uma falha nova nasce sem o botão até
 * alguém decidir que ele serve a ela. O que está aqui:
 *
 *  - do app (`ConnectionError`): nada respondeu (`Unreachable`), os pacotes
 *    saíram e nada voltou (`SemResposta`), o caminho direto não abriu
 *    (`NatNaoAbriu`);
 *  - do fim de uma sessão (`EndReason`, em `MOTIVOS`): o enlace que caiu e não
 *    voltou (`LinkLost`, `Timeout`);
 *  - do enlace da página (`FALHA_DO_ENLACE`, em `rtc-web.js`): a rede que
 *    bloqueia UDP (`SemRefletido`), o ponto de encontro que não respondeu
 *    (`SinalMudo`), as duas redes que não se alcançaram (`CaminhoNaoAbriu`).
 *
 * E o que fica de fora, de propósito:
 *
 *  - senha, convite, banimento, portaria e versão: não são da rede;
 *  - `UnresolvableHost`: o que se conserta é o endereço digitado;
 *  - `HandshakeTimeout`: o servidor recebeu e demorou, então o caminho abriu;
 *  - `SemCaminho` e `NomeSemResposta`: o link não tem ponto de encontro, e o
 *    teste só mede por ele (`diagnostico-rede.js` recusa os outros);
 *  - `NinguemNoPonto`, `AnfitriaoCalado`: é o lado de quem hospeda;
 *  - `PontoRecusou`: o ponto recusou por excesso, e testar é pedir de novo;
 *  - `NaoLocalizou` (a ligação pelo código): não há convite para colar lá.
 *
 * A página tem a mesma lista (`ERROS_QUE_A_PAGINA_ANOTA`, em
 * `diagnostico-rede.js`): o que ela não conhece, ela não escreve no texto
 * copiado. A bancada `teste-de-conexao.cjs` confere as duas.
 */
const FALHAS_QUE_OFERECEM_O_TESTE_DE_CONEXAO = Object.freeze([
  "Unreachable",
  "SemResposta",
  "NatNaoAbriu",
  "LinkLost",
  "Timeout",
  "SemRefletido",
  "SinalMudo",
  "CaminhoNaoAbriu",
]);

/**
 * O nome da falha de rede que `erro` é, ou `null` quando ele não é uma: o
 * nome cru de uma variante unitária, ou o motivo de uma falha do enlace da
 * página.
 */
function falhaDeRede(erro) {
  const nome = typeof erro === "string" ? erro : (erro?.FalhaDoEnlace?.motivo ?? null);
  return FALHAS_QUE_OFERECEM_O_TESTE_DE_CONEXAO.includes(nome) ? nome : null;
}

/**
 * As frases da oferta. «TESTAR A CONEXÃO» e não «a rede»: é o nome que a
 * página tem («Testar a conexão com um servidor»), e quem aperta um nome tem
 * de chegar numa tela com o mesmo.
 *
 * `noApp` e `naPagina` porque o mesmo aperto faz duas coisas: no app abre o
 * navegador do sistema, na página abre uma aba. A nota diz qual **antes** do
 * aperto, e diz o que levar: a página pede o convite, e não o recebe daqui (o
 * convite carrega um token, e token não viaja em endereço).
 */
const FRASES_DO_TESTE_DE_CONEXAO = Object.freeze({
  abrir: "Testar a conexão",
  nota: Object.freeze({
    noApp:
      "Abre no navegador um teste do caminho até o servidor. Leve o convite: ele pede para colar. " +
      "O resultado sai num texto para copiar e mandar ao dono do servidor.",
    naPagina:
      "Abre numa aba nova um teste do caminho até o servidor. Leve o link do servidor: ele pede para colar. " +
      "O resultado sai num texto para copiar e mandar ao dono do servidor.",
  }),
  abriu: Object.freeze({
    noApp: "O teste abriu no navegador.",
    naPagina: "O teste abriu numa aba nova.",
  }),
  /** Não abriu, e a tela diz onde ele fica: um botão que falha calado não deixa caminho. */
  naoAbriu: Object.freeze({
    noApp: (endereco) =>
      "Não foi possível abrir o navegador.\n" + `Abra à mão: ${enderecoSemEsquema(endereco)}`,
    naPagina: (endereco) =>
      "O navegador bloqueou a nova aba.\n" +
      `Permita que esta página abra janelas, ou abra à mão: ${enderecoSemEsquema(endereco)}`,
    // A falha veio sem o endereço: o comando não respondeu como combinado.
    semEndereco: "Não foi possível abrir o teste de conexão.",
  }),
});

/** Um endereço como se dita: sem o `https://` na frente. */
function enderecoSemEsquema(endereco) {
  return String(endereco ?? "").replace(/^https?:\/\//i, "");
}

// --- cargos 0.17 (cargos-ui) ---
//
// As frases da gestão de cargos e permissões (`cargos.js`; contrato da 0.17,
// E6). O modelo mental é o de quem vem do Discord — a ordem dos cargos é a
// hierarquia, cada pessoa gere só o que está abaixo do seu cargo mais alto e
// só concede o que ela mesma pode —, e a tela diz isso por extenso, porque o
// pedido foi «precisa ficar bem esclarecido».
//
// Nenhuma frase aqui decide quem pode. Elas dizem o que o servidor respondeu:
// o motivo de um controle desligado, a regra que decidiu uma permissão e a
// recusa de um pedido vêm nomeados do servidor, e a tela só os traduz.
const FRASES_DOS_CARGOS = Object.freeze({
  titulo: "Cargos e permissões",
  /** O cabeçalho diz de que servidor é: a camada é da sessão que está na tela. */
  deOnde: (servidor) => (servidor ? `em ${servidor}` : "neste servidor"),
  abas: Object.freeze({
    cargos: "Cargos",
    pessoas: "Pessoas",
    explicar: "Permissões por cargo",
  }),
  /** A regra inteira, em três frases curtas, no alto de toda aba. */
  hierarquia:
    "A ordem da lista é a ordem de comando: o primeiro cargo é o mais alto, e o de todos fica embaixo. Cada pessoa só mexe nos " +
    "cargos abaixo do seu cargo mais alto, e só concede o que ela mesma pode.",
  combinacao: Object.freeze({
    restringe_vence:
      "Os cargos de uma pessoa somam o que concedem. Uma proibição em qualquer cargo dela vence, até o Administrador.",
    concede_vence:
      "Basta um cargo da pessoa conceder. O que nenhum cargo dela concede fica negado.",
  }),
  proprietario: "O dono do servidor pode tudo, e nenhum cargo muda isso.",
  todos: "Todos",
  todosNota: "o cargo de quem entra",
  pessoasNoCargo: (n) => (n === 1 ? "1 pessoa" : `${n} pessoas`),
  posicao: (n) => `${n}º`,
  /** O que se lê ao lado de um cargo que eu gero, e do que eu não gero. */
  geres: "Você edita",
  naoGeres: "Somente leitura",
  /** Por que um cargo, uma pessoa ou uma permissão está desligada. */
  motivo: Object.freeze({
    acima_do_seu: "Está acima do seu cargo mais alto: só quem está acima dele pode editá-lo.",
    igual_ao_seu: "É o seu cargo mais alto: só quem está acima dele pode editá-lo.",
    sem_gerir_cargos: "Você não tem a permissão «Editar cargos» neste servidor.",
    do_proprietario: "É do dono do servidor: ninguém o muda.",
    cargo_de_todos: "É o cargo de todos: vale para quem entra, e não se atribui nem se apaga.",
    nao_concedivel: "Você não tem esta permissão, então não pode concedê-la. Restringir continua livre.",
    pessoa_acima: "O cargo mais alto desta pessoa está acima do seu: você não muda os cargos dela.",
    desconhecido: "O servidor não deixou mudar isto, e não disse por quê.",  }),
  /** Os três estados de uma permissão num cargo. */
  estado: Object.freeze({
    concede: "Concede",
    neutro: "Não mexe",
    restringe: "Proíbe",
  }),
  estadoNota:
    "«Não mexe» deixa a decisão para os outros cargos. «Proíbe» tira a permissão de quem tem o cargo, mesmo que outro cargo dê.",
  grupos: Object.freeze({
    conversa: "Conversa",
    voz: "Voz",
    moderacao: "Moderação",
    servidor: "Servidor",
    mod: "Mods",
    outras: "Outras permissões",
  }),
  /** As permissões de um MOD ficam sob o nome dele. */
  doMod: (titulo, id) => `Mod ${titulo}${id && id !== titulo ? ` · ${id}` : ""}`,
  semDescricaoDoMod: "Uma ação que este mod declarou: só quem tem esta permissão consegue pedi-la a ele.",
  /**
   * As permissões do produto (`Permission`, em seele-proto), pelo nome que o
   * servidor manda. Cada uma: o nome curto e o que ela deixa fazer.
   */
  permissoes: Object.freeze({
    ReadChannel: ["Ler os canais", "Ver o que foi escrito nos canais de texto."],
    WriteChannel: ["Escrever nos canais", "Mandar mensagens nos canais de texto."],
    AttachFile: ["Anexar arquivos", "Pôr arquivos no disco do dono do servidor, junto das mensagens."],
    ViewVoiceRoom: ["Ver as salas de voz", "Saber que a sala existe e quem está dentro dela."],
    EnterVoiceRoom: ["Entrar nas salas de voz", "Entrar numa sala e ouvir quem fala nela."],
    Speak: ["Falar", "Mandar a própria voz para a sala em que está."],
    RemoveMessage: ["Remover mensagens de outros", "Apagar o que outra pessoa escreveu. A própria, qualquer um apaga."],
    MovePerson: ["Mover pessoas", "Tirar alguém de uma sala de voz e pôr em outra."],
    Kick: ["Expulsar", "Tirar alguém do servidor. A pessoa pode voltar em seguida."],
    Ban: ["Banir", "Tirar alguém do servidor e impedir a volta."],
    ManageVoiceRooms: ["Criar e editar salas e canais", "Criar, renomear e configurar salas de voz e canais."],
    ManageRoles: ["Editar cargos", "Criar, ordenar e editar os cargos abaixo do seu, e dá-los às pessoas."],
    AdministerServer: ["Editar o servidor", "O nome e a imagem do servidor, e apagar salas e canais."],
    ShareScreen: ["Compartilhar a tela", "Mostrar a própria tela, ou a câmera, para a sala de voz em que está."],
    Administrator: [
      "Administrador",
      "Todas as permissões, inclusive as dos mods. Não passa por cima de uma proibição nem de quem está acima.",
    ],
  }),
  /** O grupo de cada permissão do produto, quando o servidor não o diz. */
  grupoDe: Object.freeze({
    ReadChannel: "conversa",
    WriteChannel: "conversa",
    AttachFile: "conversa",
    ViewVoiceRoom: "voz",
    EnterVoiceRoom: "voz",
    Speak: "voz",
    RemoveMessage: "moderacao",
    MovePerson: "moderacao",
    Kick: "moderacao",
    Ban: "moderacao",
    ManageVoiceRooms: "servidor",
    ManageRoles: "servidor",
    AdministerServer: "servidor",
    ShareScreen: "voz",
    Administrator: "servidor",
  }),
  /** Uma permissão que esta versão do app não conhece: mostrada, nunca concedida. */
  desconhecida: (chave) => [chave, "Esta versão do app não conhece esta permissão. Ela não concede nada."],
  /** A explicação de uma permissão para uma pessoa. */
  pode: "Pode",
  naoPode: "Não pode",
  regra: Object.freeze({
    proprietario: () => "É o dono do servidor: pode tudo.",
    concedida_por: (nomes) => `Concedida por ${nomes}.`,
    administrador: (nomes) => `Vem do cargo Administrador, concedido por ${nomes}.`,
    restringida_por: (nomes, tambem) =>
      `Restringida por ${nomes}.${tambem ? ` ${tambem} concede, e a restrição vence.` : ""}`,
    nenhum_concede: () => "Nenhum cargo desta pessoa concede: fica negada.",
    banida: () => "Está banida: não tem permissão nenhuma.",
    desconhecida: () => "O servidor não conhece esta permissão: ela não concede nada.",
  }),
  /** Os nomes de vários cargos, numa frase. */
  nomes: (lista) =>
    lista.length <= 1 ? lista.join("") : `${lista.slice(0, -1).join(", ")} e ${lista.at(-1)}`,
  /** Os rótulos dos controles. */
  novo: "Novo cargo",
  nomeDoNovo: "novo cargo",
  nome: "Nome do cargo",
  cor: "Cor",
  semCor: "sem cor",
  cores: Object.freeze({
    osso: "osso",
    laranja: "laranja",
    ambar: "âmbar",
    fosforo: "verde",
  }),
  salvar: "Salvar o cargo",
  descartar: "Descartar alterações",
  apagar: "Apagar o cargo",
  subir: (nome) => `subir ${nome} uma posição`,
  descer: (nome) => `descer ${nome} uma posição`,
  voltarALista: "Voltar aos cargos",
  rascunho: "Há mudanças não salvas neste cargo.",
  salvo: (nome) => `${nome} salvo.`,
  ordenado: (nome, n) => `${nome} agora é o ${n}º.`,
  desatualizado:
    "Outra pessoa mudou este cargo enquanto você editava.\nSuas mudanças continuam aqui, sem salvar. Confira o que mudou e refaça sobre a versão salva.",
  refazer: "Refazer sobre a versão salva",
  refeito: "Suas mudanças agora partem do cargo como ele está. Confira a prévia e salve.",
  mudouFora: (antes, agora) => `Mudou agora: estava ${antes}, ficou ${agora}.`,
  nomeMudouFora: (antes, agora) => `O nome mudou agora: estava ${antes}, ficou ${agora}.`,
  apagarConsequencia: (nome, n) =>
    `${nome} some do servidor, e ${n === 0 ? "ninguém o tem agora" : `${n === 1 ? "1 pessoa perde" : `${n} pessoas perdem`} o que ele concedia`}.\n` +
    "Nenhuma tela do SEELE traz o cargo de volta.",
  escolhaUmCargo: "Escolha um cargo na lista para ver o que ele concede.",
  /** A aba PESSOAS. */
  quem: "Pessoa",
  cargosDe: (apelido) => `Cargos de ${apelido}`,
  atribuido: (cargo, apelido) => `${apelido} agora tem ${cargo}.`,
  revogado: (cargo, apelido) => `${apelido} não tem mais ${cargo}.`,
  semPessoas: "Ninguém mais neste servidor por enquanto.",
  escolhaUmaPessoa: "Escolha uma pessoa na lista para ver e mudar os cargos dela.",
  voltarAsPessoas: "Voltar às pessoas",
  proprietarioCurto: "Dono do servidor",
  pendenteDar: (cargo, apelido) => `Dar o cargo ${cargo} a ${apelido}?`,
  pendenteTirar: (cargo, apelido) => `Tirar o cargo ${cargo} de ${apelido}?`,
  confirmarDar: "Dar o cargo",
  confirmarTirar: "Tirar o cargo",
  cancelar: "Cancelar",
  voce: "você",
  verPorQue: "Permissões por cargo",
  /** Entrada pela moderação. */
  cargosDestaPessoa: "Cargos desta pessoa",
  /** Carregando e falhando. */
  lendo: "lendo os cargos deste servidor…",
  semSessao: "Sem servidor na tela: os cargos são de um servidor, e esta janela não está em nenhum.",
  naoLeu: "Não foi possível carregar os cargos deste servidor.",
  semCargos:
    "Este servidor não mostra cargos.\nEle pode ser de uma versão sem cargos. O dono do servidor decide quando atualizar.",
  /** O verbo foi mandado e o servidor não respondeu nem aceitando nem recusando. */
  semConfirmacao:
    "O servidor não confirmou a mudança.\nEla pode ter entrado ou não: a lista foi relida. Confira antes de tentar de novo.",
  confirmando: "mandado ao servidor; esperando a resposta…",
  semDono:
    "Este servidor ainda não tem dono nos cargos. O dono do servidor o declara pelo computador onde o servidor roda.",
  pessoaSemNome: (id) => `pessoa nº ${id}`,
  /**
   * As recusas que o servidor nomeia (`seele_proto::cargos::RecusaDeCargo`),
   * uma por variante, e o que fazer. As que trazem a permissão ou a pessoa
   * recebem os nomes que a tela usa. `tests/cargos_ui.rs` cobra uma frase por
   * variante do tipo de verdade.
   */
  recusa: Object.freeze({
    SemPermissao: "Não permitido: você não tem a permissão «Editar cargos» neste servidor, agora.",
    CargoAcimaDeVoce: "Não permitido: este cargo não está abaixo do seu cargo mais alto.",
    PessoaAcimaDeVoce: "Não permitido: esta pessoa não está abaixo de você na ordem dos cargos.",
    Proprietario: "Não permitido: ninguém mexe nos cargos do dono do servidor.",
    NaoPodeConceder: ({ permissao }) => `Não permitido: você não pode conceder ${permissao}, porque não a tem.`,
    AtingeQuemEstaAcima: ({ pessoa }) =>
      `Não permitido: isto mudaria o que ${pessoa} pode, e ${pessoa} não está abaixo de você.`,
    GanhoAlemDaSuaAutoridade: ({ pessoa, permissao }) =>
      `Não permitido: isto daria a ${pessoa} ${permissao}, que você não tem.`,
    PermissaoDesconhecida: ({ permissao }) =>
      `Não permitido: nenhum mod ativado declarou ${permissao}. Nada foi mudado.`,
    CargoNaoExiste: "Não permitido: este cargo não existe mais. A lista foi atualizada.",
    PessoaNaoExiste: "Não permitido: esta pessoa não tem conta neste servidor.",
    CargoProtegido: "Não permitido: o cargo de todos não se apaga, não se move e não se atribui.",
    NomeInvalido: "Não permitido: o nome do cargo está vazio, longo demais ou tem um caractere inválido.",
    NomeTomado: "Não permitido: já existe um cargo com este nome.",
    LimiteDeCargos: "Não permitido: este servidor já tem o máximo de cargos.",
    PosicaoInvalida: "Não permitido: esta posição não existe mais. A lista foi atualizada.",
    QuadroCheio: "Não permitido: os cargos ficariam grandes demais para o servidor mandar a todos.",
    FalhaDoServidor: "O servidor não conseguiu salvar. Nada foi mudado; tente de novo.",
    RevisaoVelha: "Não permitido: outra pessoa mudou os cargos antes de você salvar. Nada seu foi salvo.",
  }),
  /** A prévia do que muda, antes de salvar, atribuir, revogar ou apagar. */
  previa: Object.freeze({
    titulo: "O que muda para as pessoas",
    nada: "Ninguém passa a poder nem deixa de poder nada com isto.",
    ganha: (apelido, nomes) => `${apelido} ganha: ${nomes}.`,
    perde: (apelido, nomes) => `${apelido} perde: ${nomes}.`,
    alem: (apelido, nomes) => `${apelido} ganharia ${nomes}, que você não tem: o servidor vai recusar.`,
    lendo: "calculando o que muda…",
    vaiRecusar: (frase) => `O servidor vai recusar. ${frase}`,
    semPrevia: "O servidor não calculou a prévia. Ele confere o ganho de cada pessoa ao receber.",
    informativa: "A prévia é do instante da leitura: o servidor confere tudo de novo ao receber, e pode recusar.",
    /** Quando a prévia do servidor não veio, a diferença local: nunca inofensivo. */
    devolve: (nomes) =>
      `Tirar uma restrição devolve a quem tem este cargo: ${nomes}, se outro cargo dela conceder.`,
    revogarRestritivo: (cargo, apelido, nomes) =>
      `${cargo} restringe ${nomes}. Tirá-lo de ${apelido} pode devolver isso a ela.`,
  }),
  /** O que o servidor escreveu, como veio, sob a frase da recusa. */
  doServidor: (texto) => `O servidor disse: «${texto}»`,
  recusaSemNome: "O servidor recusou o pedido.",
});

/**
 * **O perfil público** (0.19, `docs/0.19/perfis-oficiais.md` §5): o editor
 * «Seu perfil», o diretório «Perfis», a folha de outra pessoa e o relatório da
 * migração para quem hospeda. Na gramática da 0.19: inicial maiúscula nos
 * rótulos, caixa alta só nos botões em pílula.
 */
/**
 * **O dono muda os MODs de um servidor remoto** (2.0.5, protocolo 19): as
 * recusas do servidor (`RecusaDoConjunto`, do `seele-proto`), uma por nome, e
 * o que a tela diz enquanto espera. O `{mod}` é o MOD de que a recusa fala.
 */
const FRASES_DO_CONJUNTO_A_DISTANCIA = Object.freeze({
  recusas: Object.freeze({
    NaoEODono: "Só o dono do servidor pode alterar os mods.",
    SemMods: "Este servidor está com os mods desligados. Quem cuida dele precisa ligá-los (--mods).",
    EmAndamento: "O servidor ainda está aplicando outra mudança. Espere um pouco e salve de novo.",
    ConjuntoMudou: "O servidor mudou enquanto você editava. Nada foi salvo. Confira a lista e salve de novo.",
    CatalogoForaDoAr: "O catálogo de mods não respondeu ao servidor. Nada foi mudado. Tente de novo mais tarde.",
    CatalogoRecusado: "O servidor não confiou no catálogo de mods (a assinatura não conferiu). Nada foi mudado.",
    NaoEstaNoCatalogo: "{mod} não está no catálogo nesta versão. Nada foi mudado.",
    Revogada: "{mod} foi retirado do catálogo por segurança. Nada foi mudado.",
    ConteudoDivergente: "O que o servidor baixou de {mod} não é o que o catálogo publicou. Nada foi mudado.",
    NaoServe: "{mod} não funciona neste servidor. Nada foi mudado.",
    NaoRodaNesteServidor: "{mod} lê as mensagens, e este servidor é cego: não roda aqui. Nada foi mudado.",
    NaoInstalou: "O servidor não conseguiu guardar {mod}. Nada foi mudado.",
    BancoNaoRespondeu: "O servidor não conseguiu gravar a lista. Nada foi mudado.",
  }),
  outra: "O servidor recusou a lista. Nada foi mudado.",
  esperando: "O servidor está buscando os mods no catálogo…",
  semResposta: "O servidor não respondeu a tempo. Confira a lista quando reconectar.",
  precisaAtualizar:
    "Este servidor é anterior ao SEELE 2.0.5 e não muda os mods à distância. Quem cuida dele precisa atualizar.",
  naoConectado: "Sem conexão com o servidor. Entre de novo e salve.",
  confirmacao: "O servidor vai buscar os mods novos no catálogo do SEELE.",
});

/** A frase de um `ConjuntoDeModsRecusado` (`{ motivo, mod_id, atual }`). */
function fraseDaRecusaDoConjunto(recusa) {
  const molde = FRASES_DO_CONJUNTO_A_DISTANCIA.recusas[recusa?.motivo] ?? FRASES_DO_CONJUNTO_A_DISTANCIA.outra;
  return molde.replace("{mod}", recusa?.mod_id || "Um dos mods");
}

const FRASES_DOS_PERFIS = Object.freeze({
  rotulos: Object.freeze({
    foto: "Foto",
    capa: "Capa",
    nomeExibido: "Nome exibido",
    nomeExibidoNota: "o nome grande; o apelido segue embaixo",
    pronomes: "Pronomes",
    status: "Status",
    bio: "Sobre você",
    cor: "Cor",
    corHex: "Cor em hexadecimal",
    efeito: "Efeito",
  }),
  efeitos: Object.freeze({ Nenhum: "Nenhum", Aurora: "Aurora", Brilho: "Brilho", Pulso: "Pulso", Prisma: "Prisma" }),
  formatoDaFoto: "PNG, JPEG, WebP ou GIF · até 10 MB · quadrada",
  formatoDaCapa: "PNG, JPEG, WebP ou GIF · até 10 MB · 16:9",
  escolher: "Escolher imagem",
  remover: "Remover",
  escolherFoto: "Escolher a foto",
  removerFoto: "Remover a foto",
  escolherCapa: "Escolher a capa",
  removerCapa: "Remover a capa",
  enviando: "Enviando…",
  enviada: (lado) => (lado === "Capa" ? "Capa enviada. Já vale para todos." : "Foto enviada. Já vale para todos."),
  removendo: "Removendo…",
  removida: (lado) => (lado === "Capa" ? "Capa removida." : "Foto removida."),
  iconeAntigo: "Quem ainda usa o SEELE 0.18 vê esta foto como ícone.",
  pendencia: (lado) =>
    lado === "Capa"
      ? "Sua capa do mod Perfis não pôde ser trazida. Escolha de novo."
      : "Sua foto do mod Perfis não pôde ser trazida. Escolha de novo.",
  pendenciaAviso: (lados) =>
    lados.length > 1
      ? "Sua foto e sua capa do mod Perfis não vieram. Escolher de novo"
      : lados[0] === "Capa"
        ? "Sua capa do mod Perfis não veio. Escolher de novo"
        : "Sua foto do mod Perfis não veio. Escolher de novo",
  // As recusas da imagem, no próprio bloco.
  imagem: Object.freeze({
    Heic: "Este arquivo é HEIC, que o SEELE não lê. Exporte como JPEG ou PNG e escolha de novo.",
    TipoRecusado: "Este arquivo não é PNG, JPEG, WebP nem GIF.",
    ImagemVazia: "Este arquivo está vazio.",
    ImagemGrandeDemais: "A imagem passa de 10 MB. Escolha uma menor.",
    ArquivoIlegivel: "O arquivo não pôde ser lido.",
    Incompleto: "O envio parou no meio. Tente de novo.",
    SemResposta: "O servidor não respondeu a tempo. Tente de novo.",
    SemPastaDePerfis: "Este servidor não guarda imagens: ele apaga tudo o que recebeu quando é desligado.",
    ServidorAntigo: "Este servidor ainda não tem perfis (é anterior à 0.19).",
    NotConnected: "Sem conexão com o servidor.",
    RecusaDesconhecida: "O servidor recusou a imagem.",
    NaoGravei: "Não deu para guardar neste aparelho.",
    Mudou: "A imagem mudou no meio. Tente de novo.",
    SemPermissao: "Só quem administra o servidor pode trocar isto.",
  }),
  // As recusas de campo, ao lado de cada campo.
  campo: Object.freeze({
    Longo: (max) => `Passa de ${max} caracteres.`,
    Controle: "Tem um caractere invisível ou de controle; apague e digite de novo.",
    ControleSemQuebra: "Não aceita Enter nem caractere de controle.",
    Formato: "Use um código de cor como #f2521f.",
  }),
  // **O nome** (um campo só, 0.19): ao lado dele, como as recusas de campo.
  nome: Object.freeze({
    vazio: "Escreva um nome.",
    recusado: (causa) => {
      const porque = CAUSAS_DE_RECUSA[causa];
      return porque
        ? `O servidor não aceitou o nome: ${porque.causa.toLocaleLowerCase("pt-BR")}. ${porque.fazer}`
        : "O servidor não aceitou o nome. Nada mudou: tente de novo.";
    },
    semResposta: "O servidor não confirmou o nome. Nada mudou: tente salvar de novo.",
  }),
  limites: Object.freeze({ NomeExibido: 40, Pronomes: 30, Status: 60, Bio: 280 }),
  contador: (n, max) => `${n}/${max}`,
  revisaoVelha: "Seu perfil mudou em outra janela. Recarregue para ver o que está valendo; o que você escreveu aqui se perde.",
  recarregar: "Recarregar",
  semResposta: "O servidor não confirmou o perfil. Nada foi perdido: tente salvar de novo.",
  salvo: "Perfil salvo.",
  descartar: "Descartar alterações?",
  continuarEditando: "Continuar editando",
  descartarBotao: "Descartar alterações",
  imagensNaHora: "Foto e capa valem na hora em que são enviadas; o «Salvar» é dos textos.",
  // **O passo de recorte** (1.0.1, `camada-recorte.js`): depois de escolher a
  // foto ou a capa, a pessoa põe na moldura o pedaço que quer e confirma.
  abrindo: "Abrindo a imagem…",
  recorte: Object.freeze({
    // O lado «Servidor» é a imagem do servidor e o «Banner», o banner (2.0.2),
    // pela mesma camada.
    titulo: (lado) =>
      ({ Capa: "Recortar a capa", Servidor: "Recortar a imagem do servidor", Banner: "Recortar o banner" })[lado] ??
      "Recortar a foto",
    ajuda: "Arraste para posicionar e use o zoom para aproximar. O que fica dentro da moldura é o que aparece.",
    palco: (lado) =>
      `Área de recorte ${({ Capa: "da capa", Servidor: "da imagem do servidor", Banner: "do banner" })[lado] ?? "da foto"}. ` +
      "As setas movem a moldura; mais e menos mudam o zoom.",
    aberto: (lado) =>
      `Recortar ${({ Capa: "a capa", Servidor: "a imagem do servidor", Banner: "o banner" })[lado] ?? "a foto"}. ` +
      "As setas movem a moldura, mais e menos mudam o zoom, Enter confirma e Esc cancela.",
    zoom: "Zoom",
    menos: "Diminuir o zoom",
    mais: "Aumentar o zoom",
    zoomValor: (vezes) => `${vezes}×`,
    zoomFalado: (vezes) => `${vezes} vezes`,
    posicao: (x, y, vezes) => `Moldura a ${x}% da esquerda e ${y}% do alto, zoom de ${vezes} vezes.`,
    semZoom: "Esta imagem é pequena: não há o que aproximar.",
    animada: "A imagem é animada: o recorte vale para todos os quadros, e ela continua animada.",
    animadaNoServidor: "A imagem é animada: a do servidor fica com o primeiro quadro, parada.",
    capa: "Os dois traços marcam a faixa do meio, que é a que o cartão do perfil mostra.",
    banner: "O banner é largo (3 por 1) e aparece no alto da lista de canais, atrás do nome do servidor.",
    cancelar: "Cancelar",
    confirmar: "Confirmar",
    cancelado: "Recorte cancelado. Nada mudou.",
  }),
  // O diretório, a entrada e a folha.
  entrada: "Perfis",
  entradaRotulo: "Perfis deste servidor",
  diretorioTitulo: "Perfis",
  diretorioSub: (n) => (n === 1 ? "1 pessoa neste servidor" : `${n} pessoas neste servidor`),
  diretorioVazio: "Ninguém neste servidor preencheu o perfil ainda.",
  editarOSeu: "Editar seu perfil",
  voltar: "Voltar",
  voltarAConversa: "Voltar à conversa",
  verPerfil: "Ver perfil",
  verPerfilCelular: "Ver perfil",
  verPerfilDe: (quem) => `Ver o perfil de ${quem}`,
  fechar: "Fechar",
  fecharPerfilDe: (quem) => `Fechar o perfil de ${quem}`,
  perfilDe: (quem) => `Perfil de ${quem}`,
  voce: "você",
  semPerfil: "Esta pessoa ainda não preencheu o perfil.",
  // O relatório da migração, para quem hospeda (nunca calado: fica até ser dispensado).
  relatorio: Object.freeze({
    titulo: "Perfis agora faz parte do SEELE (0.19)",
    trazidos: (n) =>
      n === 1 ? "1 perfil do mod Perfis foi trazido para o SEELE." : `${n} perfis do mod Perfis foram trazidos para o SEELE.`,
    tudoVeio: "Tudo veio: textos, fotos e capas.",
    ocorrencias: (n) => (n === 1 ? "1 coisa não veio inteira:" : `${n} coisas não vieram inteiras:`),
    incompleta:
      "A transferência dos perfis ficou incompleta: a gravação dos dados falhou no meio. O mod ficou desativado, e quando o servidor for ligado de novo, o SEELE tenta outra vez.",
    pessoa: (id) => `pessoa ${id}`,
    dadosAntigos:
      "Os dados antigos do mod continuam guardados até a 0.20 (dá para voltar à 0.18). Apagá-los por aqui ainda não existe.",
    entendi: "Entendi",
    naoDispensou: "O relatório não pôde ser dispensado agora. Ele continua aqui.",
  }),
  // **O perfil padrão** (0.19, «Padrão + ajuste por servidor»): o «Seu perfil»
  // da tela inicial, guardado nesta máquina e aplicado a cada servidor 0.19 em
  // que você ainda não tem perfil (`perfil-padrao.js`).
  padrao: Object.freeze({
    naInicial: "Este é o seu perfil padrão: ele vale em cada servidor onde você ainda não tem perfil.",
    segue: "Este servidor segue o seu perfil padrão.",
    usar: "Usar meu perfil padrão",
    usarRotulo: "Usar meu perfil padrão neste servidor",
    aplicando: "Aplicando o seu perfil padrão…",
    aplicado: "Seu perfil padrão vale aqui de novo.",
    falhou: (motivo) => `Seu perfil padrão não foi aplicado aqui. ${motivo}`,
    aviso: "Seu perfil padrão não foi aplicado aqui. Ver",
    semResposta: "O servidor não confirmou o perfil.",
    salvo: "Perfil padrão salvo.",
    guardando: "Guardando…",
    guardada: (lado) => (lado === "Capa" ? "Capa guardada no seu perfil padrão." : "Foto guardada no seu perfil padrão."),
    removida: (lado) => (lado === "Capa" ? "Capa tirada do seu perfil padrão." : "Foto tirada do seu perfil padrão."),
  }),
  // A gestão de MODs de quem hospeda.
  incorporado: "Perfis agora faz parte do SEELE (0.19). Os perfis deste servidor foram trazidos.",
  incorporadoBotao: "No SEELE",
});

/**
 * **A ficha de uma pessoa** (0.19): o modal que o toque na linha abre, no
 * lugar da linha que expandia. Ver `fichaDaPessoa` em `tela-sessao.js`.
 */
const FRASES_DA_FICHA = Object.freeze({
  abrir: (quem) => `Abrir a ficha de ${quem}`,
  fecharDe: (quem) => `Fechar a ficha de ${quem}`,
  volume: "volume",
  volumeDe: (quem) => `Volume de ${quem}`,
  moderar: "Moderar",
  moderarDe: (quem) => `Moderar ${quem}: expulsar, banir ou mover`,
  // O estado na ficha de um membro que não está conectado (1.0.1): o nome do
  // grupo da lista, e não um estado que ninguém mediu.
  foraDoAr: "Desconectado",
});

/**
 * **A mesa de texto da 1.0, na conversa**: responder, editar, ser chamado, o
 * autocompletar do `@` e as não lidas de cada canal.
 *
 * Minúsculas onde a conversa já escreve em minúsculas (`remover`, `editada`):
 * o que fica ao lado de uma mensagem não grita mais que ela. As frases que um
 * leitor de tela anuncia dizem de quem é a mensagem e de que hora, porque
 * «responder», sozinho e repetido em toda fileira, não diz a qual.
 */
/**
 * A linha de estado da chamada, sob o nome da sala (protótipo aprovado da
 * 2.0): quantos estão na chamada e quem fala.
 */
/**
 * O nome de quem não tem nome (`apelidoNoRetrato`, em `base.js`): uma conta que
 * nasceu com o apelido vazio. Diz o que se sabe — é uma pessoa, e ela não se
 * nomeou —, em vez de deixar um buraco na frase.
 */
const NOME_DE_QUEM_NAO_TEM_NOME = "Pessoa sem nome";

const FRASES_DA_SITUACAO_DA_CHAMADA = Object.freeze({
  quantos: (n) => (n === 1 ? "1 na chamada" : `${n} na chamada`),
  falando: (nomes) =>
    nomes.length === 1
      ? `${nomes[0]} está falando`
      : `${nomes.slice(0, -1).join(", ")} e ${nomes[nomes.length - 1]} estão falando`,
  // O estado de cada pessoa, embaixo do nome no cartão, **pelo tipo do que ela
  // transmite** (relato do dono em 05/12/2026: a própria câmera aparecia como
  // «compartilhando a tela», com o COMPARTILHAR TELA apagado). Sem o tipo — a
  // abertura do fluxo é que o declara, e quem não assiste não a recebe —, a
  // frase não afirma tela nem câmera.
  compartilhando: "compartilhando a tela",
  camera: "câmera ligada",
  aoVivo: "ao vivo",
  fala: "falando",
  mudo: "microfone silenciado",
  semSom: "som desligado",
  // O estado do enlace, que abre os detalhes técnicos.
  detalhes: "ver os detalhes técnicos da conexão",
});

/**
 * O visualizador de imagens (`visualizador.js`): a camada que abre ao clicar
 * numa imagem da conversa.
 */
const FRASES_DO_VISUALIZADOR = Object.freeze({
  titulo: "Imagem em tela cheia",
  // O nome acessível da figura no cartão, que abre a camada.
  ampliar: (nome) => `Ver ${nome} em tela cheia`,
  ocultar: "Ocultar",
  ocultarRotulo: "Ocultar a imagem (mostrar de novo não baixa outra vez)",
  verImagem: "Ver imagem",
  fechar: "Fechar (Esc)",
  anterior: "Imagem anterior (←)",
  proxima: "Próxima imagem (→)",
  aumentar: "Ampliar (+)",
  diminuir: "Reduzir (−)",
  ajustar: "Ajustar à tela (0)",
  copiar: "Copiar",
  copiarRotulo: "Copiar a imagem",
  salvar: "Salvar",
  salvarRotulo: "Salvar no computador",
  posicao: (qual, de) => `${qual} de ${de}`,
  copiada: "Imagem copiada.",
  naoCopiou: "Não deu para copiar a imagem nesta janela. Use Salvar.",
});

const FRASES_DA_CONVERSA = Object.freeze({
  // O canal sem mensagens, com a frase do protótipo aprovado da 2.0.
  canalVazio: "Ainda não há mensagens. O que você escrever aqui aparece para todo mundo do servidor.",
  responder: "responder",
  responderA: (quem, hora) => `responder à mensagem de ${quem} das ${hora}`,
  editar: "editar",
  editarA: (hora) => `editar a sua mensagem das ${hora}`,
  // A marca ao lado de quem escreveu, na mensagem que chama quem está logado:
  // o destaque é cor, e a `specs/06` não deixa a cor dizer nada sozinha.
  chamouVoce: "chamou você",
  // A citação acima de uma resposta. A segunda é a da mensagem que não está
  // na página carregada (é mais antiga, ou foi apagada): o fio só traz o
  // número dela, e a tela não inventa o que ela dizia.
  irParaACitada: (quem) => `ir para a mensagem de ${quem}, a que esta responde`,
  citacaoAusente: "mensagem anterior",
  citacaoSemTexto: "mensagem sem texto",
  // A faixa acima do campo de escrever, nos dois modos.
  respondendoA: (quem) => `Respondendo a ${quem}`,
  editando: "Editando a sua mensagem",
  cancelar: "cancelar",
  entendi: "entendi",
  // O fluxo que leva um arquivo ainda não leva a mensagem citada.
  arquivoSemCitacao: "Com arquivo, a mensagem vai sem a citação.",
  cancelarResposta: "cancelar a resposta (Esc)",
  cancelarEdicao: "cancelar a edição (Esc)",
  salvar: "Salvar",
  salvarEdicao: "Salvar a edição",
  // O que o leitor de tela ouve ao entrar e ao sair de cada modo.
  anuncioDeResposta: (quem) => `Respondendo a ${quem}. Escreva e envie; Esc cancela.`,
  anuncioDeEdicao: "Editando a sua mensagem. Enter salva; Esc cancela e devolve o que você escrevia.",
  respostaCancelada: "Resposta cancelada.",
  edicaoCancelada: "Edição cancelada. A mensagem ficou como estava.",
  // A edição que não saiu fica no campo, com o porquê ao lado.
  edicaoNaoSaiu: (porque) => `A edição não foi salva. ${porque}`,
  // A mensagem que se editava ou a que se respondia saiu da conversa.
  editadaSumiu: "A mensagem saiu da conversa, e não há mais o que editar.",
  citadaSumiu: "A mensagem a que você respondia saiu da conversa. O que você escreveu vai sem a citação.",
  semMensagemParaEditar: "Não há mensagem sua neste canal para editar.",
  // O autocompletar do `@`.
  pessoasParaChamar: "Pessoas para mencionar",
  ninguemComEsseNome: "Ninguém neste servidor com esse nome.",
  foraDoAr: "Desconectado",
  // As não lidas de um canal, para quem escuta a tela: o número sozinho ao
  // lado do nome não diz do que é a conta.
  naoLidas: (n) => (n === 1 ? "1 mensagem não lida" : `${n} mensagens não lidas`),
  naoLidasComMencao: (n, chamadas) =>
    `${n === 1 ? "1 mensagem não lida" : `${n} mensagens não lidas`}, ` +
    `${chamadas === 1 ? "1 menciona você" : `${chamadas} mencionam você`}`,
});

/**
 * **A lista de banidos e o DESBANIR** (protocolo 13), em `camada-moderar.js`.
 *
 * Banir deixou de ser o ato que nenhuma tela desfaz: quem pode banir lê a
 * lista e tira o banimento daqui. Num servidor de antes da 1.0 a lista não
 * existe, e a frase do banimento continua dizendo o que valia antes.
 */
const FRASES_DOS_BANIDOS = Object.freeze({
  abrir: "Pessoas banidas",
  abrirDica: "ver quem está banido deste servidor, e tirar um banimento",
  titulo: "Banidos deste servidor",
  anuncio: "Banidos deste servidor. A lista é pedida ao servidor cada vez que esta caixa abre.",
  lendo: "Lendo a lista de banidos…",
  vazio: "Ninguém está banido deste servidor agora.",
  // A lista não se atualiza sozinha quando outra pessoa bane: a frase diz de
  // quando ela é, e como pedir outra.
  nota: "A lista é a de quando esta caixa abriu. Feche e abra de novo para ler outra vez.",
  naoChegou: "A lista de banidos não chegou.\nFeche e abra de novo; se repetir, confira a conexão com o servidor.",
  permanente: "permanente",
  ate: (quando) => `até ${quando}`,
  semMotivo: "sem motivo escrito",
  motivo: (texto) => `motivo: ${texto}`,
  desbanir: "Retirar banimento",
  desbanirDe: (quem) => `Retirar o banimento de ${quem}`,
  tituloDeDesbanir: (quem) => `Retirar o banimento de ${quem}?`,
  // A consequência, com o nome dentro: o que acontece, o que não acontece, e
  // que o ato tem volta — banir de novo continua sendo possível.
  consequenciaDeDesbanir: (quem) =>
    `${quem} volta a poder entrar neste servidor, e reaparece entre as pessoas como desconectada.\n` +
    "Ninguém a avisa: ela entra quando tentar. Dá para banir de novo.",
  // O fim da frase de BANIR para sempre, num servidor que tem a lista.
  banirTemVolta:
    "É para sempre, até alguém que pode banir tirar o banimento: a lista fica em «Pessoas banidas», " +
    "no menu do servidor.",
});

/**
 * **COPIAR DIAGNÓSTICO** (desenho de 01/12/2026, «Voz que aguenta Wi-Fi»,
 * objetivo 3), nas configurações de áudio (`tela-server.js`).
 *
 * Cada chamada de voz grava um registro local (`registro_de_chamada.rs`), e
 * nada sai do computador sozinho: este botão põe o da última chamada na área
 * de transferência, para a pessoa mandar a quem vai investigar. O título, o
 * botão e a explicação são fixos e moram na marcação, como os outros blocos
 * das configurações; aqui fica a frase curta do que o clique fez.
 */
const FRASES_DO_DIAGNOSTICO = Object.freeze({
  copiado: "Copiado: o registro da última chamada. Cole na conversa com quem vai investigar.",
  nenhuma: "Ainda não há chamada gravada neste computador.",
  naoLeu: "O registro da última chamada não pôde ser lido.",
  naoCopiou: "Não foi copiado: o sistema recusou a área de transferência. Tente de novo.",
});

/** A frase de um `ErroDoPerfil` (ou de um `PerfilRecusado`) para uma imagem. */
/**
 * **O banner do servidor** (protocolo 18, SEELE 2.0.2), no bloco «Banner» das
 * Configurações do servidor (`banner-do-servidor.js`). As recusas da imagem
 * são as do perfil (`fraseDaImagemDoPerfil`): o banner viaja pelo mesmo
 * caminho da capa, com o mesmo teto.
 */
const FRASES_DO_BANNER = Object.freeze({
  vazio: "Sem banner",
  regra: "Uma faixa larga, 3 por 1, no alto da lista de canais, atrás do nome e da imagem. Até 10 MB; GIF animado continua animado.",
  escolher: "Escolher banner",
  remover: "Remover banner",
  abrindo: "Abrindo a imagem…",
  enviando: "Enviando o banner…",
  enviado: "Banner trocado.",
  removido: "Banner removido.",
  servidorAntigo: "Este servidor ainda não tem banner: ele precisa ser atualizado para a 2.0.2.",
});

/** A aparência pública do servidor (ADR 0080), nas Configurações. */
const FRASES_DA_APARENCIA_PUBLICA = Object.freeze({
  titulo: "Aparência pública",
  explicacao:
    "Quem tem o código, o nome seele:// ou um convite vê o nome, a imagem e o banner deste servidor no cartão antes de entrar. As conversas, as salas e quem está dentro continuam só para quem entra.",
  rotulo: "Mostrar a aparência a quem ainda não entrou",
  mostrando: "Aparecendo para quem ainda não entrou.",
  escondida: "Escondida: quem não entrou vê só o que já sabia.",
  trocando: "Salvando…",
  servidorAntigo: "Este servidor precisa ser atualizado para escolher isto.",
  recusada: "Não deu para trocar agora. Tente de novo.",
});

function fraseDaImagemDoPerfil(erro) {
  const f = FRASES_DOS_PERFIS.imagem;
  if (typeof erro === "string") return f[erro] ?? fraseDeErro(erro);
  if (erro && typeof erro === "object") {
    if (erro.ImagemGrandeDemais) return f.ImagemGrandeDemais;
    if (erro.ServidorAntigo) return f.ServidorAntigo;
    const motivo = erro.Recusada?.motivo;
    if (motivo === "Heic") return f.Heic;
    if (motivo === "TipoRecusado") return f.TipoRecusado;
    if (motivo === "GrandeDemais") return f.ImagemGrandeDemais;
    if (motivo === "Incompleto") return f.Incompleto;
    if (motivo === "SemPastaDePerfis") return f.SemPastaDePerfis;
    if (motivo) return f.RecusaDesconhecida;
  }
  return fraseDeErro(erro);
}

// --- o aviso de qualidade durante a ligação ---

/**
 * **A frase que diz de que lado está o problema** quando a ligação fica ruim,
 * e o nome acessível das barras de cada pessoa. O lado é decidido no núcleo
 * (`seele-ffi/src/qualidade.rs`), com os limiares medidos; aqui só o texto.
 *
 * Sem jargão (nada de perda, jitter ou pacote) e sem pronome: o nome da pessoa
 * não diz o gênero dela, e «a voz dele» chutaria. Quando o núcleo não tem como
 * saber de que ponta é o problema (a dois, há um caminho só), a frase não culpa
 * ninguém.
 */
const FRASES_DA_QUALIDADE = Object.freeze({
  Meu: () => "A sua internet está instável. Sua voz pode picar.",
  DeAlguem: (nome) => `A internet de ${nome} está instável. A voz pode picar.`,
  DeAlgumas: () => "A internet de algumas pessoas está instável. A voz delas pode picar.",
  DaLigacao: () => "A ligação está instável. A voz pode picar.",
  // As barras, para quem não as vê: a mesma faixa, em palavra.
  barras: Object.freeze({
    Nominal: "conexão boa",
    Degraded: "conexão irregular",
    Critical: "conexão ruim",
  }),
  instavel: "internet instável",
});

// REDE-RELAY-INICIO — a exceção revisada do guarda «a ui/ não oferece TURN»
// (desenho de alcance, §2): o relay é da conta de quem usa, e só no app.
// --- o relay da Cloudflare de cada um (CONFIGURAÇÕES › REDE) ---

/**
 * **O relay da Cloudflare na conta de quem usa** (desenho de alcance, §2). A
 * regra é do núcleo (`seele_core::relay_cloudflare`); aqui, o texto.
 *
 * O aceite diz a verdade, e é ele que impede a conta-surpresa: o que a
 * Cloudflare vê, de quem é a cota e quem paga acima dela. As palavras entre
 * `*` saem em destaque (`desenharRede` as monta por DOM, sem marcação). Mudou
 * o sentido do texto? Suba `VERSAO_DO_ACEITE` no núcleo, e o aceite antigo
 * deixa de valer.
 *
 * `recusas` tem uma frase por código que o Rust devolve (`Motivo::codigo` e
 * `ConfiguracaoRecusada::codigo`), e nenhuma repete o que foi colado.
 */
const FRASES_DO_RELAY = Object.freeze({
  aceite:
    "Quando a conexão direta não abre, a ligação passa por um retransmissor da Cloudflare, na *sua* conta. " +
    "A conversa vai criptografada: a Cloudflare não ouve, não lê e não guarda o conteúdo. " +
    "Ela vê os endereços de internet (IP), o horário e o volume, segundo a política de privacidade dela. " +
    "O uso conta na sua cota grátis de 1.000 GB por mês. Acima dela, a Cloudflare cobra *você*, " +
    "e o SEELE para de usar o retransmissor quando chegar ao limite que você definir.",
  porApp:
    "O SEELE conta só o que passou pelo retransmissor neste computador. A mesma chave usada em outro computador não entra nesta conta. " +
    "O uso da conta inteira está no painel da Cloudflare.",
  onde:
    "No painel da Cloudflare, em Realtime › TURN, crie uma chave e copie o identificador dela e o código de acesso (API token). " +
    "Os dois ficam neste computador e só vão à Cloudflare e, com a sua conta SEELE aberta, à sua conta, cifrados.",
  // A configuração na conta (2.0.6): `conta_estado` diz se a conta está aberta.
  naConta:
    "Com a sua conta SEELE aberta, a chave, o aceite e o limite vão junto com a conta, cifrados de ponta a ponta: " +
    "nos seus outros computadores, basta entrar na conta. O serviço de contas guarda só o cifrado e não consegue lê-los.",
  soAqui:
    "A chave fica só neste computador. Entre na sua conta SEELE (em Conta) para levá-la aos seus outros computadores sem colar de novo.",
  chegouDaConta: "A configuração da sua Cloudflare chegou da sua conta: este computador já usa a mesma.",
  semChave: "Nenhuma chave guardada. Sem ela, a ligação que não abre direto não usa o retransmissor.",
  comChave: (final) => `Chave guardada neste computador, terminada em ${final}. O código de acesso não aparece de novo.`,
  aceito: "Aceito: quando a conexão direta não abrir, o retransmissor da sua conta é usado.",
  naoAceito: "Ainda não aceito: o retransmissor não é usado.",
  botaoAceitar: "Li e aceito",
  botaoRetirar: "Retirar o aceite",
  meses: Object.freeze([
    "janeiro", "fevereiro", "março", "abril", "maio", "junho",
    "julho", "agosto", "setembro", "outubro", "novembro", "dezembro",
  ]),
  // O limite é um só para o relay e a nuvem de voz e tela (`seele_core::nuvem`):
  // o uso do mês é dos dois. A frase não fala da nuvem porque ela fica fora do
  // app na 2.0 (`NUVEM_NO_APP`); ligada, o bloco dela mostra a conta separada.
  uso: ({ mes, usados, teto }) =>
    `Em ${mes}, passaram ${usados} GB pela sua conta Cloudflare neste computador, de ${teto} GB.`,
  noTeto: ({ mes, teto }) =>
    `Em ${mes}, o uso chegou ao limite de ${teto} GB: o SEELE parou de usar o retransmissor até o mês virar, ou até você aumentar o limite.`,
  guardada: "Chave guardada neste computador.",
  esquecida: "Chave apagada deste computador.",
  esquecidaDaConta: "Chave apagada deste computador e da sua conta: os seus outros computadores também deixam de usá-la.",
  aceiteGuardado: "Aceite guardado.",
  aceiteRetirado: "Aceite retirado: o retransmissor não é usado.",
  tetoGuardado: (gb) => `Limite guardado: ${gb} GB por mês.`,
  tetoInvalido: "Escreva o limite em GB, um número inteiro de 1 a 100.000.",
  testando: "Perguntando à Cloudflare…",
  testeOk: "A Cloudflare aceitou a chave: o retransmissor está pronto para a próxima ligação que precisar dele.",
  recusas: Object.freeze({
    id_vazio: "Cole o identificador da chave.",
    id_invalido: "O identificador da chave tem só letras, algarismos, «-» e «_». Copie de novo do painel da Cloudflare.",
    token_vazio: "Cole o código de acesso da chave.",
    token_invalido: "O código de acesso não tem espaço nem acento. Copie de novo do painel da Cloudflare.",
    disco: "Não consegui guardar neste computador. Confira o espaço em disco e tente de novo.",
    sem_chave: "Cole o identificador da chave e o código de acesso e guarde antes de testar.",
    sem_aceite: "Leia e aceite o texto acima antes de usar o retransmissor.",
    no_teto: "O uso do mês chegou ao limite: o retransmissor só volta no mês que vem, ou aumentando o limite.",
    chave_recusada: "A Cloudflare recusou a chave. Ela pode ter sido apagada, ou o identificador e o código de acesso não são da mesma chave.",
    sem_resposta: "A Cloudflare não respondeu agora. Confira a internet e tente de novo.",
    resposta_estranha: "A Cloudflare respondeu, mas sem um retransmissor que o SEELE saiba usar. Tente de novo mais tarde.",
  }),
  desconhecida: "Não deu certo agora. Tente de novo.",
  // No alto de REDE na casca larga (o navegador de um computador).
  naPagina: "O retransmissor na sua conta Cloudflare só existe no app do SEELE: no navegador, a página não guarda a chave nem usa o retransmissor.",
});

// NUVEM-REDE-INICIO — a nuvem de voz e tela de quem hospeda (plano «a voz e a
// tela pela nuvem», N4). Mora dentro da exceção de REDE porque fala do relay:
// o limite do mês é um só para os dois.

/**
 * **A nuvem de voz e tela de quem hospeda**: o SFU da Cloudflare na conta de
 * quem hospeda (`seele_core::nuvem`). Aqui, o texto.
 *
 * O aceite diz a verdade: o que a Cloudflare vê e não vê, de quem é a cota, e
 * que a nuvem desliga a 90% do limite (a conta é estimada, e a margem é de
 * quem paga). Mudou o sentido do texto? Suba `VERSAO_DO_ACEITE_DA_NUVEM` no
 * `seele-nuvem`, e o aceite antigo deixa de valer. As palavras entre `*` saem
 * em destaque.
 */
const FRASES_DA_NUVEM_NA_REDE = Object.freeze({
  explicacao:
    "Nos servidores que você hospeda, a voz, a tela e a câmera de todos podem sair pelo serviço de transmissão da Cloudflare, na *sua* conta: " +
    "cada pessoa envia uma vez, e a Cloudflare entrega a cada um, sem gastar a internet deste computador. Ninguém mais precisa configurar nada.",
  aceite:
    "A voz, a tela e a câmera vão criptografadas com uma chave do servidor, que a Cloudflare não tem: ela não ouve a voz nem vê a tela. " +
    "Ela vê os endereços de internet (IP), os horários e os tamanhos do que passa, segundo a política de privacidade dela. " +
    "O uso conta na sua cota grátis de 1.000 GB por mês, junto com o retransmissor. Acima dela, a Cloudflare cobra *você*; " +
    "o SEELE desliga a nuvem ao chegar a 90% do limite que você definir, e a voz e a tela voltam a sair deste computador.",
  ondeToken:
    "No painel da Cloudflare, crie um código de acesso (API token) com a permissão Realtime e copie o identificador da sua conta (Account ID). " +
    "O SEELE cria o app de transmissão na sua conta e guarda só o identificador e o segredo dele. O código de acesso não fica guardado.",
  ondeApp:
    "Ou, se você já tem um app em Realtime › SFU, no painel, cole o identificador (App ID) e o segredo dele. Os dois ficam só neste computador e só vão à Cloudflare.",
  semApp: "Nenhum app de transmissão guardado: a voz e a tela dos seus servidores saem deste computador.",
  comApp: (final) => `App de transmissão guardado neste computador, terminado em ${final}. O segredo não aparece de novo.`,
  // Curtas: moram no rótulo grande ao lado do botão, e o aceite logo acima diz o resto.
  aceito: "Aceito",
  naoAceito: "Não aceito",
  botaoAceitar: "Li e aceito",
  botaoRetirar: "Retirar o aceite",
  uso: ({ mes, nuvem, relay, total, teto }) =>
    `Em ${mes}, neste computador: ${nuvem} GB pela nuvem de voz e tela e ${relay} GB pelo retransmissor, ${total} GB de ${teto} GB. É o mesmo limite do retransmissor.`,
  naCota: ({ mes, teto }) =>
    `Em ${mes}, o uso chegou a 90% do limite de ${teto} GB: a voz e a tela voltaram a sair deste computador até o mês virar, ou até você aumentar o limite.`,
  criando: "Criando o app na sua conta da Cloudflare…",
  criada: "App de transmissão criado na sua conta e guardado neste computador.",
  guardada: "App de transmissão guardado neste computador.",
  esquecida: "App de transmissão apagado deste computador.",
  aceiteGuardado: "Aceite guardado.",
  aceiteRetirado: "Aceite retirado: a nuvem não é usada.",
  testando: "Perguntando à Cloudflare…",
  testeOk: "A Cloudflare aceitou o app: a voz e a tela dos seus servidores podem sair pela nuvem.",
  desconhecida: "Não deu certo agora. Tente de novo.",
});

/**
 * Uma frase por código que o Rust devolve à seção da nuvem
 * (`RecusaDaNuvem::codigo`, `SemNuvem::codigo` e `ErroDoSfu::codigo`; o guarda
 * em `tests/frontend.rs` confere as três listas), e nenhuma repete o que foi
 * colado.
 */
const RECUSAS_DA_NUVEM_NA_REDE = {
  app_vazio: "Cole o identificador do app (App ID).",
  app_invalido: "O identificador do app tem só letras, algarismos, «-» e «_». Copie de novo do painel da Cloudflare.",
  segredo_vazio: "Cole o segredo do app.",
  segredo_invalido: "O segredo não tem espaço nem acento no meio. Copie de novo do painel da Cloudflare.",
  conta_vazia: "Cole o identificador da sua conta da Cloudflare (Account ID).",
  conta_invalida: "O identificador da conta tem só letras e algarismos, até 32. Copie de novo do painel da Cloudflare.",
  token_vazio: "Cole o código de acesso.",
  token_invalido: "O código de acesso não tem espaço nem acento. Copie de novo do painel da Cloudflare.",
  token_recusado: "A Cloudflare recusou o código de acesso: ele precisa ter a permissão Realtime e ser desta conta.",
  sem_resposta: "A Cloudflare não respondeu agora. Confira a internet e tente de novo.",
  resposta_estranha: "A Cloudflare respondeu, mas sem o que o SEELE esperava. Tente de novo mais tarde.",
  disco: "Não consegui guardar neste computador. Confira o espaço em disco e tente de novo.",
  sem_credencial: "Crie ou cole o app de transmissão e guarde antes de testar.",
  sem_aceite: "Leia e aceite o texto acima antes de usar a nuvem.",
  na_cota: "O uso do mês chegou a 90% do limite: a nuvem só volta no mês que vem, ou aumentando o limite.",
  segredo_recusado: "A Cloudflare recusou o app. Ele pode ter sido apagado, ou o identificador e o segredo não são do mesmo app.",
  fora_do_ar: "A Cloudflare está fora do ar agora. Tente de novo daqui a pouco.",
  prazo: "A Cloudflare demorou demais para responder. Confira a internet e tente de novo.",
  sem_conexao: "Não consegui falar com a Cloudflare. Confira a internet e tente de novo.",
  recusado: "A Cloudflare recusou o pedido. Tente de novo mais tarde.",
  pedido_invalido: "O SEELE montou um pedido que a Cloudflare não aceitaria. Tente de novo.",
  endereco_inseguro: "O SEELE só fala com a Cloudflare por conexão segura.",
  faixa_ainda_nao_existe: "A transmissão ainda está começando na Cloudflare. Tente de novo em alguns segundos.",
  faixa_sem_pacotes: "A transmissão ainda não mandou nada à Cloudflare. Tente de novo em alguns segundos.",
  sessao_presa: "A Cloudflare não aceitou mais pedidos nesta conexão. Tente de novo: o SEELE abre outra.",
  sessao_nao_ligada: "A conexão com a Cloudflare ainda não ligou. Tente de novo daqui a pouco.",
};
Object.freeze(RECUSAS_DA_NUVEM_NA_REDE);
// NUVEM-REDE-FIM
// REDE-RELAY-FIM

// CONTA-WEB-INICIO — a conta na página (C4; desenho da conta, decisões E e F).
// A aba CONTA do navegador: entrar (criar é na página do site, get.seele.sh/conta/, ou no app). A do app é a
// `FRASES_DA_CONTA`, do C3; as duas não dividem chave.
const FRASES_DA_CONTA_WEB = Object.freeze({
  secao: "Conta",
  secaoNota: "Seus servidores e amigos neste navegador",
  titulo: "Entrar na sua conta",
  tituloNota: "A mesma pessoa do app, com o mesmo código",
  email: "E-mail",
  senha: "Senha",
  lembrar: "Lembrar neste navegador",
  lembrarNota: "Sem marcar, a conta fecha quando você fecha esta aba.",
  entrar: "Entrar",
  entrando: "Abrindo a sua conta… (abrir com a senha leva alguns segundos de propósito: isso atrasa quem tenta adivinhá-la)",
  // Desde 03/12/2026 a conta também se cria na página do site (acréscimo à
  // decisão F): o link vai para ela; o app continua criando a dele.
  criarNota: "Ainda não tem conta? Ela se cria em get.seele.sh, com as suas 24 palavras, ou no app do SEELE, em Configurações › Conta. Depois é só entrar aqui com o e-mail e a senha.",
  criar: "Criar conta",
  enderecoDeCriar: "https://get.seele.sh/conta/",
  semServico: "A conta ainda não está disponível nesta página.",
  dentroTitulo: "Sua conta",
  dentro: (email) => `Você entrou como ${email}.`,
  seuCodigo: (codigo) => `Seu código neste navegador agora é o da conta: ${codigo}.`,
  lembrada: "Lembrada neste navegador: ela volta quando você abrir a página de novo.",
  soNaAba: "Só nesta aba: ao fechar, o navegador esquece a conta.",
  sair: "Sair da conta",
  saiu: "Você saiu da conta. Este navegador voltou a ser como era antes de entrar.",
  servidores: "Servidores da conta",
  semServidores: "Nenhum servidor na conta ainda.",
  hospedadoEm: (onde) => `hospedado no ${onde}`,
  entrarNoServidor: "Entrar",
  amigos: "Amigos da conta",
  semAmigos: "Nenhum amigo na conta ainda.",
  ePonte: "aceita repassar chamadas",
  arquivo: "As identidades que este navegador usava antes de entrar ficam guardadas aqui, sem apagar: os amigos que você tinha nesta página foram somados aos da conta.",
  sincronizando: "Trazendo os servidores e os amigos da conta…",
  recusas: Object.freeze({
    "email-vazio": "Digite o e-mail da conta.",
    "senha-vazia": "Digite a senha.",
    "senha-errada": "E-mail ou senha não conferem.",
    "email-nao-confirmado": "Confirme o e-mail da conta antes de entrar: o link foi para a sua caixa de entrada.",
    "muitas-tentativas": "Tentativas demais agora. Espere um pouco e tente de novo.",
    "sem-rede": "O serviço de contas não respondeu. Confira a internet e tente de novo.",
    "cofre": "A conta abriu, mas a identidade guardada nela não. Entre no app do SEELE e confira a conta por lá.",
    "pagina-antiga": "Esta página está desatualizada. Recarregue para entrar na conta.",
    "sem-servico": "A conta ainda não está disponível nesta página.",
    "sessao-encerrada": "A conta foi desconectada deste navegador, em outro aparelho ou porque a senha mudou. Entre de novo.",
  }),
  desconhecida: "Não deu certo agora. Tente de novo.",
});
// CONTA-WEB-FIM
// CONTA-APP-INICIO
/**
 * CONFIGURAÇÕES › CONTA, no app (desenho da conta; plano alcance e conta, C3).
 * Desenhada por `camada-conta.js`. A página do navegador tem as dela
 * (`FRASES_DA_CONTA_WEB`).
 */
/**
 * **O aparelho, pelo nome que ele tem** (design-celular, D18): o app do celular
 * usa as mesmas frases da conta que o desktop, e lá «este computador» é um
 * telefone. Lido na hora de dizer (as frases abaixo são funções): este arquivo carrega
 * antes da casca do celular, e o desktop não lê a marca dela.
 */
const esteAparelho = () => (globalThis.CELULAR ? "aparelho" : "computador");

const FRASES_DA_CONTA = Object.freeze({
  semConta: () => `Sem conta. Este ${esteAparelho()} funciona como sempre: a conta só serve para ser a mesma pessoa em outros aparelhos.`,
  faltaConfirmar: (email) =>
    `Conta criada para ${email}. Abra o e-mail que mandamos e cole aqui o link de confirmação; depois, entre.`,
  entrou: (email, aparelho) => `Conectado como ${email}, neste ${esteAparelho()} (${aparelho}).`,
  sincronizadoEm: (quando) => `Última sincronização: ${quando}.`,
  nuncaSincronizou: "Ainda não sincronizou.",
  // Decisão M, até o ponto de encontro novo entrar no ar.
  outrosAparelhos: (n) =>
    `Esta conta já está aberta em ${n === 1 ? "outro aparelho" : `${n} outros aparelhos`}. ` +
    "Só um aparelho deve ficar recebendo ligações: nos outros, desligue «Receber ligações».",
  // Decisão D.
  criarNota: () => `Criar a conta usa a identidade deste ${esteAparelho()}: o seu código continua o mesmo.`,
  // Decisão H.
  sairNota: () => `Sair da conta para a sincronização. A sua identidade e o seu código continuam neste ${esteAparelho()}.`,
  // O selo do perfil (2.0.2), com o nome que o núcleo dá («Premium» ou
  // «Premium · Beta tester»).
  seloNota: "Quem estiver nos seus servidores vê o selo ao lado do seu nome. Vale neste aparelho.",
  seloEscondido: "O selo não aparece para ninguém. Ele continua seu.",
  seloNaoGuardado: "Não deu para guardar a escolha neste aparelho.",
  // Os seus efeitos especiais (2.0.6): guardados na conta.
  efeitosNota: "O que os outros veem de você. Vale em todos os seus aparelhos e no painel do site.",
  efeitosEscondidos: "Nada disso aparece para ninguém agora. Continua seu: ligue quando quiser.",
  efeitosSemServico: "Sem o serviço de contas agora: o selo vale neste aparelho, e o brilho e o carimbo voltam quando ele responder.",
  efeitosNaoGuardados: "Não deu para guardar a escolha na conta. Tente de novo.",
  saiu: () => `Você saiu da conta. Este ${esteAparelho()} continua sendo você.`,
  // O Cloudflare ao sair (2.0.6): a conta leva a configuração do Cloudflare
  // entre os computadores; sair pergunta o que fica neste.
  sairCloudflare:
    "A configuração da sua Cloudflare veio junto com a conta. Ao sair, ela pode ficar só neste computador " +
    "(as ligações daqui continuam usando a sua Cloudflare) ou ser apagada daqui. " +
    "Nos dois casos, a conta e os seus outros computadores continuam com ela.",
  saiuMantendoCloudflare: "Você saiu da conta. A configuração da Cloudflare ficou só neste computador.",
  saiuApagandoCloudflare: "Você saiu da conta. A configuração da Cloudflare foi apagada deste computador; a conta continua com ela.",
  criada: "Conta criada. Mandamos um e-mail de confirmação.",
  confirmado: "E-mail confirmado. Agora é só entrar.",
  entrouAgora: "Pronto, você entrou.",
  sincronizou: ({ trouxe, levou }) =>
    trouxe || levou ? `Sincronizado: ${trouxe} chegaram, ${levou} foram.` : "Sincronizado: nada mudou.",
  // Decisões C e G.
  troca: ({ codigo_atual, codigo_novo }) =>
    `Este computador já é outra pessoa (código ${codigo_atual}). Trocar para a pessoa da conta (código ${codigo_novo})? ` +
    "A identidade deste computador fica guardada em «Identidades guardadas» e pode ser recuperada com as 24 palavras dela. " +
    "Amigos e servidores daqui somam aos da conta.",
  trocaHospedados: "Os servidores hospedados aqui passam para a pessoa da conta na próxima vez que forem ligados:",
  trocou: "Trocado. Este computador agora é a pessoa da conta.",
  naoTrocou: "Nada mudou: este computador continua sendo quem era.",
  hospedadoEm: (aparelho) => `hospedado no computador ${aparelho}`,
  semServidores: "Nenhum servidor na conta ainda.",
  // Decisão H, com essas palavras.
  encerrarNota:
    "Desconectar um aparelho só corta a sincronização dele: quem estiver com ele continua com a sua identidade. " +
    "Para isso, o remédio é «Remover minha identidade» e passar a ter um código novo.",
  encerrar: "Desconectar aparelho",
  esteAparelho: "este computador",
  vistoEm: (quando) => `visto ${quando}`,
  // Item 7 do desenho, com essas palavras, antes de mostrar a frase.
  avisoDaFrase:
    "Estas 24 palavras são a sua identidade escrita de outro jeito: quem as tiver vira você. " +
    "Anote em papel, guarde longe do computador e não fotografe. " +
    "Esquecer a senha e perder as 24 palavras perde a identidade: nem o SEELE consegue devolvê-la.",
  pedidoDaFrase: (posicoes) =>
    `Para confirmar que anotou, digite as palavras de número ${posicoes.slice(0, -1).join(", ")} e ${posicoes.at(-1)}.`,
  palavraN: (n) => `Palavra ${n}`,
  fraseConfere: "Confere. Guarde o papel em lugar seguro.",
  fraseNaoConfere: "Alguma palavra não confere. Olhe o papel de novo.",
  sugestao: (palavra) => `Você quis dizer «${palavra}»?`,
  // Decisão I.
  esqueciNota:
    "Esqueceu a senha? Nesta versão, trocar a senha sem saber a antiga é só com as 24 palavras. " +
    "Um link no e-mail sozinho não troca: quem tomasse o seu e-mail tomaria a conta junto.",
  senhaTrocada: "Senha trocada. Os outros aparelhos precisam entrar de novo.",
  recuperarMesma: "Essas 24 palavras já são a identidade deste computador.",
  // Decisão H.
  removerNota:
    "Remover a identidade guarda a identidade atual em «Identidades guardadas» e cria outra: este computador passa a ter um código novo, " +
    "e quem tem o código antigo deixa de achar este computador. Também sai da conta.",
  removida: "Identidade removida deste computador. O código novo já vale.",
  semArquivadas: "Nenhuma identidade guardada.",
  arquivadaEm: (codigo, quando) => `${codigo} · guardada ${quando}`,
  verFrase: "Ver as 24 palavras",
  // Item 8 do desenho (LGPD); o prazo do backup é o de `docs/implantar-contas.md`.
  lgpd:
    "A conta guarda no serviço de contas o seu e-mail, um resumo da senha que não deixa descobri-la, " +
    "a sua chave pública, a sua identidade trancada com a sua senha (o serviço não consegue abri-la), " +
    "as suas listas criptografadas (servidores, amigos e perfil), que só os seus aparelhos leem, " +
    "e os aparelhos conectados, com o nome e a hora. " +
    "Apagar a conta apaga tudo isso do serviço na hora; a cópia de segurança, criptografada, some em até 30 dias. " +
    "A sua identidade continua neste computador.",
  exportado: "Os dados da conta estão abaixo, como o serviço os guarda.",
  apagada: "Conta apagada. Este computador continua sendo você, sem conta.",
  confirmarApagar: "Apagar a conta no serviço? Os outros aparelhos param de sincronizar. Esta ação não volta.",
  confirmarRemover: "Remover a identidade deste computador e passar a ter um código novo?",
  urlGuardada: "Endereço do serviço guardado.",
  urlPadrao: "Usando o serviço de contas do projeto.",
  aguarde: "Um momento…",
  erros: Object.freeze({
    sem_rede: "O serviço de contas não respondeu. Confira a internet e tente de novo; sem conta, o SEELE funciona igual.",
    credenciais: "E-mail ou senha não conferem.",
    email_nao_confirmado: "Falta confirmar o e-mail: cole o link que mandamos.",
    conta_existe: "A identidade deste computador já tem uma conta. Entre nela com o e-mail e a senha dela.",
    token_invalido: "Esse link de confirmação não vale mais. Peça outro criando a conta de novo com o mesmo e-mail.",
    limite: "Muitas tentativas. Espere alguns minutos e tente de novo.",
    sessao_vencida: "O acesso deste computador à conta venceu. Entre de novo.",
    nao_entrou: "Entre na conta primeiro.",
    outra_conta: "Este computador está em outra conta. Saia dela antes.",
    senha_vazia: "Escreva uma senha.",
    frase: "As palavras não conferem: são 24, da lista, na ordem.",
    cofre_nao_abre: "A conta abriu, mas a identidade guardada nela não. Tente a senha de novo, ou recupere com as 24 palavras.",
    cota: "A conta chegou ao limite do que guarda.",
    url: "O endereço precisa começar com https://. E só dá para trocá-lo fora da conta.",
    disco: "Não consegui ler ou gravar neste computador. Confira o espaço em disco.",
    sem_troca: "Não há troca esperando. Entre ou recupere de novo.",
    nao_encontrada: "Essa identidade não está mais guardada aqui.",
  }),
  desconhecida: "Não deu certo agora. Tente de novo.",
  // No alto de CONTA na casca larga: a página tem a seção dela (CONTA-WEB).
  naPagina: "Esta é a conta do app do SEELE. No navegador, use a seção «Conta» desta página.",
});
// CONTA-APP-FIM

// --- o programa beta (CONFIGURAÇÕES › CONTA, 2.0.3) ---

/** **O programa beta**: o convite, a turma e as escolhas dela. */
/**
 * **Os efeitos especiais dos outros** (2.0.6, CONFIGURAÇÕES › APARÊNCIA).
 */
const FRASES_DOS_EFEITOS_DOS_OUTROS = Object.freeze({
  nota: "Vale em todos os seus aparelhos com a conta. Quem tem o efeito continua tendo.",
  pelosistema: "O sistema pede menos movimento: o brilho e a moldura animada ficam desligados.",
  naoGuardado: "Não deu para guardar a escolha neste aparelho.",
});

const FRASES_DO_BETA = Object.freeze({
  conviteNota: "Recebeu um convite para a turma beta? Cole o código ou o link aqui.",
  numero: (n) => `Beta tester nº ${n}`,
  desde: (quando, origem) =>
    `turma da 2.0 · desde ${quando}${origem === "administrador" ? " · pelo SEELE" : ""}`,
  entrou: (n) => `Bem-vindo à turma: você é o beta tester nº ${n}. O selo chega ao seu perfil em instantes.`,
  canalNota:
    "O app procura atualizações no canal beta: chegam antes, podem ter defeitos. Para voltar, desligue e espere a próxima versão estável.",
  canalNaoGuardado: "Não deu para guardar a escolha neste aparelho.",
  agradecimentosNota: "Aparece na página de agradecimentos com o apelido que você escolher.",
  apelidoSalvo: "Apelido guardado. Ele entra na próxima vez que a página for atualizada.",
  premiumNota: "Servidor na VPS do SEELE, nomes e chamadas pela VPS são do Premium. O programa beta não inclui.",
  confirmarSair: "Sair da turma beta? O selo, a moldura Prisma e o canal beta saem com você, e o número não volta.",
  saiu: "Você saiu da turma. O canal deste aparelho voltou ao estável.",
  erros: Object.freeze({
    convite_invalido: "Esse convite não vale. Confira o código, ou peça outro a quem o mandou.",
    ja_e_beta: "Você já está na turma beta.",
    turma_cheia: "A turma está cheia agora. O convite continua valendo: tente de novo mais tarde.",
    isento_so_pela_linha: "Quem cuida da sua vaga é o SEELE: para sair, fale com quem o convidou.",
    nao_e_beta: "Você não está mais na turma.",
    pedido_invalido: "O apelido precisa ter de 1 a 40 caracteres.",
  }),
});

// --- a ponte de um amigo (CONFIGURAÇÕES › REDE e o aceite na tela) ---

/**
 * **A ponte de um amigo** (desenho de alcance, §3). A regra é do núcleo
 * (`seele_core::repasse_de_amigo`); aqui, o texto.
 *
 * A opção nasce desligada. Ligada, o PC empresta a internet **só a quem está
 * em AMIGOS**, só numa rede que não é medida, só com caminho direto de fora
 * (IPv6, IP próprio, ou as portas 8390–8394 abertas no roteador por UPnP
 * quando um amigo pede), e até o limite do mês. Quem recebe a ligação aceita
 * na hora (`aceite`): nada passa por um terceiro sem que ele saiba.
 *
 * `agoraNao` tem uma frase por código que o Rust devolve
 * (`repasse_de_amigo::codigo_do_motivo`).
 */
const FRASES_DA_PONTE_DE_AMIGO = Object.freeze({
  explicacao:
    "Ligada, quando a ligação de um amigo seu não abre de jeito nenhum, ela pode passar por este computador. " +
    "A conversa continua criptografada de ponta a ponta: este computador só repassa, não ouve nem guarda nada, " +
    "mas vê o endereço de internet de cada lado. Só quem está em «Amigos» pode pedir, e quem recebe a ligação aceita antes.",
  ligada: "Ligada: seus amigos podem fazer chamadas por este computador.",
  desligada: "Desligada: ninguém faz chamadas por este computador.",
  botaoLigar: "Permitir chamadas por este computador",
  botaoDesligar: "Parar chamadas por este computador",
  agoraNao: Object.freeze({
    desligada: "",
    rede_medida:
      "Agora não serve: a rede parece ser de celular ou ter franquia de dados, ou o SEELE não conseguiu saber. " +
      "Num Mac ligado ao Wi‑Fi de um celular, o SEELE não percebe: pare as chamadas por este computador nessa hora.",
    sem_caminho:
      "Agora não serve: ninguém de fora alcança este computador direto. Para isso, ele precisa de um endereço próprio na internet, " +
      "ou de um roteador que libere sozinho as portas 8390 a 8394. (Detalhe: IPv6, IP público ou UPnP; portas UDP.) As chamadas por este computador só funcionam com a sua sala pessoal no ar e alcançável.",
    no_teto: "Agora não serve: o uso do mês chegou ao limite. Volta quando o mês virar, ou aumentando o limite.",
    ocupada: "Agora não serve: este computador já está repassando o que pode.",
  }),
  pronta: "Pronta: se um amigo precisar agora, a chamada dele pode passar por este computador.",
  uso: ({ mes, usados, teto }) => `Em ${mes}, passaram ${usados} GB de chamadas de amigos por este computador, de ${teto} GB.`,
  tetoGuardado: (gb) => `Limite de dados para chamadas de amigos salvo: ${gb} GB por mês.`,
  tetoInvalido: "Escreva o limite em GB, um número inteiro de 1 a 10.000.",
  disco: "Não consegui guardar neste computador. Confira o espaço em disco e tente de novo.",
  naPagina: "Permitir chamadas por este computador só funciona no app do SEELE: no navegador, a página não repassa chamadas de amigos.",
  // A pergunta a quem recebe, na hora da ligação.
  aceite: ({ quemLiga, quemRepassa }) =>
    `${quemLiga} está ligando, e a conexão direta não abre. Ela pode passar pelo computador de ${quemRepassa}, ` +
    "que não ouve a conversa, mas vê o seu endereço de internet. Aceitar?",
  botaoAceitar: "Aceitar",
  botaoRecusar: "Recusar",
  aceiteCaducou: "O prazo para aceitar a chamada pelo computador do amigo acabou: a ligação não abriu.",
});

// REDE-RELAY-INICIO — por onde a ligação anda, na tela da ligação (alcance,
// onda 4, parte C). Só diz; não oferece nem configura relay nenhum. Só o app:
// a página não usa relay nesta entrega, e o retrato dela não traz o campo.

/**
 * **Por qual relay a conversa anda**, dito discreto no estado da ligação:
 * «pelo seu relay», «pelo relay de <quem hospeda>», «pela ponte de <Maria>».
 * Uma entrada por `tipo` de `relay_do_caminho` (`seele_ffi::relay_do_caminho`),
 * e a lista tem de ser completa: o guarda
 * `every_relay_a_connection_can_take_has_a_sentence_on_the_call_screen` a cobra
 * contra `seele_ffi::relay_do_caminho::tipos()`.
 *
 * `{quem}` é o nome: o do servidor (na sala pessoal, o apelido de quem recebe)
 * para o relay de quem hospeda, e o que quem liga deu ao amigo para a ponte.
 * Direto não tem frase: **sem relay a tela não diz nada**, como o
 * `fraseDeCaminho`.
 */
const FRASES_DO_RELAY_DO_CAMINHO = {
  SeuRelay: "Pelo seu retransmissor",
  DeQuemHospeda: "Pelo retransmissor de {quem}",
  Ponte: "Pelo computador de {quem}",
  DoSeele: "Pelo retransmissor do SEELE",
};

/** Os mesmos, quando o retrato não traz o nome. */
const FRASES_DO_RELAY_DO_CAMINHO_SEM_NOME = Object.freeze({
  DeQuemHospeda: "Pelo retransmissor de quem hospeda",
  Ponte: "Pelo computador de um amigo",
});

/**
 * A frase do relay por onde a conversa anda, ou `""`: direto, sem retrato ou
 * com um `tipo` que esta janela não conhece (um núcleo mais novo não faz a
 * tela inventar). `servidor` é o `server` do retrato.
 */
function fraseDoRelayDoCaminho(relay, servidor) {
  const tipo = relay?.tipo;
  if (typeof tipo !== "string" || !Object.hasOwn(FRASES_DO_RELAY_DO_CAMINHO, tipo)) return "";
  const molde = FRASES_DO_RELAY_DO_CAMINHO[tipo];
  if (!molde.includes("{quem}")) return molde;
  const quem = String((tipo === "Ponte" ? relay.nome : servidor) ?? "").trim();
  if (!quem) return FRASES_DO_RELAY_DO_CAMINHO_SEM_NOME[tipo] ?? "";
  // Pela função, e não pelo texto: um «$&» no nome não vira molde.
  return molde.replace("{quem}", () => quem);
}
// REDE-RELAY-FIM

// NUVEM-CHAMADA-INICIO — a voz e a tela pela nuvem de quem hospeda, na tela da
// ligação (plano «a voz e a tela pela nuvem», N6; ADR 0075). Só diz: quem liga
// e desliga a nuvem é quem hospeda, na seção da rede (NUVEM-REDE).

/**
 * **«PELA NUVEM»**, discreto no estado da ligação: com a nuvem ligada, a voz
 * e a tela não andam pelo caminho até quem hospeda, e sim pelo SFU da
 * Cloudflare dele (`pela_nuvem` no retrato).
 *
 * E, para quem hospeda o servidor da ligação, a linha do servidor: a voz e a
 * tela saem pela nuvem, ou a cota acabou e voltaram a sair deste PC. Sem
 * nuvem configurada, nada: a tela não lembra quem não pediu.
 */
const FRASES_DA_NUVEM_NA_CHAMADA = Object.freeze({
  pelaNuvem: "Pela nuvem",
  servidorPelaNuvem: "A voz e a tela deste servidor saem pela nuvem.",
  cotaAcabou: "A cota da nuvem acabou: saindo do seu computador.",
});

/** «PELA NUVEM» com a nuvem ligada no retrato, ou `""`. */
function fraseDaNuvemNaChamada(snapshot) {
  return snapshot?.pela_nuvem === true ? FRASES_DA_NUVEM_NA_CHAMADA.pelaNuvem : "";
}

/**
 * A linha de quem hospeda, ou `""`. `pelaNuvem` é o `pela_nuvem` do retrato;
 * `estado`, o `nuvem_cloudflare` desta máquina (o mesmo arquivo da nuvem que
 * o servidor hospedado lê): o motivo `na_cota` é a cota no fim.
 */
function linhaDaNuvemDeQuemHospeda(pelaNuvem, estado) {
  if (pelaNuvem === true) return FRASES_DA_NUVEM_NA_CHAMADA.servidorPelaNuvem;
  if (estado?.configurado && estado?.aceito && estado?.motivo === "na_cota") {
    return FRASES_DA_NUVEM_NA_CHAMADA.cotaAcabou;
  }
  return "";
}
// NUVEM-CHAMADA-FIM

// PONTE-NO-SERVIDOR-INICIO
/**
 * **A ponte de um amigo na entrada num servidor** (desenho de alcance,
 * decisão 6; ADR 0074).
 *
 * Quem hospeda decide de antemão, na porta do servidor, se aceita quem chega
 * pela ponte de um amigo — ligada por padrão, sem pergunta a cada entrada. Quem
 * entrou assim aparece marcado na lista de pessoas (`marca`). A recusa, quando
 * desligada, é `MOTIVOS.PonteRecusada`.
 */
const FRASES_DA_PONTE_NO_SERVIDOR = Object.freeze({
  titulo: "Entrada pelo computador de um amigo",
  rotulo: "Aceitar entradas pelo computador de um amigo",
  explicacao:
    "Quem não alcança este servidor direto pode entrar pelo computador de um amigo dele, que repassa a conversa " +
    "criptografada sem ouvir nada. Ligada, essas pessoas entram sem você precisar aprovar cada uma, e aparecem " +
    "marcadas na lista de pessoas. Desligada, quem chega pelo computador de um amigo não entra.",
  ligada: "Ligada: quem chega pelo computador de um amigo entra, marcado na lista.",
  desligada: "Desligada: quem chega pelo computador de um amigo não entra.",
  falhou: "Não consegui ler nem salvar a opção «Aceitar entradas pelo computador de um amigo» neste servidor. Tente de novo.",
  marca: (ponte) => `entrou pelo computador de ${ponte}`,
});
// PONTE-NO-SERVIDOR-FIM

// NAVEGACAO-2-INICIO
/**
 * **A navegação da Interface 2.0** (frente de navegação, protótipo aprovado):
 * a janela «Adicionar um servidor» do `+`, as duas portas das configurações e
 * o painel da chamada. Um bloco só, no fim do arquivo, para não colidir com a
 * frente de textos, que revisa o arquivo inteiro. O vocabulário é o do
 * GLOSSARIO: frase comum, sem caixa alta, sem nome de peça interna.
 */
const FRASES_DE_ADICIONAR = Object.freeze({
  /** O `+` da trilha: o nome acessível (a dica do ponteiro é de `desenharSessoes`). */
  botao: "Adicionar um servidor",
  titulo: "Adicionar um servidor",
  sub: "Escolha como você quer começar.",
  voltarAsEscolhas: "Voltar às opções",
  voltarAoConvite: "Voltar ao convite",
  fechar: "Fechar",
  convite: "Entrar com um convite",
  conviteNota: "Cole o link ou digite o código que alguém te mandou.",
  conviteSub: "Use o link ou o código que alguém te mandou.",
  dica: "Nada é aberto ao colar: o SEELE só lê o convite para mostrar o servidor.",
  verServidor: "Ver servidor",
  cancelar: "Cancelar",
  criar: "Criar um servidor",
  criarNota: "O servidor funciona neste computador e você decide quem entra.",
  criarNotaSoNoApp: "Disponível só no aplicativo do computador.",
  soNoApp:
    "Um servidor do SEELE funciona no computador de quem cria. Por isso, criar um servidor só dá certo no " +
    "aplicativo instalado num computador. Aqui você entra em servidores com um convite.",
  previaSub: "Confira antes de entrar.",
  /** O que o convite é, pela leitura do Rust (`ler_entrada`). */
  tipo: Object.freeze({
    link: "Convite por link",
    codigo: "Código do servidor",
    endereco: "Endereço do servidor",
    pessoa: "Código de uma pessoa",
    nome: "Nome do servidor",
  }),
  /**
   * **O nome e o código a que ele leva** (emenda de 03/12/2026 ao ADR 0069),
   * para quem quiser conferir com quem mandou: «serginho → XXXXX-…».
   */
  nomeLevaAo: (nome, codigo) => `${nome} → ${codigo}`,
  nomeConferido: "O serviço do SEELE assinou este nome. Ao entrar, o SEELE confere o servidor pelo código.",
  jaEsteve: (quando) => (quando ? `Você já entrou neste servidor (${quando}).` : "Você já entrou neste servidor."),
  primeiraVez: "Você ainda não entrou neste servidor.",
  usoUnico: "O link traz um convite de uso único: ele vale para uma entrada.",
  porta:
    "Se quem cuida do servidor aprova cada entrada, ou se ele tem senha, você vê isso ao pedir para entrar.",
  continua: "O servidor em que você está continua aberto.",
  sai: (daqui) => `Para entrar, você sai de ${daqui}.`,
  pessoa: (nome) => `Ligar para ${nome}. A conversa começa quando a pessoa atender.`,
  outraVersao: "Este servidor usa outra versão do SEELE. Antes de entrar, o app mostra o que muda.",
  entrar: "Entrar",
  ligar: "Ligar",
  continuar: "Continuar",
  abriu: "Adicionar um servidor. Escape fecha e guarda o que você digitou.",
});

/** As duas portas das configurações: o título e o anúncio de cada uma. */
const FRASES_DAS_CONFIGURACOES = Object.freeze({
  pessoal: Object.freeze({
    titulo: "Configurações",
    anuncio: "Configurações. Áudio, vídeo, identidade, conta, aparência, atalhos e rede deste aparelho.",
    botao: "Configurações",
    dica: "suas configurações: áudio, vídeo, identidade, conta, aparência, atalhos e rede",
  }),
  tudo: Object.freeze({
    titulo: "Configurações",
    anuncio: "Configurações. Deste aparelho, e do servidor para quem pode mudá-lo.",
  }),
  servidor: Object.freeze({
    titulo: "Configurações do servidor",
    anuncio: "Configurações do servidor. O link, quem entra, o nome e a imagem, e os MODs dele.",
  }),
});

/** A caixa de compartilhar a tela (`camada-compartilhar.js`), com a frase do protótipo (`Call.tsx`). */
const FRASES_DO_COMPARTILHAR = Object.freeze({
  quemVe: (sala, servidor) => {
    if (sala && servidor) return `Quem está na ${sala}, em ${servidor}, vê só o que você escolher.`;
    if (sala) return `Quem está na ${sala} vê só o que você escolher.`;
    return null;
  },
});

/** O menu do nome do servidor (`menu-servidor.js`). */
const FRASES_DO_MENU_DO_SERVIDOR = Object.freeze({
  abrir: (servidor) => (servidor ? `Menu de ${servidor}` : "Menu do servidor"),
  configuracoes: "Configurações do servidor",
  convidar: "Convidar pessoas",
  pedidos: "Pedidos para entrar",
  cargos: "Cargos",
  moderacao: "Moderação",
  banidos: "Pessoas banidas",
  mods: "Mods",
  meus: "Meus servidores",
  senha: "Esquecer a senha guardada",
  senhaEsquecida: "Senha esquecida",
  senhaNaoEsquecida: "Não foi possível apagar. Tente de novo.",
  senhasNaoApagadas: "Você saiu da conta, mas uma senha de servidor pode ter ficado guardada neste computador. Procure por «SEELE» no cofre de senhas do sistema.",
  sair: "Sair do servidor",
});

/** O painel da chamada acima do nome (`painel-chamada.js`). */
const FRASES_DO_PAINEL_DA_CHAMADA = Object.freeze({
  rotulo: "Chamada em andamento",
  controles: "Controles da chamada",
  qualidade: Object.freeze({ boa: "Conexão boa", instavel: "Conexão instável", caiu: "Conexão caiu" }),
  voltar: (sala, servidor) => (servidor ? `Voltar à chamada em ${sala}, ${servidor}` : `Voltar à chamada em ${sala}`),
  cameraLa: (servidor) => `Abrir a chamada em ${servidor} para ligar a câmera`,
  telaLa: (servidor) => `Abrir a chamada em ${servidor} para compartilhar a tela`,
  sair: "Sair da chamada",
  sairDe: (sala, servidor) => `Sair de ${sala}, em ${servidor}: você para de ouvir e de falar nessa sala`,
});
/** O cabeçalho da coluna de canais: a linha de apoio e a conexão (`tela-sessao.js`). */
const FRASES_DA_CABECA_DO_SERVIDOR = Object.freeze({
  seu: "Seu servidor",
  conexao: Object.freeze({ Offline: "Sem conexão", Unverified: "Não confirmado", Verified: "Protegida" }),
});

/** O estado sob o nome da pessoa, embaixo à esquerda (`tela-sessao.js`). */
const FRASES_DO_ESTADO_DA_PESSOA = Object.freeze({
  disponivel: "Disponível",
  naChamada: "Na chamada",
  falando: "Falando",
  microfoneDesligado: "Microfone desligado",
  somDesligado: "Som desligado",
  semConexao: "Sem conexão",
});

// NAVEGACAO-2-FIM

// ---- servidor cego (ADR 0076) ----
/**
 * **O servidor cego** (`cego.js`): o selo no cabeçalho, o painel, a mensagem
 * trancada, o aviso ao dono na primeira chave e o convite com a chave. O que
 * o servidor vê e não vê é dito com a mesma precisão do ADR: nenhuma frase
 * aqui promete mais do que a cifra entrega.
 */
const FRASES_DO_CEGO = Object.freeze({
  selo: "Servidor cego",
  seloRotulo: "Servidor cego. Abrir o que isso quer dizer",
  seloComAlarme: "Servidor cego · atenção",
  seloRotuloComAlarme: "Servidor cego. Algo na lista de quem tem a chave não confere: abrir",
  titulo: "Servidor cego",
  explicacao:
    "O que vocês escrevem, mandam, falam e mostram fica trancado com uma chave que só quem está no grupo tem. " +
    "Quem cuida da máquina não consegue ler.",
  oQueVe:
    "O que ele ainda vê: quem está conectado, de que endereço, quando, e o tamanho do que passa. Não vê o conteúdo.",
  comAChave: "Este aparelho tem a chave do grupo.",
  semAChave: "Ainda sem a chave. Assim que alguém do grupo estiver conectado, as mensagens abrem sozinhas.",
  esperando: "Esperando o servidor dizer qual é a chave do grupo. Até lá, nada sai deste aparelho.",
  // A mensagem que chegou e ainda não abre.
  trancada: "Ainda sem a chave. Esta mensagem abre sozinha assim que alguém do grupo estiver conectado.",
  naoAbriu: "Esta mensagem não abre com nenhuma chave que este aparelho tem.",
  // A recusa de uma mensagem escrita aqui (`MessageRefusal::ServidorCego`),
  // no selo do envio, que completa «não foi gravada: …».
  recusaDoEnvio: "ainda sem a chave do grupo",
  avisoAoDonoTitulo: "Você criou a chave deste servidor",
  avisoAoDono: "Se todos os aparelhos com a chave se perderem, o histórico não volta: o servidor não tem a chave.",
  entendi: "Entendi",
  // **A seção CONVITES E SEGURANÇA** (Configurações do servidor, 04/12): o
  // nome no índice, o título e o subtítulo que o cabeçalho da camada mostra.
  secaoNome: "Convites e segurança",
  secaoTitulo: "Convites e segurança",
  secaoSub: "O código deste servidor, os links de convite e quem tem a chave",
  // O que o servidor vê e não vê, curto; o resto (`explicacao`, `oQueVe`)
  // fica em SAIBA MAIS.
  resumo: "Mensagens, voz e tela ficam trancadas com a chave do grupo. O servidor vê quem está conectado, de onde e quando, mas não o conteúdo.",
  saibaMais: "Saiba mais",
  convidarTitulo: "Convidar pessoas",
  codigoDoServidor: "Código do servidor",
  copiarCodigo: "Copiar código",
  copiarLink: "Copiar link",
  copiado: "Copiado",
  linkRotulo: "Link para o app",
  linkDe: (observacao) => (observacao ? `Link de convite para ${observacao}` : "Link de convite"),
  // **Os links prontos** do convite com a chave (relato do dono, 05/12: «não
  // consigo pegar o link rápido nem o link de navegador»): o do app e o do
  // navegador, para quem não tem o app, os dois do mesmo convite.
  linkDoNavegador: "Link para o navegador",
  linkDoNavegadorDe: (observacao) =>
    (observacao ? `Link para o navegador, convite para ${observacao}` : "Link para o navegador"),
  copiarLinkDoNavegador: "Copiar link",
  linkDoNavegadorNota: "Quem não tem o app entra por este, no navegador, com a mesma chave.",
  // O endereço do servidor (`seele://nome`, ou o código): é por onde quem já
  // é membro volta. Quem ainda não entrou precisa de um convite.
  linkDoServidor: "Link do servidor",
  copiarLinkDoServidor: "Copiar link",
  linkDoServidorNota: "Por ele volta quem já é membro. Quem nunca entrou precisa de um link de convite, abaixo.",
  // Quem é o dono (o `proprietario` que o servidor diz a esta pessoa).
  voceEDono: "Você é o dono deste servidor.",
  convidarExplicacao:
    "Cada link leva a chave do grupo e vale para uma pessoa entrar. Mande só para quem vai entrar.",
  paraQuem: "Para quem",
  paraQuemExemplo: "Ex.: Ana",
  criarLink: "Criar link",
  criando: "Criando o link…",
  linkPronto: "Link criado e copiado. Mande para quem vai entrar: o do app, ou o do navegador para quem não tem o app.",
  criadosAgora: "Links criados agora",
  semObservacao: "Sem nome",
  // Por que a lista é só desta sessão: o segredo do `cego=` não vai a disco.
  naoGuarda: "Por segurança, o SEELE não guarda estes links: eles somem quando você sair do servidor. Os já mandados continuam valendo.",
  semAChaveParaConvidar: "Para criar um link de convite, este aparelho precisa da chave do grupo.",
  semPermissaoParaConvidar: "Só quem administra o servidor cria links de convite.",
  // O que o servidor recusou (`RecusaCega`), dito no painel.
  recusas: Object.freeze({
    EpocaFora: "A chave do grupo acabou de trocar. Tente de novo.",
    SemPermissao: "Você não tem permissão para isso neste servidor.",
    EnvelopeInvalido: "O servidor não aceitou a chave que este aparelho mandou. Tente de novo.",
    FalhaDoServidor: "O servidor não conseguiu guardar a chave. Tente de novo daqui a pouco.",
    NaoECego: "Este servidor não é cego: a conversa nele não fica trancada com a chave do grupo.",
  }),
  recusaDesconhecida: "O servidor recusou o pedido. Tente de novo.",
  // **Quem tem a chave** (a lista que o servidor guarda e este app confere,
  // ADR 0076). Sem «época», «envelope» nem nome de algoritmo: a pessoa lê
  // quem tem a chave, quem pôs, quando, e se algo não bate.
  quemTitulo: "Quem tem a chave",
  quemExplicacao:
    "Cada pessoa abaixo recebeu a chave de alguém do grupo, que assinou a entrega. " +
    "O servidor guarda a lista, mas não consegue mudá-la sem que este aparelho perceba.",
  quemSemLista: "Este servidor ainda não mostra a lista de quem tem a chave. Ele precisa ser atualizado para isso.",
  quemVazia: "Ninguém recebeu a chave ainda.",
  quemTudoConfere: (n) => (n === 1 ? "1 pessoa tem a chave. Tudo confere." : `${n} pessoas têm a chave. Tudo confere.`),
  quemConfira: (n) =>
    n === 1
      ? "Confira se você conhece a pessoa marcada abaixo."
      : `Confira se você conhece as ${n} pessoas marcadas abaixo.`,
  quemAlarmeTitulo: "Atenção: algo nesta lista não confere",
  quemAlarme:
    "Alguém pode ter sido colocado no grupo sem que ninguém do grupo tenha entregado a chave. " +
    "Não mande nada que você não quer que essa pessoa leia, e avise quem cuida do servidor.",
  quemDuasOrigens: "Duas pessoas aparecem como quem criou a chave. Só uma delas pode ser verdade.",
  quemSumida: (nome) => `Você entregou a chave a ${nome}, e o servidor não mostra isso.`,
  criouAChave: "Criou a chave",
  adicionadaPor: (nome) => `Adicionada por ${nome}`,
  quemAdicionouNaoSeSabe: "Quem adicionou não ficou registrado",
  semAAtual: "Teve a chave, mas não tem a de agora",
  voce: "você",
  pessoaSemNome: (id) => `Pessoa nº ${id}`,
  situacoes: Object.freeze({
    Conferida: "Confere",
    SemRegistro: "Confira",
    SemOrigem: "Confira",
    NaoConfere: "Não confere",
  }),
  explicacoes: Object.freeze({
    SemRegistro: "Foi adicionada por um aplicativo antigo, que não assina a entrega. Confira se você conhece.",
    SemOrigem: "Não dá para ligar esta entrada a quem criou a chave. Confira se você conhece.",
    NaoConfere: "Esta entrada foi inventada ou alterada: a assinatura não bate.",
  }),
  // Os detalhes, recolhidos: só para quem quer conferir à mão.
  detalhes: "Detalhes para conferir",
  codigoTitulo: "Código desta lista",
  codigoExplicacao:
    "Leia em voz alta com outra pessoa do grupo. Se o código for o mesmo nos dois aparelhos, vocês veem a mesma lista.",
  impressao: (impressao) => `Impressão: ${impressao}`,
  entrega: ({ quando, por }) => (por ? `${quando}: entregue por ${por}` : `${quando}: entrega sem registro`),
  semData: "sem data",
  motivos: Object.freeze({
    Assinatura: "A assinatura não bate com quem diz ter entregado.",
    Material: "A chave pública da pessoa não bate com a identidade dela.",
    ForaDoLugar: "Quem entregou não tinha a chave naquele momento.",
    EnvelopeTrocado: "A chave que este aparelho recebeu não é a que foi registrada.",
    IdentidadeTrocada: "A mesma pessoa aparece com identidades diferentes.",
  }),
});

/**
 * **Um lugar na chamada** (`camada-outro-aparelho.js`; protocolo 20). A mesma
 * conta entra no servidor por vários aparelhos ao mesmo tempo, como no
 * Discord, e na chamada fica em um só. Pedido do dono: entrar por este
 * aparelho com a conta na chamada noutro pergunta antes («avisa que o outro
 * vai ser desconectado da chamada»), e o aparelho tirado diz que foi tirado,
 * com o caminho de volta.
 *
 * `aparelho` é o nome que o servidor deu ao outro («app no Mac»,
 * «navegador»); sem nome, a frase fica sem os parênteses.
 */
const FRASES_DO_OUTRO_APARELHO = Object.freeze({
  rotulo: "Chamada",
  titulo: (aparelho) =>
    aparelho ? `Você está na chamada em outro aparelho (${aparelho}).` : "Você está na chamada em outro aparelho.",
  explicacao: "Entrar aqui tira o outro da chamada.",
  entrarAqui: "Entrar aqui",
  cancelar: "Cancelar",
  // A faixa do aparelho que foi tirado.
  tirada: "Você entrou na chamada em outro aparelho.",
  voltarParaCa: "Voltar para cá",
  dispensar: "dispensar",
  // Fora de uma sala por algo que a pessoa não fez (`fora_da_chamada`): a
  // moderação quis levá-la, ou o aparelho dormiu com ela na chamada.
  moderacao: (sala) =>
    sala ? `A moderação quer levar você para a sala ${sala}.` : "A moderação quer levar você para uma sala de voz.",
  entrar: "Entrar",
  agoraNao: "Agora não",
  dormiu: (noNavegador) =>
    `Você saiu da chamada porque o ${noNavegador ? "aparelho" : "computador"} dormiu.`,
  entrarDeNovo: "Entrar de novo",
  // A entrada sozinha da ligação não tira a conta de outro aparelho: quem
  // decide é a pessoa, pelo ENTRAR NA SALA (que pergunta).
  entradaSozinha: (aparelho) =>
    aparelho
      ? `Você já está nesta chamada em outro aparelho (${aparelho}). Toque em «Entrar na sala» para trazê-la para cá.`
      : "Você já está nesta chamada em outro aparelho. Toque em «Entrar na sala» para trazê-la para cá.",
});

/**
 * **A moldura do Ramal** (2.0.7, desktop; `ramal.js`). Os rótulos visíveis que
 * a moldura acrescenta a controles que já existiam: cada um é a palavra que o
 * nome acessível do controle já contém (o «Configurações» de «Abrir
 * configurações», o «Buscar» de «Buscar neste canal»), para que quem fala com
 * o computador diga o que vê. Na sala, o verbo é o do nome acessível que
 * `vestirASalaComoItem` escreve («Entrar na sala…», «Voltar à chamada…»).
 */
/** O aviso de versão nova (2.0.9): na entrada, nos Ajustes e no ajuste dele. */
const FRASES_DO_AVISO_DE_VERSAO = Object.freeze({
  titulo: (versao) => `Há uma versão nova: SEELE ${versao}`,
  linha: "Nada é baixado sem você pedir.",
  atualizar: "Atualizar",
  verOQueMudou: "Ver o que mudou",
  fechar: "Fechar este aviso",
  marca: "Ajustes, há versão nova",
  selo: "Nova",
  ajuste: "Procurar atualizações ao abrir",
  oQueVai: "O SEELE pergunta ao GitHub qual é a versão mais nova. Não envia sua conta, servidores ou conversas.",
  // Quem recebe as versões beta: a procura também pergunta ao serviço de
  // contas o selo da turma, com a sessão da conta e nada mais.
  oQueVaiNaBeta: "O SEELE pergunta ao GitHub qual é a versão mais nova. Como você é da turma beta, também consulta a conta do SEELE, para saber a versão da turma. Não envia servidores ou conversas.",
  naoGuardou: "Não foi possível guardar esta escolha.",
  naoAbriu: "Não foi possível abrir o navegador.",
});

const FRASES_DO_RAMAL = Object.freeze({
  remover: Object.freeze({
    cancelar: "Cancelar",
    aceitar: "Remover",
    amigo: (nome) => [`Remover ${nome} dos amigos?`, "O contato continua na Agenda. Você pode adicioná-lo de novo por lá."],
    servidor: (nome) => [`Remover ${nome} da lista?`, "O servidor continua funcionando. Guarde o convite ou o endereço se quiser entrar de novo."],
  }),
  inicio: "Início",
  entrada: Object.freeze({
    meusServidores: "Meus servidores",
    // O mesmo título, quando a lista chega vazia depois da entrada à vista
    // (`camada-servidores.js`, o ajuste do desenho): ele faz o papel da nota.
    nenhumServidor: "Nenhum servidor ainda",
    porConvite: "Entrar por convite",
    endereco: "Endereço, código ou link",
    nesteComputador: "Neste computador",
    preparar: "Prepare um servidor para sua comunidade.",
    terminal: "Pelo terminal",
  }),
  navegacao: "Navegação do servidor",
  preferencias: Object.freeze({
    pessoal: "Ajustes pessoais",
    pessoalAjuda: "Suas preferências de conta e deste aparelho.",
    servidor: "Servidor",
    gerenciar: "Gerenciar servidor",
    temaSemJanela: "A janela não acompanhou a mudança de cor. A escolha não foi salva.",
    versoes: "Versões locais",
    atualizar: "Atualizar o app",
    moderacao: "Moderação",
    nomePadrao: "Nome do perfil padrão",
    identidade: "O perfil padrão vale em todos os servidores, exceto onde você escolheu um perfil próprio.",
    semNome: "Ainda sem nome",
    gerenciarAjuda: "Configurações, pessoas e permissões deste servidor.",
    nomeEImagem: "Nome e imagem",
    cargos: "Cargos e permissões",
    regras: "Como funcionam os cargos",
    voltar: "Voltar",
    destino: (nome) => `Voltar para ${nome}`,
  }),
  semNome: "Servidor sem nome",
  amigos: "Amigos",
  pessoas: "Pessoas",
  configuracoes: "Configurações",
  adicionar: "Adicionar um servidor",
  buscar: "Buscar",
  suaChamada: "Sua chamada",
  salasDeVoz: "Salas de voz",
  aqui: "Você está aqui",
  entrar: "Entrar",
  voltar: "Voltar à chamada",
  lugares: (quantas) => (quantas === 0 ? "Vazia" : quantas === 1 ? "1 pessoa" : `${quantas} pessoas`),
  // O perfil no pé da coluna do Ramal.
  seuPerfil: "Seu perfil",
  // «Sua chamada» fora de uma sala: os controles da sala ficam à vista e apagados.
  cameraIndisponivel: "Câmera indisponível",
  telaIndisponivel: "Tela indisponível",
  cameraFora: "Câmera: entre numa sala de voz para ligar",
  telaFora: "Compartilhar tela: entre numa sala de voz para compartilhar",
  sairFora: "Sair da sala: você não está numa sala de voz",
  // As chaves de «Sua chamada» (marco 2): o nome e o estado escritos, como no
  // protótipo. A saída diz «Sair da sala», como no protótipo (marco 3); o nome
  // acessível do botão do núcleo diz o mesmo na tela do servidor
  // (`desenharORodapeDoOperador`). Na ligação pessoal continua «Sair da chamada».
  sairDaSala: "Sair da sala",
  sairDaChamada: "Sair da chamada",
  microfone: "Microfone",
  som: "Som",
  camera: "Câmera",
  compartilharTela: "Compartilhar tela",
  pararDeCompartilhar: "Parar de compartilhar",
  trocarTela: "Trocar tela",
  mudo: "Mudo",
  aberto: "Aberto",
  ligado: "Ligado",
  desligado: "Desligado",
  ligada: "Ligada",
  desligada: "Desligada",
  inativa: "Inativa",
  transmitindo: "Transmitindo",
  indisponivel: "Indisponível",
  modos: "Modos",
  modosRotulo: "Modos do microfone: abrir Ajustes, Microfone e som",
  // O cabeçalho, a trilha e as salas (marco 2), com as palavras do protótipo.
  novoServidor: "Novo servidor",
  ajustes: "Ajustes",
  convidar: "Convidar",
  mods: "MODs",
  configurarMods: "Configurar",
  permissoesDosMods: "Mods › Permissões",
  voltarAosMods: "Voltar aos mods",
  // A gestão de MODs no modal do Ramal (design de 18/12): instalados e
  // disponíveis, a busca, o rodapé que diz o que está pendente, e a folha de
  // um MOD com as permissões e a configuração que ele mesmo registra.
  gestaoDosMods: Object.freeze({
    partes: "Partes dos MODs",
    instalados: "Instalados",
    disponiveis: "Disponíveis",
    buscar: "Buscar MODs",
    voltar: "MODs",
    avancado: "Avançado",
    concluir: "Concluir",
    descartar: "Descartar",
    salvar: "Salvar alterações",
    salvando: "Salvando…",
    configurar: "Configurar",
    configurarNome: (nome) => `Configurar ${nome}`,
    ativar: (nome) => `Ativar ${nome}`,
    ativo: "Ativo",
    desativado: "Desativado",
    ativaAoSalvar: "Ativa ao salvar",
    desativaAoSalvar: "Desativa ao salvar",
    necessario: "Necessário",
    falta: "Falta neste computador",
    naoFunciona: (motivo) => `Não funciona: ${motivo}`,
    versaoEspecifica: (codigo) => `O servidor pede uma versão específica (código ${codigo}…)`,
    ativos: (n) => n === 1 ? "1 MOD ativo neste servidor" : `${n} MODs ativos neste servidor`,
    pendentes: (n) => n === 1 ? "1 alteração pendente" : `${n} alterações pendentes`,
    nenhumInstalado: "Nenhum MOD instalado",
    verDisponiveis: "Ver disponíveis",
    nenhumDisponivel: "Nenhum MOD disponível",
    verInstalados: "Ver instalados",
    nenhumResultado: "Nenhum resultado",
    limparBusca: "Limpar busca",
    catalogoFechado: "O catálogo ainda não foi consultado",
    catalogoNota: "O SEELE só consulta o catálogo quando você pede.",
    buscarNoCatalogo: "Buscar no catálogo",
    buscando: "Buscando…",
    instalar: "Instalar",
    instalarVersao: (versao) => `Instalar ${versao}`,
    reinstalar: "Reinstalar",
    instalando: "Instalando…",
    instalandoMod: (nome) => `Instalando ${nome}…`,
    tentarDeNovo: "Tentar novamente",
    naoInstalou: (nome) => `Não foi possível instalar ${nome}.`,
    voceTem: (versao) => `Você tem a versão ${versao || "?"}.`,
    outrasVersoes: (n) => n === 1 ? "Mais 1 versão em Avançado." : `Mais ${n} versões em Avançado.`,
    permissoes: "Permissões e acesso",
    configuracao: "Configuração",
    abrirConfiguracao: "Abrir configuração",
    versaoEApi: (versao, api) => `${versao} · API ${api}`,
    deQuem: (id, versao, api) => versao ? `${id} · ${versao} · API ${api}` : id,
    semAjustes: "Este MOD não oferece ajustes por aqui.",
    comAjustes: "A configuração deste MOD abre na aba Configuração.",
    ondeFicamAsPermissoes: "Quem pode usar cada ação deste MOD se define em Cargos, nos ajustes do servidor.",
    declara: "O que o MOD declara",
    nadaDeclarado: "Nada declarado.",
    maquina: "Acesso à máquina",
    semMaquina: "Não pede acesso à máquina.",
    porta: "Abre a porta do jogo, uma conexão até o jogo no computador de quem usa",
    programa: "Executa um programa na máquina de quem aceitar hospedar",
    rodaNaMaquina: "Roda na máquina de quem aceitar hospedar",
    rodaNoServidor: "Funciona no computador de quem hospeda",
    mudaAparencia: "Pode mudar a aparência do servidor",
    identificacao: "Identificação",
    codigo: (hash) => `Conteúdo ${hash}`,
    fonte: (repo) => `Código-fonte: ${repo}`,
  }),
  foraDaVoz: "Fora da voz",
  bilhete: (sala) => `Sua chamada · ${sala}`,
  transmite: (nomes) => `${nomes.join(", ")} ${nomes.length === 1 ? "transmite" : "transmitem"}`,
  verSala: "Ver sala",
  conectar: "Conectar",
  limiteDaSala: (n) => n === 1 ? "Limite de 1 pessoa" : `Limite de ${n} pessoas`,
  quemEsta: (sala) => `Quem está em ${sala}`,
  salas: (quantas) => (quantas === 1 ? "1 sala" : `${quantas} salas`),
  divisorias: Object.freeze({
    lateral: "Largura da barra lateral",
    canais: "Largura dos canais de texto",
    voz: "Altura das salas de voz",
    chamada: "Largura da chamada",
    pixels: (valor) => `${valor} pixels`,
    dica: (nome) => `${nome}. Arraste ou use as setas para ajustar. Dois cliques ou Enter restauram o tamanho padrão.`,
  }),
  painelDaSala: "A sala da sua chamada",
  comoEntrar: "Espie uma sala ou use Conectar para conversar.",
  chamadaRecolhida: "Chamada recolhida",
  voltarA: (sala) => `Voltar à chamada em ${sala}`,
  recolher: "Recolher",
  conectadaAVoz: "Conectada à voz",
  // O cabeçalho da chamada aberta no painel, como no protótipo (marco 3):
  // «Ampliar» dá à chamada a altura da conversa; «Tela cheia», com uma tela
  // no palco, é o TELA CHEIA do palco.
  ampliar: "Ampliar",
  restaurarTamanho: "Restaurar tamanho",
  telaCheia: "Tela cheia",
  // A folha «Seu perfil», com o título do protótipo (marco 4): «Editar meu
  // perfil». A pergunta do nome continua com o título dela.
  editarMeuPerfil: "Editar meu perfil",
  // A saída da folha, no canto, como o protótipo (marco 5): o mesmo botão que
  // era o CANCELAR do rodapé, com o mesmo caminho (`pedirParaSairDoPerfil`).
  // O SALVAR diz o que salva, como no protótipo; a prévia do cartão tem o
  // rótulo dela.
  fechar: "Fechar",
  cancelar: "Cancelar",
  salvarPerfil: "Salvar perfil",
  salvar: "Salvar",
  previa: "Prévia",
  fotoQuadrada: "Quadrada",
  proporcaoCapa: "16:9",
  formatosDoPerfil: "PNG, JPEG, WebP ou GIF · até 10 MB por imagem",
  fotosImediatas: "Foto e capa são salvas ao escolher ou remover.",
  personalizar: {
    onde: "Qual perfil editar",
    padrao: "Perfil padrão",
    aqui: "Perfil neste servidor",
    proprio: "Perfil próprio",
    conta: (nome) => nome ? "Perfil próprio da conta de " + nome : "Perfil próprio",
    segue: (nome) => nome + " usa seu perfil padrão",
    naoSegue: (nome) => nome + " usa um perfil próprio",
    vale: "Vale nos servidores em que você não personalizou seu perfil.",
    inicio: "Este perfil vale nos servidores sem personalização. Para usar outro em um servidor, abra seu perfil dentro dele.",
    excecao: (nome, apelido) => apelido ? "Em " + nome + " você continuará como " + apelido + "." : "Seu perfil em " + nome + " continuará como está.",
    local: (nome) => "As mudanças valem só em " + nome + ".",
    personalizar: (nome) => "Ao editar aqui, você cria um perfil só para " + nome + ".",
    usar: "Voltar ao padrão",
    repor: "Usar padrão",
    pergunta: (nome, apelido) => "Usar " + (apelido ? "o perfil de " + apelido : "o padrão") + " em " + nome + "? A foto e a capa também voltam ao padrão.",
    descartar: "Descartar os textos que você editou antes de trocar de perfil?",
    mudou: "O servidor mudou. Reabra o perfil para editar no servidor atual.",
    fechar: "Cancelar",
    salvarAqui: "Salvar neste servidor",
    salvarPadrao: "Salvar perfil padrão",
  },
});
