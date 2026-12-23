// O aceite dos MODs de um servidor: a tela que faltava — ADR 0045.
//
// # O que existia antes deste arquivo
//
// Tudo, menos a tela. O servidor anunciava a lista, o `seele-core` a recusava
// com `ConnectionError::ModsNaoAceitos`, e os três verbos de gravar o sim
// (`aceite_de_mods`, `aceitar_mods`, `esquecer_aceite_de_mods`) estavam
// registrados no `main.rs` — **chamados por ninguém**. O que a pessoa lia era
// uma frase no `frases.js` terminando em «A tela para ler e aceitar esta lista
// ainda não existe neste app.» A frase sobreviveu a esta tela, e uma tentativa
// que outra já tinha substituído ainda a levava à linha vermelha; desde o lote
// W2 da F5 essa recusa vai ao `seele.log`, e a frase manda entrar de novo, que
// é o que abre esta pergunta.
//
// Na prática: **um servidor com MOD habilitado não tinha como ser entrado pelo
// aplicativo.** O motor inteiro estava pronto e o produto não tinha a porta.
//
// # O que esta tela mostra, e o que ela recusa mostrar
//
// Ela mostra o que o produto **sabe**: identificador, versão, hash do conteúdo,
// repositório público, o que o MOD declara alcançar, e se ele roda na máquina
// de quem hospeda. Tudo isso vem do anúncio, que é o que o ADR 0045 manda pôr
// diante da pessoa antes de qualquer byte ser baixado.
//
// **Ela não mostra selo de procedência.** O protótipo de interface desenha
// «OFICIAL · ASSINADO» e «VERIFICADO», e eles não entram: nada neste produto
// hoje verifica assinatura de MOD — o indexador não está no ar. Um selo que o
// código não sustenta é pior que selo nenhum, porque ele é exatamente a coisa
// em que a pessoa se apoiaria para dizer sim sem ler o resto.
//
// # O que o sim significa
//
// Ele vale para **esta combinação** de servidor e conjunto de MODs. Trocou um
// MOD, trocou uma versão, entrou um novo: a identidade do conjunto muda e a
// pergunta volta. Quem grava isso é o Rust; esta tela só passa adiante a
// identidade que veio no anúncio, inteira e como chegou.

"use strict";

/** Para onde o teclado volta quando o diálogo fecha. */
let focoAntesDoAceite = null;

/**
 * O que este diálogo está perguntando agora — e a credencial da tentativa que
 * parou nele.
 *
 * **A credencial mora aqui, e só aqui, enquanto a pergunta está aberta** (lote
 * R da F5). É o token do convite, ou a senha do servidor, com que a batida
 * chegou: o servidor recusou os MODs **antes** de gastá-lo (`d0b98b9c`, da
 * F1), e a volta que aceita é a mesma tentativa, que precisa dele para passar
 * pela porta outra vez. Sem ele, num servidor fechado por convite e sem
 * portaria, a volta recebia CREDENCIAL RECUSADA.
 *
 * Aqui e não num lugar próprio porque a vida dela é a da pergunta: nasce
 * quando a pergunta abre e morre quando ela fecha, por qualquer porta —
 * aceitar (que a devolve à volta e fecha), recusar, Escape ou clicar fora. Um
 * segundo lugar teria de ser esquecido em cada uma dessas portas, e uma porta
 * esquecida é uma credencial que sobra.
 *
 * Só memória: nunca disco, nunca `localStorage`, nunca o console. O guarda
 * `a_credencial_da_tentativa_so_vai_ao_connect_e_morre_com_a_pergunta`, em
 * `tests/frontend.rs`, confere cada linha que a toca, e a `ajustes-v013.cjs`
 * a procura onde ela não pode estar.
 */
let aceitePendente = null;

const FORMAS_DO_ICONE = {
  tema: [["circle", { cx: 12, cy: 12, r: 8 }], ["path", { d: "M12 4a8 8 0 0 1 0 16z", fill: "currentColor" }]],
  pagina: [["rect", { x: 5, y: 5, width: 14, height: 14, rx: 3 }], ["path", { d: "M9 10h6M9 14h4" }]],
  pulso: [["path", { d: "M3 12h4l2-6 4 12 2-6h6" }]],
  mod: [["rect", { x: 5, y: 5, width: 14, height: 14, rx: 3 }]],
};

/** O desenho do cartão: tema, página (ou armazenamento), código no servidor, ou o genérico. */
function iconeDoMod(mod) {
  const alcances = Array.isArray(mod.reach) ? mod.reach : [];
  const qual = mod.tema ? "tema" : mod.no_servidor ? "pulso" : alcances.length ? "pagina" : "mod";
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "mods-icone");
  svg.setAttribute("aria-hidden", "true");
  for (const [tag, atributos] of FORMAS_DO_ICONE[qual]) {
    const forma = document.createElementNS(ns, tag);
    for (const [k, v] of Object.entries(atributos)) forma.setAttribute(k, String(v));
    svg.append(forma);
  }
  return svg;
}

/**
 * Desenha uma linha da lista.
 *
 * O alcance vem em etiquetas separadas, e não numa frase corrida, porque é o
 * que a pessoa compara entre um MOD e outro. «roda na máquina de quem hospeda»
 * fica **fora** da lista de alcances, numa linha própria: ela não é mais um
 * alcance entre outros — é código de terceiro rodando na máquina de outra
 * pessoa, e o ADR 0045 a separa pelo mesmo motivo.
 */
function linhaDeMod(mod, indice) {
  const linha = elemento("li", "mods-item");

  // A marca do cartão é o desenho do que o MOD mexe, como no desenho do aceite;
  // o número da ordem passa para o rótulo de leitura, que a tela não perde.
  const ordem = elemento("span", "mods-ordem");
  ordem.append(iconeDoMod(mod));
  ordem.title = `Mod ${indice + 1}`;
  const corpo = elemento("div", "mods-corpo");

  corpo.append(
    elemento("div", "mods-id", mod.id),
    elemento("div", "mods-versao", `versão ${mod.version}`),
  );

  const repo = elemento("div", "mods-repo");
  repo.append(elemento("span", "rotulo", "Código-fonte"), elemento("span", "", mod.repo || "Não informado"));
  corpo.append(repo);

  // O hash é o que prova que os bytes são os que foram revisados — ADR 0026,
  // «TLS diz de que servidor o arquivo veio, não quem o produziu». Cortado na
  // tela porque 64 caracteres empurram tudo, e inteiro no `title` para quem
  // precisa comparar.
  const hash = elemento("div", "mods-hash");
  const curto = (mod.hash || "").slice(0, 16);
  hash.append(elemento("span", "rotulo", "Conteúdo"), elemento("span", "", curto ? `${curto}…` : "sem código de conferência"));
  hash.title = mod.hash || "";
  corpo.append(hash);

  const alcances = elemento("div", "mods-alcances");
  if (Array.isArray(mod.reach) && mod.reach.length > 0) {
    for (const alcance of mod.reach) {
      alcances.append(elemento("span", "mods-etiqueta", alcance));
    }
  } else {
    // Sem a lista, e não com ela vazia: o servidor não disse, e o pacote não
    // está aqui para dizer.
    alcances.append(elemento("span", "mods-etiqueta mods-etiqueta-vazia", mod.reach === undefined ? "não informado pelo servidor" : "nada declarado"));
  }
  corpo.append(alcances);

  if (mod.no_servidor) {
    corpo.append(
      elemento(
        "p",
        "mods-servidor",
        "Funciona no computador de quem hospeda. Pode acessar a internet, o horário e o registro do servidor.",
      ),
    );
  }

  // **E a porta do tema** (`tema.porta` do `api/v6.json`; D-api-8): um MOD com
  // `"tema": true` pode mudar a aparência do servidor para todos que entram, e
  // não só a desta máquina. Também não é mais um alcance entre outros, e quem
  // aceita tem de saber disso antes de qualquer byte ser baixado.
  if (mod.tema) {
    corpo.append(
      elemento(
        "p",
        "mods-tema",
        "Pode mudar a aparência deste servidor para todos que entram: as cores, a fonte e o espaçamento.",
      ),
    );
  }

  linha.append(ordem, corpo);
  return linha;
}

/**
 * Abre a pergunta.
 *
 * @param {string} alvo      o servidor, como a pessoa o digitou
 * @param {Array}  mods      o que veio no anúncio
 * @param {string} conjunto  a identidade do conjunto, para gravar o sim
 * @param {string|null} credencial  o segredo com que a batida chegou, ou `null`
 */
async function abrirAceiteDeMods(alvo, mods, conjunto, credencial) {
  // **Uma pergunta que substitui outra limpa a credencial da antiga** (lote R,
  // sobra da rodada 1). A obtenção da antiga pode estar em curso, com a cópia
  // dela em `aceitarOsMods`; trocar só a referência deixava a credencial de lá
  // alcançável até a obtenção acabar. A mesma limpeza de `fecharAceiteDeMods`.
  if (aceitePendente) aceitePendente.credencial = null;
  aceitePendente = { alvo, conjunto, mods, credencial: credencial ?? null };
  // A pergunta que esta abertura gravou, para conferir depois do `await` que
  // ainda é a da tela.
  const pergunta = aceitePendente;
  // **O diálogo que já estava aberto não responde pela pergunta nova** (lote W3
  // da F5, rodada 3). `aceitePendente` acabou de trocar, e a lista, o servidor e o
  // texto do ACEITAR só são desenhados depois do `await` abaixo: até lá o
  // diálogo da pergunta antiga seguia na tela com o ACEITAR aceso, e o clique
  // gravava o sim da nova — consentimento trocado, a metade da corrida que a
  // conferência de depois do `await` não alcança. O desenho acende o botão de
  // novo; uma abertura que perdeu a vez não o toca, e quem tomou o lugar dela
  // o acende.
  $("mods-aceitar").disabled = true;
  focoAntesDoAceite = document.activeElement;

  // **Já houve um sim aqui, para outra lista?**
  //
  // É a pergunta que separa «nunca estive neste servidor» de «este servidor
  // trocou de MOD desde a última vez», e as duas pedem atenção diferente da
  // pessoa. Sem ela, quem entra num servidor conhecido lê a mesma tela da
  // primeira visita e não tem como saber que algo mudou — que é exatamente o
  // momento em que ler a lista importa mais.
  let anterior = null;
  try {
    anterior = await invoke("aceite_de_mods", { alvo });
  } catch (falha) {
    // Não saber se houve um sim antes não impede de perguntar agora. O aviso
    // some e o resto da tela vale.
    console.warn("aceite anterior:", falha);
  }

  // **Uma abertura que perdeu a vez não desenha** (lote W3 da F5, rodada 2).
  //
  // Daqui para baixo a função escreve no diálogo — a lista, a contagem, o
  // servidor, o aviso, o botão — e o abre. Se outra pergunta tomou o lugar
  // enquanto o aceite anterior era lido (duas recusas por MODs dentro da latência
  // de um `invoke`), esta abertura, a velha, terminava depois e repovoava a lista
  // por cima da nova, com `aceitePendente` já sendo a da nova: a pessoa lia a
  // lista de um pedido e ACEITAR gravava o conjunto do outro — consentimento
  // trocado, que é o que o ADR 0045 existe para não deixar acontecer.
  //
  // Pela referência, e não por «há uma pergunta aberta»: a nova também é uma. E
  // a pergunta que largou (fechada, ou esquecida por quem falhou ao abrir) também
  // não abre aqui. Vai só ao registro, como a recusa de uma tentativa que outra
  // substituiu (lote W2), e não falha: não houve erro, houve outra pergunta.
  if (aceitePendente !== pergunta) {
    registrarNoAnfitriao(
      "aceite-de-mods",
      `a abertura do diálogo de aceite dos mods de ${alvo} perdeu a vez para outra e não desenhou`,
      "aviso",
    );
    return;
  }
  const mudou = Boolean(anterior) && anterior !== conjunto;
  $("mods-mudou").hidden = !mudou;

  const camada = $("mods-aceite");
  $("mods-contagem").textContent =
    mods.length === 1 ? "1 mod" : `${mods.length} mods`;
  $("mods-alvo").textContent = alvo;
  repovoar($("mods-lista"), mods.map(linhaDeMod));
  $("mods-erro").hidden = true;
  $("mods-aceitar").textContent =
    mods.length === 1 ? "Aceitar 1 mod e entrar" : `Aceitar ${mods.length} mods e entrar`;
  $("mods-aceitar").disabled = false;
  $("mods-aceitar").dataset.daPasta = "";

  camada.hidden = false;
  // O foco vai para **recusar**, e não para aceitar. Um Enter distraído numa
  // pergunta sobre rodar código de terceiro não pode ser um sim.
  $("mods-recusar").focus();
}

/**
 * **A mesma pergunta, já dentro do servidor**: ele lista MODs que esta pessoa
 * não aceitou ali. Aceitos, eles sobem; recusados, nada roda, e a sessão segue.
 */
function perguntarPelosModsNaSessao(alvo, mods, conjunto) {
  // Uma pergunta da entrada em curso é de outra tentativa, e não perde a vez.
  if (aceitePendente) return;
  const abrindo = abrirAceiteDeMods(alvo, mods, conjunto, null);
  const pergunta = aceitePendente;
  pergunta.naSessao = true;
  abrindo.then(() => {
    if (aceitePendente === pergunta) $("mods-aceitar").textContent = mods.length === 1 ? "Aceitar 1 mod" : `Aceitar ${mods.length} mods`;
  }).catch((falha) => {
    registrarNoAnfitriao("aceite-de-mods", `o aceite dos mods de ${alvo}, já na sessão, não abriu: ${motivoEmTexto(falha)}`, "aviso");
    if (aceitePendente === pergunta) fecharAceiteDeMods();
  });
}

/**
 * Fecha e devolve o teclado a quem o tinha.
 *
 * **E esquece a credencial da tentativa**, que mora na pergunta: é esta linha
 * que a esquece quando a pessoa desiste — recusar, Escape, clicar fora — e
 * também quando ela aceita, porque `aceitarOsMods` passa por aqui antes da
 * volta e entrega a credencial só como argumento dela.
 */
function fecharAceiteDeMods() {
  $("mods-aceite").hidden = true;
  // **O campo antes da referência** (lote R, rodada 1). `aceitarOsMods` guarda
  // uma cópia da pergunta (`pergunta`) enquanto o catálogo responde, e soltar
  // só `aceitePendente` deixava a credencial alcançável por ela pelo tempo que
  // o catálogo travasse.
  if (aceitePendente?.naSessao) modsRecusadosNaSessao = true;
  if (aceitePendente) aceitePendente.credencial = null;
  aceitePendente = null;
  if (focoAntesDoAceite && document.contains(focoAntesDoAceite)) {
    focoAntesDoAceite.focus();
  }
  focoAntesDoAceite = null;
}

/**
 * A frase de quando o «não» não pôde ser desfeito: o sim aos MODs de `alvo`
 * ficou gravado, e a pessoa precisa saber disso e de onde desfazê-lo.
 *
 * Aqui, e não em `frases.js`: ela não é a frase de uma variante de erro — leva
 * o alvo e a falha de desfazer dentro dela — e só existe nesta pergunta. É a
 * razão de `camada-versoes.js` ter as próprias frases, e `frases.js` é editado
 * por outra frente.
 */
function simQueFicouGravado(alvo, falha) {
  return (
    `Sua autorização aos mods de ${alvo} continua salva.\n` +
    `Você recusou, mas não deu para desfazer a autorização anterior (${fraseDeErro(falha)}). ` +
    (typeof CASCA !== "undefined" && CASCA.modaisDoServidor
      ? "Para desfazer, vá em Mods › Permissões › Servidores com mods autorizados."
      : "Para desfazer, vá em Configurações › Mods › Servidores com mods autorizados.")
  );
}

/**
 * **Obtém o conjunto autorizado**, grava o sim, e tenta entrar de novo.
 *
 * **Por que a obtenção mora aqui, e não no laço que carrega os MODs.**
 *
 * Até a v0.11.0 aceitar gravava o sim e reconectava, e mais nada. O que era
 * exigido e não estava nesta máquina virava uma anotação — `sem-pacote` — que
 * só aparecia dentro da tela de MODs. O relato de campo foi «entrei como
 * convidado num servidor com MOD de estilo e a cor não mudou»: o pacote nunca
 * chegou, e nada na sessão disse isso a quem estava olhando.
 *
 * Obter aqui, e não no `carregarMods`, é o que mantém a promessa do aceite:
 * ele autoriza **aquele conjunto exato**, o que está escrito na tela e nada
 * mais. Um conjunto que mude depois é outra decisão e pede outro sim — por
 * isso o laço periódico continua sem baixar nada por conta própria.
 */
async function aceitarOsMods() {
  // A pergunta que este sim responde, guardada para ser conferida de novo
  // antes da volta: ver o fim desta função.
  const pergunta = aceitePendente;
  if (!pergunta) return;
  const { alvo, conjunto, mods } = pergunta;
  if ($("mods-aceitar").dataset.daPasta === "sim" && !(await instalarDaPasta())) return;
  const botao = $("mods-aceitar");
  const erro = $("mods-erro");
  botao.disabled = true;
  erro.hidden = true;

  const obtido = await obterOConjunto(mods ?? []);
  if (obtido !== true) {
    // **Não entra.** Entrar sem os pacotes é chegar à sessão sem o que o
    // servidor exige e descobrir depois, pela cor que não mudou. A tela fica
    // aberta com o motivo, e os dois caminhos que o documento pede — tentar de
    // novo, ou sair — continuam à mão: o botão volta, e recusar fecha.
    //
    // **Fora do catálogo, o caminho é a pasta, e ele fica aqui** (e2e da API
    // 8, 31/10): tentar de novo não muda nada, e fora de um servidor as
    // configurações nem têm a seção de MODs. O botão vira INSTALAR DA PASTA.
    botao.disabled = false;
    botao.dataset.daPasta = obtido === "fora-do-catalogo" ? "sim" : "";
    botao.textContent = obtido === "fora-do-catalogo" ? "Instalar de uma pasta" : "Tentar de novo";
    // No celular não há pasta (o nativo responde «nada escolhido» e o
    // navegador não instala dela): fora do catálogo, o botão sai e a frase
    // diz o caminho (design-celular, 05/12).
    botao.hidden = !!globalThis.CELULAR && obtido === "fora-do-catalogo";
    return;
  }

  // **Quem fechou a pergunta enquanto o conjunto chegava desistiu, e a volta
  // não sai** — lote R da F5.
  //
  // A obtenção leva tempo, e a pergunta continua aberta durante ela: RECUSAR,
  // Escape e clicar fora seguem à mão, e as três dizem a mesma coisa — sair da
  // pergunta não entra em lugar nenhum. Esta função seguia em frente mesmo
  // assim, e a janela entrava sozinha quando o pacote terminava de chegar, por
  // cima de uma tela que a pessoa tinha largado.
  //
  // Pela identidade, e não por «há uma pergunta aberta»: uma pergunta nova,
  // de outra batida, não é a que este sim respondeu.
  //
  // **E o sim não é gravado** (lote W da F5, ADR 0045). Ele era gravado antes
  // da obtenção: a volta não saía, mas na entrada seguinte neste servidor o
  // aceite batia, ninguém perguntava e o MOD rodava — contra o «não» que a
  // pessoa deu por último. `instalar_mod_do_catalogo` não lê o aceite, e por
  // isso a ordem pôde mudar: obter primeiro, gravar só depois desta conferência.
  if (aceitePendente !== pergunta) return;

  try {
    await invoke("aceitar_mods", { alvo, conjunto });
  } catch (falha) {
    // O sim não foi gravado. **Não tenta entrar**: entrar agora falharia de
    // novo pelo mesmo motivo, e a pessoa leria a mesma pergunta duas vezes sem
    // saber que o problema foi gravar.
    botao.disabled = false;
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
    return;
  }

  // **Quem desistiu enquanto o sim era gravado tem o «não» de volta.** A
  // gravação também espera, e RECUSAR, Escape e clicar fora seguem à mão
  // durante ela: a ordem nova não fecha essa janela, então o sim que terminou
  // de ser gravado depois da desistência é desfeito aqui, pelo mesmo verbo da
  // seção MODS de CONFIGURAÇÕES.
  //
  // **E se desfazer falhar, a tela diz** (lote W, rodada 1). O sim fica
  // gravado contra o «não», e a próxima entrada roda o MOD sem perguntar; a
  // falha ia só ao console. A pergunta já fechou, e quem desistiu está na
  // entrada: a frase vai à linha dela, com o lugar onde desfazer.
  if (aceitePendente !== pergunta) {
    try {
      await invoke("esquecer_aceite_de_mods", { alvo });
    } catch (falha) {
      const naEntrada = $("boot-erro");
      naEntrada.hidden = false;
      naEntrada.textContent = simQueFicouGravado(alvo, falha);
    }
    return;
  }

  // **A credencial da tentativa vai junto, para o mesmo alvo** — lote R da F5.
  //
  // Esta volta não é uma reconexão: é a mesma tentativa, que o servidor recusou
  // antes de gastar o convite. Ia sem ele, e num servidor fechado por convite e
  // sem portaria recebia CREDENCIAL RECUSADA — a pessoa aceitava e não entrava.
  //
  // Lida da pergunta aberta **agora**, e não no começo desta função: quem
  // desistiu durante a obtenção já teve a credencial esquecida, e ela não volta
  // de uma cópia tirada antes. Depois de lida, fechar a pergunta a esquece;
  // daqui em diante ela existe só como argumento desta volta, e some com ela,
  // entre a pessoa ou não.
  const credencial = aceitePendente?.credencial ?? null;
  const naSessao = pergunta.naSessao === true;
  fecharAceiteDeMods();
  // Já dentro do servidor não há a que voltar: os MODs aceitos sobem agora.
  if (naSessao) {
    modsRecusadosNaSessao = false;
    await carregarMods();
    return;
  }
  // A mesma porta de sempre. O aceite já está em disco, então esta tentativa
  // passa pelo ponto que recusou a anterior.
  await conectar(alvo, null, credencial);
}

/**
 * Põe nesta máquina o conjunto exato que acabou de ser autorizado.
 *
 * Devolve `true` quando tudo o que o servidor exige está no disco com o hash
 * exigido. Uma cópia local só vale se **bater o hash**: aceitar não é confiar
 * em qualquer versão que leve o mesmo nome.
 *
 * @param {Array} mods o anúncio, como a tela o mostrou
 */
async function obterOConjunto(mods) {
  const erro = $("mods-erro");
  const dizer = (frase) => {
    erro.hidden = false;
    erro.textContent = frase;
  };

  let instalados;
  try {
    instalados = await invoke("mods_instalados");
  } catch (falha) {
    dizer(`Não deu para ver os mods instalados: ${fraseDeErro(falha)}`);
    return false;
  }

  const temOExato = (m) =>
    instalados.some((i) => i.id === m.id && i.hash === m.hash);
  // O que não roda neste lugar não se baixa: não serve aqui. A marca vem do
  // anúncio do servidor 12 (`plataformas`, juntada pelo hash); um anúncio sem
  // ela — um anfitrião 11 — é «as duas», e baixa tudo, como sempre. O de fora
  // continua exigido pelo servidor do mesmo jeito: a casca só o pula, e a gestão
  // de MODs o mostra, dizendo por quê.
  let aqui = null;
  try { aqui = plataformaDaCasca(await invoke("plataforma")); } catch { /* sem lugar: nada é pulado */ }
  const daqui = mods.filter((m) => rodaAqui(m, aqui));
  const faltando = daqui.filter((m) => !temOExato(m));
  if (faltando.length === 0) return true;

  for (const [quantos, m] of faltando.entries()) {
    dizer(`Baixando ${m.id} (${quantos + 1} de ${faltando.length})…`);
    try {
      // **Obter, e não atualizar** (lote X da F5, ADR 0045): este pacote é o
      // que o servidor da pergunta exige, e não muda o que exige o servidor que
      // esta janela hospeda — nem depois de a pessoa desistir, quando a
      // obtenção ainda segue.
      await invoke("instalar_mod_do_catalogo", { id: m.id, versao: m.version, uso: "obter" });
    } catch (falha) {
      // **Nomeia o MOD, a etapa e o próximo passo.** «Falhou» sozinho manda a
      // pessoa adivinhar qual dos três, e o que fazer a respeito.
      //
      // **Fora do catálogo, tentar de novo não muda nada** (e2e da API 8,
      // 31/10): quem hospeda instalou o MOD de uma pasta, e ele nunca foi
      // publicado. O caminho que funciona é a mesma pasta, instalada aqui; a
      // revisão é o que o servidor confere (`temOExato`), então ela vai junto.
      if (falha?.NaoEstaNoCatalogo) {
        dizer(
          `${m.id} ${m.version} não está no catálogo. ` +
            (globalThis.CELULAR
              ? "O celular só instala mods do catálogo: peça ao dono do servidor para publicá-lo, ou entre pelo computador. "
              : "Peça a pasta do mod ao dono do servidor e use «Instalar de uma pasta», ou não entre. ") +
            `(Código da versão que o servidor pede: ${String(m.hash ?? "").slice(0, 8)}.)`,
        );
        return "fora-do-catalogo";
      }
      dizer(
        `Não deu para baixar ${m.id} ${m.version}: ${fraseDeErro(falha).replace(/\.\s*$/, "")}. ` +
          "Tente de novo ou não entre.",
      );
      return false;
    }
  }

  // **Conferir depois de obter, e não confiar no sucesso da obtenção.**
  // O catálogo pode ter servido outra coisa sob a mesma versão; o que vale é o
  // hash que o servidor exige. Sem esta volta, entrar aqui seria entrar com o
  // que o catálogo quis dar, e não com o que foi autorizado.
  dizer("Verificando…");
  try {
    instalados = await invoke("mods_instalados");
  } catch (falha) {
    dizer(`Não deu para verificar o mod baixado: ${fraseDeErro(falha)}`);
    return false;
  }
  const errados = daqui.filter((m) => !temOExato(m));
  if (errados.length > 0) {
    dizer(
      `O mod baixado é diferente do que o servidor pede (${errados
        .map((m) => m.id)
        .join(", ")}). Por segurança, você não vai entrar.`,
    );
    return false;
  }
  erro.hidden = true;
  return true;
}

/**
 * Se esta falha é a pergunta dos MODs, abre a tela e diz que tratou.
 *
 * O mesmo formato de `levarParaAEspera`: quem chama não precisa saber o que
 * aconteceu, só se ainda tem uma linha vermelha para escrever.
 *
 * `credencial` é o segredo com que esta batida chegou, e a pergunta o guarda
 * para a volta que aceita. Ver `aceitePendente`.
 *
 * **E se a pergunta não abrir, a falha não some** (lote W3 da F5). Devolver
 * `true` e deixar o `.catch` ao console era o mesmo defeito do clique em
 * ACEITAR: nem diálogo, nem linha vermelha — porque `conectar` entende o `true`
 * como «a pergunta tratou» —, e a credencial ficava na memória com uma pergunta
 * que ninguém vê e nenhuma porta fecha. Ver `perguntaNaoAbriu`.
 */
function levarParaOAceiteDeMods(motivo, alvo, credencial) {
  const pedido = motivo?.ModsNaoAceitos;
  if (!pedido) return false;
  // A tentativa de que esta recusa veio: `conectar` só chega aqui com a mais
  // nova (lote W2). Se outra começar antes de a pergunta falhar, a falha não
  // fala na tela.
  const desta = tentativas;
  const abrindo = abrirAceiteDeMods(alvo, pedido.mods ?? [], pedido.conjunto ?? "", credencial);
  // `abrirAceiteDeMods` grava a pergunta antes do primeiro `await`, então é
  // esta, e é por esta referência que a falha a fecha: uma pergunta que veio
  // depois dela não é a que falhou.
  const pergunta = aceitePendente;
  abrindo.catch((falha) => perguntaNaoAbriu(motivo, alvo, desta, pergunta, falha));
  return true;
}

/**
 * **A pergunta dos MODs que não abriu** — lote W3 da F5.
 *
 * Inalcançável hoje: `mods` e `conjunto` vêm decodificados do Rust, e o único
 * `invoke` de `abrirAceiteDeMods` está num `try`. Mas o que acontecia quando um
 * `mods` que não é lista chegasse era um `console.warn` e mais nada, e o pior
 * não era a tela calada: `abrirAceiteDeMods` grava `aceitePendente` — com a
 * credencial da tentativa — antes de rejeitar, e a pergunta ficava na memória
 * da janela sem diálogo, sem botão, sem Escape, sem clicar fora: a credencial
 * só saía na próxima pergunta.
 *
 * - **Vai ao `seele.log`**, com o alvo e o motivo, e nunca a credencial.
 * - **Fecha a pergunta que não abriu**, e só ela: `fecharAceiteDeMods` esquece
 *   a credencial. Se outra pergunta já a substituiu (que esquece a credencial
 *   da antiga ao abrir) ou a pessoa já a fechou, não há o que fechar, e fechar
 *   mataria a pergunta nova.
 * - **A linha vermelha da entrada fala**, com a frase de sempre da recusa por
 *   MODs: ela lista a lista e manda entrar de novo neste servidor, que é o que
 *   a pessoa pode fazer. É o ramo de `fraseDeErro` que o lote W2 deixou «para o
 *   caminho que um dia chegar».
 * - **Só se a tentativa ainda é a mais nova** (lote W2): a que outra
 *   substituiu não fala em lugar nenhum da tela, e fica no registro.
 * - **Se a frase da recusa também não se monta** — a mesma lista malformada
 *   que impediu a pergunta —, a linha vermelha diz a falha de abrir, que
 *   `fraseDeErro` sabe dizer de qualquer forma. Calar nesse ponto seria o
 *   defeito de novo.
 */
function perguntaNaoAbriu(motivo, alvo, desta, pergunta, falha) {
  registrarNoAnfitriao(
    "aceite-de-mods",
    `o diálogo de aceite dos mods de ${alvo} não abriu: ${motivoEmTexto(falha)}`,
    "aviso",
  );
  if (aceitePendente === pergunta) fecharAceiteDeMods();
  if (desta !== tentativas) return;
  let frase;
  try {
    frase = fraseDeErro(motivo);
  } catch {
    frase = fraseDeErro(falha);
  }
  const naEntrada = $("boot-erro");
  naEntrada.hidden = false;
  naEntrada.textContent = frase;
}

/**
 * A falha como texto para o `seele.log`: o `Error` pelo nome e pela mensagem
 * (o `JSON.stringify` de um `Error` é `{}`), o resto pelo `JSON`, e o tipo se o
 * `JSON` não couber (ciclo, `BigInt`). Nunca lança.
 */
function motivoEmTexto(falha) {
  try {
    return falha instanceof Error ? String(falha) : JSON.stringify(falha);
  } catch {
    return Object.prototype.toString.call(falha);
  }
}

/**
 * **O que `aceitarOsMods` não pegou por dentro** — lote W3 da F5.
 *
 * Todo `invoke` de `aceitarOsMods` está dentro de um `try` que escreve uma
 * frase (medido no W3: `mods_instalados` nas duas leituras, a obtenção e o
 * `aceitar_mods` voltando `Err` acendem o ACEITAR de novo, com o motivo), e a
 * volta é do `conectar`, que escreve a linha vermelha da entrada. O que
 * escapa é a **resposta de forma errada** (a lista de instalados que não é
 * lista, ou que tem um `null` dentro), que estoura em `.some` fora de qualquer
 * `try`. O produto não a manda hoje (`mods_instalados` devolve um `Vec`, e o
 * anúncio é decodificado no Rust), mas o que acontecia quando ela viesse era um
 * `console.warn`, o ACEITAR apagado e a tela sem uma palavra: «o produto sabe e
 * não conta». A medida do roteiro `aceite-de-mods.js` foi exatamente essa.
 *
 * Agora a tela diz, o ACEITAR volta, e o motivo vai ao `seele.log`.
 *
 * **Só a pergunta que falhou fala na tela**, a mesma regra da recusa de uma
 * tentativa substituída (lote W2): quem desistiu enquanto o aceite andava, ou
 * já está diante de outra pergunta, não lê o erro de uma que largou. Esse caso
 * vai só ao registro.
 *
 * **O registro leva o alvo e o motivo, e nunca a credencial** — nem o convite,
 * nem a senha. O motivo é o erro como a ponte o mandou, ou o `TypeError` da
 * casca; nenhum dos dois carrega o segredo da tentativa.
 */
function aceiteFalhou(pergunta, falha) {
  const alvo = pergunta?.alvo ?? "";
  registrarNoAnfitriao(
    "aceite-de-mods",
    `o aceite dos mods de ${alvo} rejeitou por dentro: ${motivoEmTexto(falha)}`,
    "aviso",
  );
  if (!pergunta || aceitePendente !== pergunta) return;
  const erro = $("mods-erro");
  erro.hidden = false;
  // O motivo em linhas próprias: `fraseDeErro` de uma falha que a casca não
  // sabe nomear tem três, e `#mods-erro` as mantém separadas (`pre-line`).
  erro.textContent =
    `Não deu para concluir a autorização dos mods de ${alvo}.\n` +
    `${fraseDeErro(falha)}\n` +
    "Tente de novo ou não entre.";
  $("mods-aceitar").disabled = false;
}

// ------------------------------------------------------------------- ligação

$("mods-aceitar").addEventListener("click", () => {
  // A pergunta que este clique responde, para a falha de dentro dela saber se
  // ainda é a que está na tela. Ver `aceiteFalhou`.
  const pergunta = aceitePendente;
  aceitarOsMods().catch((falha) => aceiteFalhou(pergunta, falha));
});

/**
 * O MOD que o catálogo não lista, pela pasta que quem hospeda passou: o mesmo
 * `instalar_mod` das configurações, antes do mesmo aceite. Quem confere se é o
 * MOD certo é `obterOConjunto`, pelo hash: uma pasta de outra revisão volta a
 * dizer qual o servidor exige. Fechar o diálogo do sistema não muda nada.
 * `true` quando há o que conferir.
 */
async function instalarDaPasta() {
  const botao = $("mods-aceitar");
  botao.disabled = true;
  let id;
  try {
    id = await invoke("instalar_mod");
  } catch (falha) {
    const erro = $("mods-erro");
    erro.hidden = false;
    erro.textContent = `O mod desta pasta não foi instalado: ${fraseDeErro(falha)}`;
    botao.disabled = false;
    return false;
  }
  botao.disabled = false;
  if (!id) return false;
  botao.dataset.daPasta = "";
  return true;
}
$("mods-recusar").addEventListener("click", fecharAceiteDeMods);

// Apertar fora recusa, como em toda camada deste app. É o gesto que todo mundo
// tenta primeiro, e aqui ele cai no lado seguro: sair da pergunta não entra em
// lugar nenhum e não grava sim nenhum.
fecharAoClicarFora("mods-aceite", fecharAceiteDeMods);

// Escape recusa, como em toda camada deste app. Recusar é o lado seguro: sair
// da pergunta não entra em lugar nenhum.
$("mods-aceite").addEventListener("keydown", (evento) => {
  if (evento.key === "Escape") {
    evento.preventDefault();
    fecharAceiteDeMods();
  }
});

// --------------------------------------------- a gestão, em CONFIGURAÇÕES
//
// O par da camada de cima. Aquela é de quem **entra** e responde à pergunta;
// esta é de quem **hospeda** e decide o que a sala exige — mais a metade que
// vale para todo mundo: desfazer um sim já dado.
//
// Os três verbos existiam desde a entrega do ADR 0045, registrados no `main.rs`
// e chamados por ninguém. Sem esta tela, habilitar um MOD só era possível
// editando o banco à mão.

/** Desenha uma linha da lista de instalados. */
// Os MODs que viraram parte do produto (`MODS_INCORPORADOS_AO_PRODUTO`)
// moram em `frases.js`: o ANTES DE HOSPEDAR e a frase da recusa também os
// leem, e `frases.js` carrega antes de todos. Aqui o LIGAR fica desabilitado e
// a linha diz por quê, antes de alguém tentar.

function linhaDeModInstalado(mod, hospedando) {
  // `hospedando` aqui é «esta tela pode mexer no conjunto»: quem hospeda, ou
  // o dono de um servidor remoto (2.0.5; ver `gestaoDosMods`).
  const linha = elemento("li");
  const caixa = elemento("div", "server-dispositivo mods-linha-gestao");

  const texto = elemento("span", "server-dispositivo-nome");
  texto.append(elemento("span", "mods-id", mod.id));

  // **Um MOD recusado aparece, e aparece dizendo por quê.** Escondê-lo faria a
  // pessoa que copiou a pasta procurar um MOD que o produto viu e descartou em
  // silêncio — «o produto sabe e não conta».
  if (mod.refused) {
    texto.append(
      elemento("span", "mods-recusado", `Não funciona: ${RECUSAS_DE_PACOTE[mod.refused] ?? mod.refused}`),
    );
    caixa.append(texto);
    linha.append(caixa);
    return linha;
  }

  texto.append(
    elemento("span", "mods-versao", `Versão ${mod.version} · código ${String(mod.hash || "").slice(0, 8)}`),
  );

  // **O estado, em quatro palavras que não se confundem** — U11.
  //
  // «Após ativar os MODs, permanece uma mensagem "instalado, e desligado".» A
  // frase era escrita uma vez, ao instalar, e ficava na tela enquanto a pessoa
  // ligava o MOD ao lado dela. A auditoria pediu «mensagens derivadas do estado
  // atual, distinguir instalado/selecionado/ativo/em execução».
  //
  // As quatro são quatro perguntas diferentes, e antes duas palavras
  // respondiam as quatro:
  //
  // - **instalado**: os bytes estão nesta máquina;
  // - **selecionado**: o rascunho desta tela o inclui, e o SALVAR ainda não foi;
  // - **ativo**: o servidor o exige agora;
  // - **em execução**: o código dele subiu nesta janela — e isso é `fase`,
  //   logo abaixo, porque só o carregador sabe.
  //
  // Derivado a cada desenho, e não guardado: um estado guardado é o que fica
  // para trás quando o de verdade muda.
  const remover = elemento("button", "botao-fantasma", "Apagar mod");
  remover.type = "button";
  remover.disabled = mod.enabled || modsExigidos.get(mod.id) === mod.hash;
  remover.title = remover.disabled ? "Desative e salve antes de apagar." : "Apagar do computador";
  remover.addEventListener("click", () => abrirConfirmacao(
    "Apagar mod?", `Apagar ${mod.id} deste computador? Os dados dos servidores continuam guardados.`,
    "Apagar mod", async () => {
      try {
        await invoke("apagar_pacote_do_cache", { hash: mod.hash });
        rascunho.delete(chaveDoPacote(mod));
        await desenharMods();
      } catch (falha) {
        $("mods-gestao-erro").textContent = fraseDeErro(falha);
        $("mods-gestao-erro").hidden = false;
      }
    },
  ));
  caixa.append(remover);
  const chave = chaveDoPacote(mod);
  const selecionado = rascunho.has(chave);
  const ativo = conjuntoNoServidor.has(chave);
  texto.append(elemento(
    "span",
    "mods-estado",
    ativo && selecionado ? "Ativo neste servidor"
      : selecionado ? "Vai ser ativado · salve para aplicar"
        : ativo ? "Vai ser desativado · salve para aplicar"
          : "Instalado, desativado",
  ));
  // **O que aconteceu com ele, por fase** — A06 da auditoria.
  //
  // A gestão dizia instalado e ligado, e nada mais. Tudo o que podia dar errado
  // — pacote ausente, versão diferente da exigida, catálogo sem resposta,
  // script que não carregou — morria no console, e num aplicativo empacotado o
  // console não é lugar nenhum. Quem usava via o MOD na lista e nenhum botão
  // dele na tela, sem próximo passo.
  const estado = modsExigidos.get(mod.id) === mod.hash ? estadoDosMods.get(mod.id) : null;
  if (estado) {
    const frase = FASES_DO_MOD[estado.fase];
    if (frase) {
      // Só o que deu certo fica com a cor de nota; o resto é recusa, e recusa
      // tem cor própria nesta casca. «Só noutra plataforma» não é falha (o MOD
      // está certo, só não é daqui) e fica com a cor de nota também.
      const tranquilo = ["carregado", "carregando", "so-noutra-plataforma"].includes(estado.fase);
      const classe = tranquilo ? "mods-versao" : "mods-recusado";
      texto.append(
        elemento("span", classe, estado.detalhe ? `${frase} — ${estado.detalhe}` : frase),
      );
    }
  }
  if (mod.server) {
    texto.append(
      elemento("span", "mods-servidor", "Funciona no computador de quem hospeda"),
    );
  }
  // **A porta do tema, numa linha própria** (rascunho da API 6, §9): um MOD
  // com ela pode pintar a aparência do servidor inteiro, e quem liga precisa
  // ler isso antes. Com dois ligados, só um pinta — a pergunta de QUEM PINTA
  // ESTE SERVIDOR, logo abaixo da lista.
  if (mod.tema) {
    texto.append(elemento(
      "span",
      "mods-servidor",
      mod.pinta ? "Muda a aparência deste servidor" : "Pode mudar a aparência do servidor",
    ));
  }
  caixa.append(texto);

  // **Para quem entrou, não há interruptor — há um fato.**
  //
  // Aqui ficava um botão DESLIGAR desabilitado, e um botão morto é uma
  // pergunta sem resposta: ele sugere que desligar seria possível noutro
  // momento, e desligar um MOD que o servidor exige **não** é uma decisão que
  // caiba a quem entrou. O conjunto foi acordado na porta; sair dele sem sair
  // do servidor seria estar na sessão fingindo cumprir o que não cumpre.
  //
  // Quem quer sair do conjunto sai do servidor, e isso a porta já oferece.
  if (!hospedando && modsExigidos.has(mod.id)) {
    caixa.append(elemento("span", "mods-exigido", "Necessário neste servidor"));
    linha.append(caixa);
    return linha;
  }

  // **O interruptor mexe no rascunho, e não no servidor.**
  //
  // Antes cada clique gravava na hora, e cada gravação acorda o anúncio — que
  // derruba quem está dentro. Relatado assim: «cada ativação expulsa o host da
  // sessão e exige nova entrada; ativar vários MODs repete o processo para
  // cada um». Agora o servidor só muda no SALVAR, e muda de uma vez.
  const ligadoNoRascunho = rascunho.has(chaveDoPacote(mod));
  // **O PERFIS agora é do produto** (0.19): o servidor recusa ligá-lo, e a
  // linha diz isso no lugar do interruptor. Quem o tinha ligado o vê desligado
  // pela migração, com os perfis já trazidos.
  if (MODS_INCORPORADOS_AO_PRODUTO.has(mod.id) && !ligadoNoRascunho) {
    texto.append(elemento("span", "mods-servidor mods-incorporado", FRASES_DOS_PERFIS.incorporado));
    const incorporado = elemento("button", "botao-fantasma", "Ativar");
    incorporado.type = "button";
    incorporado.disabled = true;
    incorporado.title = FRASES_DOS_PERFIS.incorporado;
    caixa.append(incorporado);
    linha.append(caixa);
    return linha;
  }
  const botao = elemento("button", "botao-fantasma");
  botao.type = "button";
  botao.textContent = ligadoNoRascunho ? "Desativar" : "Ativar";
  // Sem hospedar não há servidor em que ligar. Desabilitado **e** explicado
  // logo abaixo da lista: um botão morto sem motivo é uma pergunta sem resposta.
  botao.disabled = !hospedando;
  // O que está pendente é dito na própria linha, e não só no rodapé: quem rola
  // uma lista longa não vê o rodapé enquanto decide.
  if (hospedando && ligadoNoRascunho !== conjuntoNoServidor.has(chaveDoPacote(mod))) {
    botao.classList.add("mods-pendente");
    texto.append(
      elemento(
        "span",
        "mods-versao",
        ligadoNoRascunho ? "Vai passar a ser necessário" : "Não vai mais ser necessário",
      ),
    );
  }
  botao.addEventListener("click", () => {
    if (ligadoNoRascunho) rascunho.delete(chaveDoPacote(mod));
    else {
      // **Um pacote por MOD.** Ligar outro conteúdo do mesmo MOD substitui o
      // anterior no rascunho: um servidor não exige duas versões do mesmo MOD,
      // e deixar as duas marcadas diria que exige.
      for (const chave of [...rascunho]) {
        if (chave.split("\u0000")[0] === mod.id) rascunho.delete(chave);
      }
      rascunho.add(chaveDoPacote(mod));
    }
    desenharMods().catch((falha) => console.warn("desenhar mods:", falha));
  });
  caixa.append(botao);

  linha.append(caixa);
  return linha;
}

/**
 * A linha de um MOD que este servidor exige e que não está nesta máquina.
 *
 * Sem interruptor de propósito, pela mesma razão escrita em
 * `linhaDeModInstalado`: o conjunto foi acordado na porta, e quem entrou não
 * decide sobre ele. O que esta linha faz é o que faltava — **dizer** que ele é
 * exigido, dizer qual conteúdo, e dizer em que pé está.
 *
 * Ela aparece no alto da lista, antes do que está instalado: é o que está
 * faltando, e é o que a pessoa veio resolver.
 */
function linhaDeModQueFalta(id, hash) {
  const linha = elemento("li");
  const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
  const texto = elemento("span", "server-dispositivo-nome");
  texto.append(elemento("span", "mods-id", id));

  const estado = estadoDosMods.get(id);
  const frase = FASES_DO_MOD[estado?.fase];
  // Pela mesma razão da lista de cima: não estar nesta plataforma não é uma
  // falha, e não leva a cor de erro.
  const classe = estado?.fase === "so-noutra-plataforma" ? "mods-versao" : "mods-recusado";
  texto.append(
    elemento(
      "span",
      classe,
      frase && estado.detalhe
        ? `${frase} — ${estado.detalhe}`
        : (frase ??
          `O servidor pede uma versão específica (código ${String(hash).slice(0, 16)}…)`),
    ),
  );

  caixa.append(texto);
  caixa.append(elemento("span", "mods-exigido", "Necessário neste servidor"));
  linha.append(caixa);
  return linha;
}

/**
 * O que cada fase quer dizer para quem lê — A06.
 *
 * Identificador de um lado, frase do outro, como todo o resto desta casca: a
 * fase é escrita pelo carregador em `base.js`, e uma fase sem frase aqui
 * simplesmente não é desenhada, em vez de mostrar o identificador cru.
 *
 * «Carregado» é sobre os **bytes**, e a frase diz isso: se o MOD estourou
 * dentro da própria inicialização, o navegador avisa que carregou do mesmo
 * jeito. Quem sabe se ele terminou de subir é ele.
 */
const FASES_DO_MOD = {
  carregando: "Carregando o mod…",
  carregado: "Funcionando",
  "nao-carregou": "Não carregou. Reconecte para tentar de novo.",
  // **Carregou, e uma volta dele falhou.** Reconectar não conserta isto: o
  // código subiu. Quem precisa agir é quem escreveu o MOD, e a frase manda
  // olhar onde a razão está escrita — o erro vem ao lado desta linha.
  "falhou-rodando": "O mod teve um erro. Veja o motivo ao lado.",
  obtendo: "Procurando no catálogo…",
  "nao-obtive": "Não deu para baixar. Reconecte para tentar de novo.",
  "sem-pacote": "Este servidor precisa deste mod, e ele não está instalado.",
  "sem-aceite": "Parado: você ainda não aceitou este mod neste servidor.",
  "outra-versao": "A versão instalada é diferente da que o servidor pede.",
  descarregado: "Desativado: o servidor não precisa mais dele.",
  // O servidor o exige, e ele não roda neste lugar: o detalhe diz onde roda.
  "so-noutra-plataforma": "Este servidor precisa deste mod, mas ele não funciona neste aparelho.",
};

// ------------------------------------------------- o rascunho do conjunto
//
// **Por que existe.** Cada interruptor gravava no servidor na hora, e cada
// gravação acorda o anúncio, que encerra as sessões cujo conjunto mudou. Ligar
// três MODs derrubava o operador da própria sessão três vezes, e com ele todo
// mundo que estava lá. O documento de ajustes de 18/09 pede «no máximo um
// ciclo de reconexão por aplicação, não um por switch».
//
// O rascunho é a seleção pendente. O servidor continua com o conjunto dele até
// o SALVAR, que aplica tudo num ato — `aplicar_conjunto_de_mods`, que escreve
// numa transação e acorda o anúncio uma vez só.

// ------------------------------------------- a apresentação, quando há disputa

/**
 * Quem apresenta cada ponto da interface, quando mais de um MOD o substitui.
 *
 * # Por que esta escolha existe e é visível
 *
 * A API 4 permite a um MOD **substituir** a apresentação de uma pessoa, de um
 * canal ou da aparência do servidor. Dois MODs que peçam o mesmo ponto são uma
 * disputa, e o §6 do plano diz como ela não pode ser resolvida: «Nada de
 * "última resposta assíncrona vence".»
 *
 * Sem escolha registrada, a prioridade declarada decide — determinística e
 * estável. Com escolha, ela ganha: uma pessoa decidiu, e um número não.
 *
 * # Por que ela mora nesta máquina
 *
 * Porque a alternativa seria o servidor decidir a apresentação de quem entra
 * nele, e isso é uma decisão sobre a tela de outra pessoa. `localStorage` e
 * não o servidor, por destino: um MOD preferido aqui não vale no próximo
 * servidor, porque não é o mesmo conjunto de MODs.
 */
const PREFERENCIA_DE_APRESENTACAO = "seele.mods.apresentacao";

/**
 * A chave de uma preferência: **destino e ponto**.
 *
 * O registro de decisões descrevia isto como «por destino» e a chave era
 * global por ponto — a revisão de 20/09/2026 apontou a divergência. Ela
 * importa: escolher o PERFIS para apresentar pessoas num servidor não é
 * escolhê-lo em todos, porque nem todos têm o PERFIS instalado, e um deles
 * pode ter outro MOD no lugar.
 *
 * `alvoDaSessao()` mora em `tela-sessao.js` e é o identificador do destino.
 * Fora de sessão não há destino, e aí a chave é a global — o que preserva o
 * que já estava gravado e dá um lugar para a escolha de quem abre a gestão da
 * tela de entrada.
 */
function chaveDaPreferencia(ponto) {
  const alvo = typeof alvoDaSessao === "function" ? alvoDaSessao() : null;
  return `${alvo || "-"}\u0000${String(ponto)}`;
}

/** O mapa de preferências desta máquina, `{ destino + ponto: escolha }`. */
function preferenciasDeApresentacao() {
  try {
    const lido = JSON.parse(localStorage.getItem(PREFERENCIA_DE_APRESENTACAO) ?? "{}");
    return lido && typeof lido === "object" && !Array.isArray(lido) ? lido : {};
  } catch {
    // Armazenamento bloqueado, cheio ou com lixo dentro. Sem preferência é um
    // estado correto — a prioridade decide —, e não um erro a mostrar.
    return {};
  }
}

/**
 * Qual MOD apresenta este ponto, por escolha de quem usa esta máquina.
 *
 * Chamada de `tela-sessao.js` a cada linha do roster, então ela é lida do
 * cache e não do armazenamento: `localStorage.getItem` é síncrono e bloqueia o
 * quadro, e uma faixa com vinte pessoas o chamaria vinte vezes por retrato.
 *
 * Devolve `""` (automático), `":nativo"` (o SEELE desenha) ou o `id` de um MOD.
 * Os três são estados diferentes; ver `escolherSubstituicao`.
 */
let preferenciasLidas = null;
function modPreferidoPara(ponto) {
  preferenciasLidas ??= preferenciasDeApresentacao();
  const escolhido = preferenciasLidas[chaveDaPreferencia(ponto)];
  return typeof escolhido === "string" ? escolhido : "";
}

/** O cache é por destino: trocar de servidor o invalida. */
function esquecerPreferenciasLidas() {
  preferenciasLidas = null;
}

/**
 * A preferência que a tela **de fato** consulta para um ponto.
 *
 * `pessoa.avatar` e `pessoa.capa` não têm linha própria em QUEM DESENHA O QUE,
 * e herdam a de `pessoa.cartao` quando não há escolha deles (rascunho §4). `avatarContribuido`, em
 * `base.js`, decide por esta função, e «quem pinta cada lugar» a lê: uma
 * regra, e não duas cópias dela.
 *
 * @returns {string} `""` (automático), `":nativo"` (o SEELE desenha) ou o `id`
 *   de um MOD.
 */
function preferenciaConsultadaPara(ponto) {
  if (ponto === "pessoa.avatar" || ponto === "pessoa.capa") {
    return modPreferidoPara(ponto) || modPreferidoPara("pessoa.cartao");
  }
  return modPreferidoPara(ponto);
}

/**
 * Escolhe quem apresenta um ponto: um MOD, o nativo, ou o automático.
 *
 * **Três valores, e não dois** — R5 da revisão de 20/09/2026. «"Usar
 * apresentação padrão" volta à seleção automática de MODs, não ao cartão
 * nativo.» Apagar a preferência devolvia à prioridade, que é justamente o que
 * a pessoa acabou de recusar.
 *
 * @param {string} ponto O ponto de contribuição.
 * @param {string} id O `id` de um MOD, `":nativo"` para o desenho do SEELE, ou
 *   `""` para voltar ao automático.
 */
function escolherApresentacao(ponto, id) {
  preferenciasLidas = { ...preferenciasDeApresentacao() };
  const chave = chaveDaPreferencia(ponto);
  if (id) preferenciasLidas[chave] = String(id);
  else delete preferenciasLidas[chave];
  try {
    localStorage.setItem(PREFERENCIA_DE_APRESENTACAO, JSON.stringify(preferenciasLidas));
  } catch (falha) {
    // Dito, e não engolido: a escolha vale nesta sessão e não sobrevive ao
    // fechamento, e quem escolheu tem direito de saber disso.
    console.warn("preferência de apresentação não foi guardada:", falha);
  }
  // **O tema do servidor, na hora** (tarefa 17f): a escolha da aparência está
  // na chave dele, e sem reaplicar a troca só valia no retrato seguinte. Antes
  // de redesenhar a gestão, para a linha dizer o desfecho novo.
  if (ponto === "servidor.aparencia" && typeof reaplicarOTemaDoServidor === "function") {
    reaplicarOTemaDoServidor();
  }
  // O registro redesenha o que depende dela; ver `contribuicoesDosMods.avisar`.
  // `redesenharAsPessoas` também cala o som de quem deixou de desenhar — o de
  // uma substituição que perdeu, o de um cartão da API 3 sob «o SEELE desenha»
  // —, com a escolha nova já gravada acima; o que vem depois dela não tira nó
  // de MOD da tela. Ver `calarOsSonsQueSairamDaTela`, em `base.js`.
  if (typeof redesenharAsPessoas === "function") redesenharAsPessoas();
  if (typeof redesenharAvatares === "function") redesenharAvatares();
  desenharApresentacoes();
  desenharQuemPinta();
}

/**
 * A seção que mostra quem apresenta o quê — e as disputas.
 *
 * Sem ela, «Usar apresentação padrão» seria um botão para um problema que a
 * pessoa não tem como ver. O §6 pede os dois juntos: a escolha **e** a
 * visibilidade da disputa.
 */
function desenharApresentacoes() {
  const lista = $("lista-apresentacoes");
  const secao = $("mods-apresentacao");
  if (!lista || !secao) return;
  // **A escolha deste servidor, por ponto.** A preferência é gravada com o
  // destino na chave (`chaveDaPreferencia`), e `resumo` a pergunta pelo ponto:
  // passado o mapa gravado, a pergunta nunca achava a chave, e a gestão dizia
  // «(escolha automática)» de qualquer escolha — sem o botão de voltar ao
  // automático. `modPreferidoPara` é a leitura que a tela usa para desenhar,
  // exceto o avatar, que herda: sem escolha própria, a tela consulta a do
  // cartão (`preferenciaConsultadaPara`). A gestão lê a escolha própria de
  // cada ponto, de propósito: é a que esta linha grava, e a que «decidir
  // automaticamente» desfaz — a herdada aparece na aba DIAGNÓSTICO.
  const preferidos = new Map(
    Object.keys(PONTOS_DE_CONTRIBUICAO).map((ponto) => [ponto, modPreferidoPara(ponto)]),
  );
  const linhas = contribuicoesDosMods.resumo(preferidos, (id) => modsCarregados.has(id));
  // **A aparência pintada pelo tema do servidor** (tarefa 17f): o tema do
  // servidor não passa pelo registro de contribuições, e a linha dele não sai
  // de lá. Só quando nenhum MOD registrou a aparência — um MOD de janela ainda
  // a registra (D-api-2) —: com registro, a linha do registro é a que diz quem
  // vale.
  const doServidor = linhas.some((linha) => linha.ponto === "servidor.aparencia")
    ? null
    : aLinhaDoTemaDoServidor(oTemaDoServidorAqui(), modPreferidoPara("servidor.aparencia"));
  secao.hidden = linhas.length === 0 && !doServidor;
  if (secao.hidden) {
    lista.replaceChildren();
    return;
  }

  repovoar(lista, [...linhas, ...(doServidor ? [doServidor] : [])].map((linha) => {
    const { estado, nota, botoes } = linha === doServidor
      ? doServidor
      : oQueAGestaoDiz(linha, preferidos.get(linha.ponto) ?? "");
    const item = elemento("li", "server-dispositivo mods-linha-gestao");
    item.dataset.ponto = linha.ponto;
    const texto = elemento("div", "mods-linha-texto");
    texto.append(
      elemento("span", "mods-id", NOMES_DOS_PONTOS[linha.ponto] ?? linha.ponto),
      elemento("span", "mods-versao", estado),
    );
    if (nota) texto.append(elemento("p", "nota", nota));
    item.append(texto);

    // **Um seletor por lugar** (canvas `Config-mods`, 0.19): a escolha em vigor
    // é a opção marcada, e as outras são exatamente as que `oQueAGestaoDiz`
    // oferece — a mesma ação (`escolherApresentacao`), sem opção que não mude
    // nada. O rótulo de cada ação continua em `data-rotulo`, para quem a lê.
    const caixa = elemento("div", "mods-linha-botoes");
    const seletor = elemento("select", "mods-seletor");
    const idDoNome = `mods-ponto-${linha.ponto.replace(/[^a-z0-9]+/gi, "-")}`;
    const nomeDoPonto = texto.firstChild;
    nomeDoPonto.id = idDoNome;
    seletor.setAttribute("aria-labelledby", idDoNome);
    const doTema = linha === doServidor;
    const atual = (doTema ? modPreferidoPara("servidor.aparencia") : preferidos.get(linha.ponto)) ?? "";
    const opcao = (valor, rotulo, marcada) => {
      const no = elemento("option", "", rotuloDaEscolha(valor, doTema));
      no.value = valor;
      no.dataset.rotulo = rotulo;
      if (marcada) { no.selected = true; no.dataset.atual = "sim"; }
      return no;
    };
    seletor.append(opcao(atual, "", true));
    for (const { rotulo, escolha } of botoes) {
      if (escolha === atual) continue;
      seletor.append(opcao(escolha, rotulo, false));
    }
    seletor.disabled = seletor.options.length < 2;
    seletor.addEventListener("change", () => escolherApresentacao(linha.ponto, seletor.value));
    caixa.append(seletor);
    item.append(caixa);
    return item;
  }));
}

/**
 * O texto de uma opção do seletor de QUEM DESENHA O QUE, em caixa de frase
 * como o canvas o escreve: «decidir automaticamente», «usar seele/perfis»,
 * «apresentação do SEELE». O valor é a escolha gravada, e não o texto.
 */
function rotuloDaEscolha(valor, doTema) {
  if (valor === APRESENTACAO_NATIVA) return "visual padrão do SEELE";
  if (valor === "") return doTema ? "usar o tema do servidor" : "escolher automaticamente";
  return `usar ${valor}`;
}

/**
 * O que a linha de um ponto diz em QUEM DESENHA O QUE, e o que ela oferece —
 * sem desenhar nada.
 *
 * Separada de `desenharApresentacoes` para morrer no portão: a bancada de
 * node `contribuicoes-e-camadas.cjs` a roda sobre o registro de verdade, e o
 * desenho na página continua medido no Chromium.
 *
 * @param {object} linha Uma linha de `contribuicoesDosMods.resumo`.
 * @param {string} escolha A escolha desta máquina para o ponto, neste
 *   servidor: `""`, `APRESENTACAO_NATIVA` ou um `id`.
 * @returns {{ estado: string, nota: string, botoes: { rotulo: string, escolha: string }[] }}
 *   O estado em palavra, a nota de quem perdeu (vazia quando não há), e os
 *   botões, cada um com a escolha que ele grava.
 */
function oQueAGestaoDiz(linha, escolha) {
  // **O estado, em palavra, e os três são diferentes** — R5.
  //
  // «Apresentado por ninguém» dizia duas coisas ao mesmo tempo: «ninguém
  // substitui este ponto» e «você desligou a substituição». A pessoa que
  // apertou «usar apresentação padrão» não tinha como saber se tinha
  // funcionado.
  //
  // E o caso parcial de `resumo` — o escolhido, sem candidata no lugar de
  // todos (o alvo vazio), substitui o de quem declarou — é dito com as
  // palavras da aba DIAGNÓSTICO, que mora logo abaixo e lê o mesmo registro.
  //
  // Quando ninguém substitui o lugar de todos — só há substituições por
  // pessoa, como sempre no avatar —, a linha diz a escolha gravada desta
  // máquina (`resumo`). Sem escolha, ela continua «N contribuição(ões)», e
  // quem diz quem desenha cada pessoa é a aba.
  //
  // **No automático misto, todos os que desenham** (pendência 49, item 9):
  // quem vence o lugar de todos desenha todos, e quem vence o de alguém
  // desenha quem o declarou (`tambemDesenham`). Nomear só o primeiro dizia a
  // quem escreve o segundo que ele não desenha nada, com a aba logo abaixo
  // dizendo que ele desenha.
  const comoApresenta = linha.oSeeleDesenhaOutros
    ? ", para as pessoas que o mod indicou; os outros veem o visual padrão"
    : linha.automatica ? " (automático)" : "";
  const tambem = linha.tambemDesenham ?? [];
  const osOutros = tambem.length > 1
    ? `${tambem.join(" e ")}, cada um para as pessoas que indicou`
    : `${tambem.join("")} para as pessoas que indicou`;
  const estado = linha.ausente
    ? `Você escolheu ${linha.ausente}, mas ele não está ativo: usando o visual padrão`
    : linha.escolhidoNaoSubstitui
      ? `Você escolheu ${linha.escolhidoNaoSubstitui}, que está ativo mas não muda esta parte: usando o visual padrão`
      : linha.nativa
        ? "Visual padrão do SEELE: nenhum mod muda esta parte"
        : linha.escolhido && tambem.length
          ? `Automático: ${linha.escolhido} para todos, ${osOutros}`
          : linha.escolhido
            ? `Visual de ${linha.escolhido}${comoApresenta}`
            : `${linha.quantas} acréscimo(s) de ${linha.mods.join(", ")}`;
  // **A disputa é dita, e não resolvida em silêncio.** Um MOD preterido que
  // some sem explicação é a pessoa achando que o MOD não funciona.
  const nota = linha.preteridos.length && !linha.nativa
    ? `Outros mods também querem mudar esta parte: ${linha.preteridos.join(", ")}. `
      + "Escolha abaixo qual vale."
    : "";

  const botoes = [];
  // **«Usar» só quem pode desenhar este lugar.** Escolher um MOD que só
  // acrescenta não o faz desenhar nada: o SEELE desenha, e o botão mentiria.
  const podemDesenhar = new Set(linha.substituem);
  // **E nenhum «usar» para o que já vale.** O escolhido desta máquina não
  // ganha botão — um botão que não muda nada é uma pergunta sem resposta —, e
  // a escolha é a gravada, e não a disputa do alvo vazio: um MOD escolhido
  // pode não ter candidata ali, e só acrescentar pelo registro (D-m1 da
  // revisão do Lote Diagnóstico da correção ampla do Plano 1D). Sem escolha,
  // quem não ganha botão é quem vence no automático o lugar de todos, quando
  // alguém o pede.
  for (const candidato of linha.mods) {
    if (candidato === linha.escolhido || candidato === escolha || !podemDesenhar.has(candidato)) continue;
    botoes.push({ rotulo: `Usar ${candidato}`, escolha: candidato });
  }
  // **Voltar ao nativo é uma escolha, e não a ausência de uma.** Ela some
  // quando o SEELE já é a escolha desta máquina. E só então: com um escolhido
  // que não está de pé, ou que não substitui o lugar, o SEELE desenha, mas a
  // escolha é outra, e escolher o SEELE a muda — quando aquele MOD voltar, ou
  // passar a substituir o lugar, quem desenha continua sendo o SEELE.
  if (escolha !== APRESENTACAO_NATIVA) {
    botoes.push({ rotulo: "Usar visual padrão", escolha: APRESENTACAO_NATIVA });
  }
  // E desfazer a escolha, voltando ao automático. Só aparece quando há uma:
  // «voltar ao automático» estando no automático não faz nada.
  if (!linha.automatica) {
    botoes.push({ rotulo: "Escolher automaticamente", escolha: "" });
  }
  return { estado, nota, botoes };
}

/** O tema do servidor em vigor (`base.js`), ou nenhum. */
function oTemaDoServidorAqui() {
  return typeof temaDoServidorEmVigor === "undefined" ? null : temaDoServidorEmVigor;
}

/**
 * A linha da aparência quando quem a pinta é **o tema do servidor** — sem
 * desenhar nada (tarefa 17f; rascunho da API 6, §9).
 *
 * Na API 6 a metade de servidor de um MOD declara o tema, e quem vê ainda
 * pode preferir o desenho do SEELE nesta máquina. A escolha é a mesma
 * preferência de `servidor.aparencia` que a linha de um MOD que registra o
 * ponto grava (ele continua registrável, D-api-2); só a lista de onde a linha
 * sai é outra.
 *
 * @param {{ mod_id: string, desfecho?: { estado: string } } | null} tema O
 *   tema em vigor, ou nenhum.
 * @param {string} escolha A escolha desta máquina para a aparência, neste
 *   servidor: `""`, `APRESENTACAO_NATIVA` ou um `id`.
 * @returns {null | { ponto: string, estado: string, nota: string, botoes: { rotulo: string, escolha: string }[] }}
 */
function aLinhaDoTemaDoServidor(tema, escolha) {
  if (!tema) return null;
  const de = `o tema deste servidor, do mod ${tema.mod_id}`;
  const nativa = escolha === APRESENTACAO_NATIVA;
  // **O recusado é dito**, e não dado como pintando: a casca o mediu e não o
  // aplicou (pisos, tabela), e o SEELE desenha.
  const recusado = tema.desfecho?.estado === "recusado";
  const estado = nativa
    ? `Você escolheu o visual padrão neste aparelho; ${de} não vale aqui`
    : recusado
      ? `${de[0].toUpperCase()}${de.slice(1)} foi bloqueado neste aparelho; usando o visual padrão`
      : `Aparência definida pelo ${de.slice(2)}`;
  const nota = recusado && !nativa ? "O motivo está no relatório de erros deste computador (seele.log)." : "";
  const botoes = nativa
    ? [{ rotulo: "Usar tema do servidor", escolha: "" }]
    : [{ rotulo: "Usar visual padrão", escolha: APRESENTACAO_NATIVA }];
  // Uma escolha de MOD gravada — de um MOD que registra a aparência, e que
  // não está registrando agora — não muda nada aqui, e desfazê-la é uma
  // escolha.
  if (escolha && !nativa) botoes.push({ rotulo: "Escolher automaticamente", escolha: "" });
  return { ponto: "servidor.aparencia", estado, nota, botoes };
}

/**
 * O valor que quer dizer «o SEELE desenha, e nenhum MOD».
 *
 * Espelho de `NATIVO` em `mods-contribuicoes.js`. As duas cópias existem
 * porque a casca não importa módulos, e `a_apresentacao_nativa_tem_um_valor_so`
 * em `tests/frontend.rs` confere que elas não divergem.
 */
const APRESENTACAO_NATIVA = ":nativo";

/** Os pontos ditos em palavra de quem usa, e não no identificador da API. */
const NOMES_DOS_PONTOS = Object.freeze({
  "pessoa.identidade": "Como as pessoas aparecem",
  "pessoa.cartao": "O cartão de cada pessoa",
  "pessoa.avatar": "As imagens de cada pessoa no servidor",
  "pessoa.capa": "A capa de cada pessoa",
  "pessoa.detalhes": "O perfil detalhado de uma pessoa",
  "pessoa.acoes": "Ações sobre uma pessoa",
  "canal.item": "Como os canais aparecem na lista",
  "canal.cabecalho": "O cabeçalho de um canal",
  "compositor.ferramentas": "Ferramentas ao escrever",
  "sala.acoes": "Ações dentro de uma sala de voz",
  "servidor.navegacao": "Entradas na navegação",
  "servidor.aparencia": "A aparência do servidor",
  "redes": "A coluna de servidores",
  "operador.barra": "A barra de quem está conectado",
  "compositor": "A caixa de escrever",
  "status.barra": "A barra de baixo",
  "pessoas.lista": "A lista de pessoas",
  "conversa.mensagem": "Cada mensagem da conversa",
  "chamada.palco": "A área de telas da chamada",
});

// ------------------------------------------------ quem pinta cada lugar
//
// Especificação de 23/09, Parte II, «Diagnóstico para quem escreve MOD», item
// 3: para cada lugar, o MOD que vale, os que perderam a disputa, a preferência
// e o estado da mídia. Tudo aqui é leitura: nada escolhe, revoga ou grava.

/** Os onze pontos, na ordem da tabela da API, com tudo o que a aba diz de cada um. */
function quemPintaCadaPonto() {
  return Object.keys(PONTOS_DE_CONTRIBUICAO).map((ponto) => {
    const preferencia = preferenciaConsultadaPara(ponto);
    return {
      ...contribuicoesDosMods.quemPinta(ponto, preferencia, (id) => modsCarregados.has(id)),
      preferencia,
      herdada: ponto === "pessoa.avatar" && !modPreferidoPara(ponto) && preferencia !== "",
      // O que a linha de QUEM DESENHA O QUE diz do tema do servidor, ou nada.
      temaDoServidor: ponto === "servidor.aparencia"
        ? aLinhaDoTemaDoServidor(oTemaDoServidorAqui(), preferencia)?.estado ?? null
        : null,
      // As contagens da tarefa 5 (`base.js`): os identificadores que a lista
      // substituída ignora agora, e a região que esta casca não tem.
      ignorados: typeof identificadoresIgnorados === "undefined" ? 0 : identificadoresIgnorados.get(ponto) ?? 0,
      semARegiao: typeof aCascaTemARegiao === "function" && !aCascaTemARegiao(ponto),
      avisadasSemARegiao: typeof regioesAusentesAvisadas === "undefined" ? 0 : regioesAusentesAvisadas.get(ponto) ?? 0,
      midias: midiasDoPonto(ponto),
    };
  });
}

/** «1 pronta», «2 prontas». */
function emQuantidade(n, um, varios) {
  return `${n} ${n === 1 ? um : varios}`;
}

/** A preferência desta máquina, em palavra — inclusive o valor reservado. */
function fraseDaPreferencia(linha) {
  const dita = linha.preferencia === APRESENTACAO_NATIVA
    ? "visual padrão"
    : linha.preferencia || "automático (pela ordem de prioridade)";
  return linha.herdada
    ? `Preferência deste aparelho: a de «${NOMES_DOS_PONTOS["pessoa.cartao"]}» — ${dita}`
    : `Preferência deste aparelho: ${dita}`;
}

/**
 * O estado da mídia de quem pinta o ponto, ou nada quando não há o que contar.
 *
 * `midiasDoPonto` conta só a mídia de quem pinta: a de um MOD que perdeu
 * continua montada, e não está em uso. Por isso o vazio diz «em uso», e não
 * «montada» — com o SEELE escolhido, a mídia de quem perdeu existe.
 */
function fraseDaMidia(midias) {
  if (!midias) return "";
  const partes = partesDaMidia(midias);
  if (partes.length === 0) return "Nenhuma imagem ou som em uso";
  return `Imagens e sons: ${partes.join(" · ")}${porqueDaMidia(midias)}`;
}

/** As situações que têm alguém, em palavra: «1 carregando», «2 prontas». */
function partesDaMidia(midias) {
  const partes = [];
  if (midias.carregando) partes.push(`${midias.carregando} carregando`);
  if (midias.pronta) partes.push(emQuantidade(midias.pronta, "pronta", "prontas"));
  if (midias.recusada) partes.push(emQuantidade(midias.recusada, "recusada", "recusadas"));
  return partes;
}

/** Os motivos das recusas, depois de um travessão, ou nada. */
function porqueDaMidia(midias) {
  return midias.motivos.length ? ` — ${midias.motivos.join("; ")}` : "";
}

/**
 * A mídia da região e das páginas de cada MOD, uma frase por MOD.
 *
 * O bloco que a aba ganhou com a pendência 49, item 5: os onze lugares contam
 * a mídia de quem pinta cada um, e as superfícies de um MOD não são lugar
 * nenhum deles. A soma é `midiasDasPaginas`, em `base.js`.
 */
function frasesDaMidiaDosMods() {
  const porMod = midiasDasPaginas(superficiesDosMods);
  if (porMod.size === 0) return ["Nenhum mod com página aberta"];
  return [...porMod].map(([id, midias]) => {
    const partes = partesDaMidia(midias);
    return partes.length === 0
      ? `as páginas de ${id}: nenhuma mídia montada`
      : `as páginas de ${id}: ${partes.join(" · ")}${porqueDaMidia(midias)}`;
  });
}

/**
 * O que a linha de um ponto diz, uma frase por fato.
 *
 * **Os quatro fatos que a especificação pede**, nesta ordem: quem vale, quem
 * perdeu, a preferência desta máquina e o estado da mídia. Um fato por linha,
 * e não um parágrafo: quem abre esta aba está procurando **um** deles.
 *
 * **O caso parcial é dito.** Num ponto por alvo — o avatar é sempre por
 * pessoa —, o MOD escolhido pode valer para quem ele declarou e não ter
 * candidata para outra pessoa, que fica com o SEELE. `nativa` e `ausente`
 * falam só do ponto inteiro (`quemPinta`), e é `oSeeleDesenhaOutros` que diz
 * que o SEELE desenha os outros.
 */
function frasesDeQuemPinta(linha) {
  const frases = [];
  const ninguem = linha.contribuicoes === 0 && !linha.temaDoServidor;
  if (ninguem) {
    frases.push("Nenhum mod muda esta parte");
    if (linha.substituivel && linha.preferencia) frases.push(fraseDaPreferencia(linha));
    return frases;
  }
  if (linha.substituivel) {
    const osOutros = linha.oSeeleDesenhaOutros ? "; os outros veem o visual padrão" : "";
    // (O tema da API 3 em vigor, dito junto de «o SEELE desenha», saiu com o
    // corte: na 6, quem pinta a aparência é o tema do servidor, logo abaixo.)
    if (linha.temaDoServidor && linha.contribuicoes === 0) {
      // Na API 6, quem pinta a aparência é o tema do servidor, e não uma
      // contribuição: a mesma frase da linha de QUEM DESENHA O QUE.
      frases.push(linha.temaDoServidor);
    } else if (linha.ausente) {
      frases.push(`Você escolheu ${linha.ausente}, mas ele não está ativo: usando o visual padrão`);
    } else if (linha.escolhidoNaoSubstitui) {
      // De pé, e sem candidata aqui: o avatar que herda a escolha do cartão,
      // o escolhido que revogou o que tinha, o que só acrescenta.
      frases.push(linha.herdada
        ? `A escolha de «${NOMES_DOS_PONTOS["pessoa.cartao"]}» é ${linha.escolhidoNaoSubstitui}, que não muda `
          + "as fotos: usando o visual padrão"
        : `Você escolheu ${linha.escolhidoNaoSubstitui}, que está ativo mas não muda esta parte: `
          + "usando o visual padrão");
    } else if (linha.nativa) {
      frases.push("Visual padrão, por escolha deste aparelho");
    } else if (linha.substitui.length > 1) {
      frases.push(`Visual de ${linha.substitui.join(" e ")}, cada um para as pessoas que indicou${osOutros}`);
    } else if (linha.substitui.length === 1) {
      frases.push(osOutros
        ? `Visual de ${linha.substitui[0]}, para as pessoas que o mod indicou${osOutros}`
        : `Visual de ${linha.substitui[0]}`);
    } else {
      frases.push("Visual padrão do SEELE: nenhum mod muda esta parte");
    }
  }
  if (linha.acrescentam.length) frases.push(`Acrescentam: ${linha.acrescentam.join(", ")}`);
  const perderam = [...new Set(linha.perderam)];
  if (perderam.length) frases.push(`pediram e não receberam: ${perderam.join(", ")}`);
  if (linha.substituivel) frases.push(fraseDaPreferencia(linha));
  // **O que a casca deixou de fora, contado** (tarefa 5): sem isto, quem
  // escreve o MOD via a lista dele com gente faltando, ou a contribuição
  // sumida, e nenhuma palavra sobre o porquê.
  if (linha.ignorados > 0) {
    frases.push(
      `A ordem que o mod deu cita ${emQuantidade(linha.ignorados, "identificador", "identificadores")} ` +
        `de quem não está aqui, ou repetido: ${linha.ignorados === 1 ? "ignorado" : "ignorados"}`,
    );
  }
  if (linha.semARegiao) {
    frases.push(
      "Esta versão do app não tem esta parte: o que os mods registram aqui não aparece " +
        `(regiao-ausente; ${emQuantidade(linha.avisadasSemARegiao, "contribuição avisada", "contribuições avisadas")} nesta sessão)`,
    );
  }
  const midia = fraseDaMidia(linha.midias);
  if (midia) frases.push(midia);
  return frases;
}

/** Uma linha: o nome em palavra, o nome na API, e um fato por linha. */
function linhaDeQuemPinta(linha) {
  const item = elemento("li", "server-dispositivo mods-linha-gestao");
  item.dataset.ponto = linha.ponto;
  const texto = elemento("div", "mods-linha-texto");
  texto.append(
    elemento("span", "mods-id", NOMES_DOS_PONTOS[linha.ponto] ?? linha.ponto),
    elemento("span", "mods-versao", `na API: ${linha.ponto}`),
  );
  for (const frase of frasesDeQuemPinta(linha)) texto.append(elemento("span", "mods-versao", frase));
  item.append(texto);
  return item;
}

/**
 * Desenha «quem pinta cada lugar»: os onze, sempre — e, logo abaixo, a mídia
 * da região e das páginas de cada MOD.
 */
function desenharQuemPinta() {
  const lista = $("lista-quem-pinta");
  if (!lista) return;
  repovoar(lista, quemPintaCadaPonto().map(linhaDeQuemPinta));
  desenharAMidiaDosMods(lista);
}

/**
 * O bloco «as páginas de cada MOD», numa lista irmã da dos onze.
 *
 * **Irmã, e não mais uma linha dela.** A lista dos lugares é a lista inteira
 * deles — «os onze, sempre» —, e um MOD não é um lugar. Criada aqui na
 * primeira vez e reaproveitada depois, com as classes que a aba já usa: nem o
 * `index.html` nem a folha mudam por ela.
 */
function desenharAMidiaDosMods(lista) {
  let bloco = lista.nextElementSibling;
  if (bloco?.dataset.midiaDosMods !== "sim") {
    bloco = elemento("ul", "server-dispositivos");
    bloco.dataset.midiaDosMods = "sim";
    lista.after(bloco);
  }
  const item = elemento("li", "server-dispositivo mods-linha-gestao");
  const texto = elemento("div", "mods-linha-texto");
  texto.append(elemento("span", "mods-id", "A área e as páginas de cada mod"));
  for (const frase of frasesDaMidiaDosMods()) texto.append(elemento("span", "mods-versao", frase));
  item.append(texto);
  repovoar(bloco, [item]);
}

/** A aba está na frente? Só então vale redesenhar a cada mudança. */
function painelDeModsAberto() {
  return CASCA.modaisDoServidor?.modsAbertos() ?? !$("tela-server").hidden;
}

function quemPintaEstaAVista() {
  return painelDeModsAberto()
    && !$("painel-mods").hidden
    && !$("mods-painel-diagnostico").hidden;
}

// ------------------------------------------------- o modo de desenvolvedor
//
// Especificação de 23/09, Parte II, «Diagnóstico para quem escreve MOD», item
// 4: «um contorno com o nome de cada região sobre a tela, ligado nas
// configurações». Na 0.15.x as regiões são os onze pontos de contribuição.

/**
 * Onde cada ponto de contribuição é montado na tela.
 *
 * **Um seletor do produto sobre a própria marcação**, e não um contrato com
 * MOD: o ADR 0052 recusa seletor como API porque ninguém o escreveu, e este é
 * só o produto apontando para onde ele mesmo monta cada ponto — onde
 * `tela-sessao.js` põe o que `conteudoDasContribuicoes` e
 * `acoesDasContribuicoes` devolvem, `vestirAvatar` para os retratos e
 * `escreverOTemaDaSessao` para a aparência.
 * `todo_ponto_de_contribuicao_tem_onde_ser_contornado`, em `tests/frontend.rs`,
 * confere que cada ponto da tabela está aqui e que cada seletor ainda casa com
 * algo que a página tem ou que os scripts aplicam a um elemento.
 */
const CONTEINERES_DOS_PONTOS = Object.freeze({
  "pessoa.identidade": ".pessoa-identidade",
  "pessoa.avatar": "[data-pessoa-do-avatar]",
  "pessoa.capa": "[data-pessoa-da-capa]",
  "pessoa.cartao": "li.pessoa",
  "pessoa.detalhes": "#ficha-pessoa-corpo",
  "pessoa.acoes": ".ficha-acoes-de-mod",
  "canal.item": "#lista-linhas button[data-linha]",
  "canal.cabecalho": "#canal-cabecalho-mods",
  "compositor.ferramentas": "#compositor-ferramentas",
  "sala.acoes": ".roster-sala",
  "servidor.navegacao": "#lista-mods-navegacao",
  "servidor.aparencia": "#tela-sessao",
  "redes": "#trilha-mods",
  "operador.barra": "#operador-mods",
  "compositor": "#compositor-mods",
  "status.barra": "#telemetria-mods",
  "pessoas.lista": "#roster-mods",
  "conversa.mensagem": ".mensagem-miolo",
  "chamada.palco": "#palco-de-mods",
});

/** A chave desta preferência no armazenamento desta máquina. */
const PREFERENCIA_DE_DESENVOLVEDOR = "seele.mods.desenvolvedor";

/**
 * Quantos contornos cabem num desenho.
 *
 * Uma conversa longa tem um retrato por mensagem, e cada retrato é um lugar de
 * `pessoa.avatar`. Sem teto, rolar a conversa com o modo ligado desenharia
 * centenas de caixas por quadro.
 */
const TETO_DE_CONTORNOS = 300;

/** O observador, e o quadro pendente, enquanto o modo está ligado. */
const estadoDosContornos = { observador: null, quadro: 0 };

/** O modo está ligado nesta máquina? Sem armazenamento, não está. */
function modoDeDesenvolvedorLigado() {
  try {
    return localStorage.getItem(PREFERENCIA_DE_DESENVOLVEDOR) === "sim";
  } catch {
    // Armazenamento bloqueado: o modo começa desligado, que é o estado de
    // quem nunca o ligou.
    return false;
  }
}

/**
 * Liga ou desliga, pela marca da configuração, e guarda nesta máquina.
 *
 * `localStorage`, como a preferência de apresentação: é uma escolha desta
 * máquina, e não do servidor. Não conseguir guardar é dito no console, e não
 * impede o modo de valer nesta sessão.
 */
function ligarModoDeDesenvolvedor(ligado) {
  try {
    if (ligado) localStorage.setItem(PREFERENCIA_DE_DESENVOLVEDOR, "sim");
    else localStorage.removeItem(PREFERENCIA_DE_DESENVOLVEDOR);
  } catch (falha) {
    console.warn("o modo de desenvolvedor não foi guardado:", falha);
  }
  aplicarModoDeDesenvolvedor(ligado);
}

/**
 * Põe os contornos na tela, ou tira todos.
 *
 * **Nada aqui toma o teclado nem o clique.** A camada é `aria-hidden`, não tem
 * nada focável, e a folha a declara `pointer-events: none`: a barra de espaço
 * continua falando, e o canal embaixo de um contorno continua abrindo.
 * `o_modo_de_desenvolvedor_nao_toma_o_teclado_nem_o_clique` prende as três
 * coisas.
 */
function aplicarModoDeDesenvolvedor(ligado) {
  const camada = $("contornos-dos-pontos");
  const marca = $("mods-modo-desenvolvedor");
  if (marca) marca.checked = ligado;
  if (!camada) return;
  if (!ligado) {
    estadoDosContornos.observador?.disconnect();
    estadoDosContornos.observador = null;
    if (estadoDosContornos.quadro) cancelAnimationFrame(estadoDosContornos.quadro);
    estadoDosContornos.quadro = 0;
    window.removeEventListener("resize", agendarContornos);
    window.removeEventListener("scroll", agendarContornos, true);
    camada.replaceChildren();
    camada.hidden = true;
    return;
  }
  if (!estadoDosContornos.observador) {
    estadoDosContornos.observador = new MutationObserver((registros) => {
      // A camada mudando não conta: sem isto, desenhar os contornos pediria
      // outro desenho, e o laço não pararia nunca.
      if (registros.every((registro) => camada.contains(registro.target))) return;
      agendarContornos();
    });
    estadoDosContornos.observador.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      characterData: true,
    });
    window.addEventListener("resize", agendarContornos);
    // Na captura, porque a rolagem que importa é a dos painéis, e ela não sobe.
    window.addEventListener("scroll", agendarContornos, true);
  }
  agendarContornos();
}

/** Um desenho por quadro, por mais que a página mude nele. */
function agendarContornos() {
  if (estadoDosContornos.quadro) return;
  estadoDosContornos.quadro = requestAnimationFrame(() => {
    estadoDosContornos.quadro = 0;
    desenharContornos();
  });
}

/**
 * Um contorno por lugar à vista, com o nome do ponto como a API o chama.
 *
 * **À vista é dentro do recorte, e não só dentro da janela.** Uma lista rolada
 * deixa os itens que saíram por cima com caixa na janela — sobre o cabeçalho
 * do canal —, e quem os esconde é o `overflow` da lista. Cada ancestral que
 * corta o que transborda corta o contorno também: o nó que ficou todo fora não
 * é contornado, e o que ficou em parte é contornado só na parte que se vê.
 *
 * As comparações são estritas de propósito: um contêiner vazio (0×0) dentro do
 * recorte **está** à vista, e o contorno dele é o que mostra onde um MOD
 * entraria. Pela mesma razão a pergunta não é `elementFromPoint`: no meio de
 * um contêiner vazio está quem o cerca, e não ele. Um nó **com** área precisa
 * de mais: a interseção dele com o recorte tem de ter largura e altura, ou o
 * contorno seria um traço sobre nada.
 *
 * Passados `TETO_DE_CONTORNOS`, os lugares à vista que sobram são contados, e
 * o aviso diz quantos.
 */
function desenharContornos() {
  const camada = $("contornos-dos-pontos");
  if (!camada) return;
  const sessao = $("tela-sessao");
  // Só com a sessão na frente: fora dela nenhum ponto está montado, e a
  // camada ficaria desenhando o nada por cima da tela de entrada.
  if (!estadoDosContornos.observador || !sessao || sessao.hidden) {
    camada.replaceChildren();
    camada.hidden = true;
    return;
  }
  const largura = window.innerWidth;
  const altura = window.innerHeight;
  // **Uma página de MOD aberta cobre a célula da conversa**, por cima dela
  // (`.palco-de-paginas`, em `mods-superficies.css`), e o que ela cobre
  // continua no documento, com caixa. Contornado, o modo riscaria a página do
  // próprio MOD com os retratos, o cabeçalho do canal e as ferramentas de
  // escrever que estão embaixo dela (T7 M1 da revisão ampla do Plano 1D). Ela
  // é tratada como quem tapa: um nó inteiro dentro da área dela não está à
  // vista. Nenhum lugar do produto mora dentro de uma página — o que ela
  // mostra é do MOD —, então o que cai dentro da área dela é o que ela cobre.
  const tapada = document.querySelector(".palco-de-paginas:not([hidden])")?.getBoundingClientRect() ?? null;
  const caixas = [];
  // **O teto conta o que corta** (T7 M2 da revisão ampla do Plano 1D). Um
  // `break` aqui saía só do laço do ponto, e cada ponto seguinte saía na
  // primeira volta: os lugares do fim do mapa ficavam sem contorno e sem uma
  // palavra, e quem escreve o MOD concluía que o lugar dele não existe. Os
  // que passam do teto são contados com o mesmo critério de «à vista» dos
  // contornados — o custo de olhar cada nó já era pago pelos que o recorte
  // esconde —, e só o desenho para.
  let deFora = 0;
  for (const [ponto, seletor] of Object.entries(CONTEINERES_DOS_PONTOS)) {
    for (const no of document.querySelectorAll(seletor)) {
      // Sem retângulo nenhum é um nó fora da tela — escondido, ou dentro de
      // algo escondido. Um contêiner vazio **está** na tela, só sem área, e o
      // contorno dele é o que mostra onde um MOD entraria.
      if (no.getClientRects().length === 0) continue;
      const r = no.getBoundingClientRect();
      if (
        tapada
        && r.left >= tapada.left && r.right <= tapada.right
        && r.top >= tapada.top && r.bottom <= tapada.bottom
      ) {
        continue;
      }
      // O recorte: a janela, e cada ancestral que corta o que transborda.
      let cima = 0;
      let esquerda = 0;
      let baixo = altura;
      let direita = largura;
      for (let pai = no.parentElement; pai && pai !== document.body; pai = pai.parentElement) {
        const estilo = getComputedStyle(pai);
        if (estilo.overflowX === "visible" && estilo.overflowY === "visible") continue;
        const corte = pai.getBoundingClientRect();
        cima = Math.max(cima, corte.top);
        esquerda = Math.max(esquerda, corte.left);
        baixo = Math.min(baixo, corte.bottom);
        direita = Math.min(direita, corte.right);
      }
      if (r.bottom < cima || r.right < esquerda || r.top > baixo || r.left > direita) continue;
      const topo = Math.max(r.top, cima);
      const lado = Math.max(r.left, esquerda);
      const larguraVista = Math.min(r.right, direita) - lado;
      const alturaVista = Math.min(r.bottom, baixo) - topo;
      // **Um nó com área precisa de área à vista** (T7 M3 da revisão ampla do
      // Plano 1D). Encostado no recorte — o item que a rolagem deixou rente ao
      // topo da lista, `r.bottom` igual a `cima` — ou dentro de um recorte que
      // não tem altura, a interseção dele tem largura ou altura zero: nada
      // dele se vê, e o contorno saía como o traço de 2 px do `min-height` da
      // folha. O critério é a interseção, e não a caixa do nó: o vazio, sem
      // área, continua pelas comparações estritas de cima.
      if (r.width > 0 && r.height > 0 && (larguraVista <= 0 || alturaVista <= 0)) continue;
      if (caixas.length >= TETO_DE_CONTORNOS) {
        deFora += 1;
        continue;
      }
      const caixa = elemento("div", "contorno-de-ponto");
      caixa.dataset.ponto = ponto;
      caixa.style.setProperty("left", `${Math.round(lado)}px`);
      caixa.style.setProperty("top", `${Math.round(topo)}px`);
      caixa.style.setProperty("width", `${Math.round(Math.max(0, larguraVista))}px`);
      caixa.style.setProperty("height", `${Math.round(Math.max(0, alturaVista))}px`);
      caixa.append(elemento("span", "contorno-de-ponto-nome", ponto));
      caixas.push(caixa);
    }
  }
  const aviso = elemento(
    "p",
    "contornos-dos-pontos-aviso",
    typeof CASCA !== "undefined" && CASCA.modaisDoServidor
      ? "Modo de desenvolvedor · desative em Mods › Diagnóstico"
      : "Modo de desenvolvedor · desative em Configurações › Mods › Diagnóstico",
  );
  // Dentro do aviso, numa linha própria: é o mesmo canto da janela, e é o que
  // quem liga o modo já lê.
  if (deFora > 0) {
    aviso.append(elemento(
      "span",
      "contornos-dos-pontos-nota",
      `${emQuantidade(deFora, "ponto não contornado", "pontos não contornados")} (teto de ${TETO_DE_CONTORNOS})`,
    ));
  }
  caixas.push(aviso);
  camada.replaceChildren(...caixas);
  camada.hidden = false;
}

/**
 * O que estaria ligado se esta tela fosse salva agora, por `id\u0000hash`.
 *
 * **O par, e não o identificador.** Com o cache por conteúdo pode haver dois
 * pacotes do mesmo MOD nesta máquina — um que este servidor exige, outro que
 * outro servidor baixou —, e escolher um deles é a decisão que esta tela toma.
 * Guardar só o identificador diria «exija este MOD» sem dizer quais bytes, que
 * é a ambiguidade que o cache por conteúdo existe para acabar.
 */
const rascunho = new Set();

/** A chave de um pacote no rascunho: qual MOD, e quais bytes. */
function chaveDoPacote(mod) {
  return `${mod.id}\u0000${mod.hash}`;
}

/** O que o servidor exigia quando esta tela leu a lista. */
let conjuntoNoServidor = new Set();

/**
 * A identidade do conjunto sobre o qual este rascunho foi feito.
 *
 * É a base da conferência de conflito: se outro operador aplicou enquanto esta
 * tela estava aberta, gravar por cima apagaria a decisão dele em silêncio.
 */
let baseDoConjunto = "";

/** Impede o segundo envio enquanto o primeiro não voltou. */
let salvando = false;

/**
 * **Como esta tela pode mexer no conjunto** (2.0.5): `hospedando` (grava no
 * banco daqui), `remoto` (o dono pede ao servidor pelo fio, protocolo 19),
 * `servidor-precisa-atualizar` (o dono num servidor anterior ao 19),
 * `so-o-dono` ou `fora`. A resposta de `gestao_dos_mods`; quem confere de
 * novo, no pedido, é o servidor.
 */
let gestaoDosMods = "fora";

/** Quem espera o desfecho do SALVAR remoto (o evento `ConjuntoDeMods`). */
let esperandoOConjunto = null;

/**
 * O desfecho do pedido do dono, pela sessão da vista: o `Definido` (o sim já
 * foi gravado pela ponte; a queda com `ModsMudaram` vem logo depois e a tela
 * de fim volta sozinha) ou o `Recusado`, com o motivo.
 */
function modsAoEventoDoConjunto(mensagem) {
  const evento = mensagem?.payload?.evento ?? mensagem?.payload;
  const desfecho = evento?.ConjuntoDeMods;
  if (!desfecho || !esperandoOConjunto) return;
  esperandoOConjunto(desfecho);
}
Promise.resolve(listen("seele://event", modsAoEventoDoConjunto))
  .catch((falha) => console.warn("mods: ouvir o desfecho do conjunto", falha));

/** Espera o desfecho do SALVAR remoto, ou o prazo (o servidor pode baixar). */
function esperarODesfechoDoConjunto(prazoMs = 120_000) {
  return new Promise((resolver) => {
    const prazo = setTimeout(() => acabar({ semResposta: true }), prazoMs);
    function acabar(valor) {
      clearTimeout(prazo);
      esperandoOConjunto = null;
      resolver(valor);
    }
    esperandoOConjunto = (desfecho) => acabar(desfecho);
  });
}

/**
 * Os pacotes com a porta do tema, pela chave: o SALVAR lê do rascunho quantos
 * vão estar ligados, e avisa quando a escolha vai ser pedida.
 */
let pacotesComAPortaDoTema = new Set();

/** Impede a segunda escolha de quem pinta enquanto a primeira não voltou. */
let escolhendoQuemPinta = false;

/** O que muda do conjunto de pé para o rascunho. */
function pendencias() {
  // Os nomes que a pessoa lê são os identificadores; a chave é o par.
  const nome = (chave) => chave.split("\u0000")[0];
  const entram = [...rascunho].filter((c) => !conjuntoNoServidor.has(c));
  const saem = [...conjuntoNoServidor].filter((c) => !rascunho.has(c));
  // **Trocar de revisão é o mesmo nome nas duas listas.** Só o identificador
  // dava «Passa a exigir: x. Deixa de exigir: x.», e a pessoa não lia qual
  // revisão entra e qual sai (visto no app de verdade, no e2e da API 8). O
  // nome que está dos dois lados leva a revisão, como o cartão a escreve.
  const trocados = new Set(entram.map(nome).filter((id) => saem.some((c) => nome(c) === id)));
  const dizer = (chave) => {
    const [id, hash] = chave.split("\u0000");
    return trocados.has(id) && hash ? `${id} (revisão ${hash.slice(0, 8)})` : id;
  };
  return { ligar: entram.map(dizer), desligar: saem.map(dizer) };
}

/** Há edição por salvar? Lido de fora, pelo aviso de saída. */
function haRascunhoPorSalvar() {
  const { ligar, desligar } = pendencias();
  return ligar.length > 0 || desligar.length > 0;
}

/** Desenha a barra do rascunho: o que muda, e os dois botões. */
function desenharRascunho(hospedando) {
  const barra = $("mods-rascunho");
  const { ligar, desligar } = pendencias();
  const mudou = ligar.length > 0 || desligar.length > 0;

  // Sem hospedar não há conjunto a mudar, e a barra não tem o que dizer.
  barra.hidden = !hospedando;
  if (!hospedando) return;

  const frases = [];
  if (ligar.length > 0) frases.push(`Vão passar a ser necessários: ${ligar.join(", ")}`);
  if (desligar.length > 0) frases.push(`Não vão mais ser necessários: ${desligar.join(", ")}`);
  $("mods-pendentes").textContent = mudou
    ? `${frases.join(" · ")}. Nada disso vale antes de salvar.`
    : "Nada pendente: a lista está igual à do servidor.";

  // **Sem diferença, SALVAR não faz nada** — e um botão que não faz nada não
  // pode estar aceso. Salvar sem mudança ainda escreveria, e escrever ainda
  // acorda o anúncio: seria uma queda para todo mundo, por nada.
  $("mods-salvar").disabled = !mudou || salvando;
  $("mods-descartar").disabled = !mudou || salvando;
  $("mods-salvar").textContent = salvando ? "Salvando…" : "Salvar alterações";
}

/** Devolve o rascunho ao que o servidor exige agora. */
function descartarORascunho() {
  rascunho.clear();
  for (const id of conjuntoNoServidor) rascunho.add(id);
  $("mods-gestao-erro").hidden = true;
  desenharMods().catch((falha) => console.warn("desenhar mods:", falha));
}

/**
 * Aplica o rascunho inteiro, num ato.
 *
 * O que ele **não** faz: um laço sobre `aplicar_mod`. Cada chamada daquele
 * acorda o anúncio, e o ganho inteiro desta tela é que isso aconteça uma vez.
 */
async function salvarAlteracoes() {
  if (salvando || !haRascunhoPorSalvar()) return;
  const { ligar, desligar } = pendencias();
  const erro = $("mods-gestao-erro");
  erro.hidden = true;

  // **Ligar o segundo MOD de tema pede a escolha** (D-api-5): dito antes de
  // confirmar, e não descoberto depois, quando o MOD recém-ligado não pinta
  // nada. A escolha em si só vale com os dois ligados no servidor.
  const deTema = [...rascunho]
    .filter((chave) => pacotesComAPortaDoTema.has(chave))
    .map((chave) => chave.split("\u0000")[0]);
  const ligaUmDeTema = [...rascunho]
    .some((chave) => pacotesComAPortaDoTema.has(chave) && !conjuntoNoServidor.has(chave));
  const linhas = [
    "A lista de mods deste servidor vai mudar.",
    ligar.length > 0 ? `Entram: ${ligar.join(", ")}.` : "",
    desligar.length > 0 ? `Saem: ${desligar.join(", ")}.` : "",
    deTema.length > 1 && ligaUmDeTema
      ? `${deTema.join(" e ")} podem mudar a aparência, mas só um pode valer. ` +
        "Depois de salvar, escolha em «Mods que mudam a aparência»."
      : "",
    gestaoDosMods === "remoto" ? FRASES_DO_CONJUNTO_A_DISTANCIA.confirmacao : "",
    "Quem estiver no servidor vai ser desconectado e vai precisar aceitar a nova lista " +
      "no próprio aparelho, uma vez só, e não uma por mod.",
    "Ao salvar, você já autoriza esta lista e não vai ser perguntado de novo.",
  ].filter(Boolean);

  abrirConfirmacao(
    "Aplicar nova lista?",
    linhas.join("\n"),
    "Salvar",
    async () => {
      // **Trancado antes do `await`.** Sem isto, dois cliques rápidos mandam
      // dois conjuntos, e o segundo confere a base contra o que o primeiro
      // acabou de gravar.
      if (salvando) return;
      salvando = true;
      await desenharMods();
      try {
        const escolhidos = [...rascunho].map((chave) => {
          const partes = chave.split("\u0000");
          return { id: partes[0], hash: partes[1] };
        });
        if (gestaoDosMods === "remoto") {
          await salvarNoServidorRemoto(escolhidos);
          return;
        }
        await invoke("aplicar_conjunto_de_mods", {
          ligados: escolhidos,
          base: baseDoConjunto,
        });
      } catch (falha) {
        // **O conjunto mudou por baixo.** O rascunho é preservado: refazê-lo à
        // mão seria perder o trabalho de quem acabou de decidir. A tela
        // recarrega o que está de pé, e as pendências passam a ser contra ele.
        const mudou = falha?.ConjuntoMudou;
        erro.hidden = false;
        // O MOD que o produto incorporou (o PERFIS, na 0.19) é recusado com o
        // nome e a versão, e a frase diz o que aconteceu com os perfis.
        erro.textContent = mudou
          ? "O servidor mudou enquanto você editava. Nada foi salvo. Confira a lista e salve de novo."
          : falha?.ModIncorporado
            ? FRASES_DOS_PERFIS.incorporado
            : fraseDeErro(falha);
        salvando = false;
        if (mudou) baseDoConjunto = mudou.atual;
        await desenharMods();
        return;
      }
      salvando = false;
      await desenharMods();
    },
  );
}

/**
 * **O SALVAR do dono num servidor remoto** (2.0.5, protocolo 19): pede pelo
 * fio e espera o desfecho. O sucesso não precisa de frase: o servidor derruba
 * todo mundo com `ModsMudaram` logo depois, e a tela de fim volta sozinha
 * (o sim já está gravado). A recusa diz por quê, e nada mudou.
 */
async function salvarNoServidorRemoto(escolhidos) {
  const erro = $("mods-gestao-erro");
  const desfecho = esperarODesfechoDoConjunto();
  try {
    await invoke("definir_mods_do_servidor", { ligados: escolhidos, base: baseDoConjunto });
  } catch (falha) {
    esperandoOConjunto?.({ falhou: falha });
    await desfecho;
    erro.hidden = false;
    erro.textContent = falha === "ServidorPrecisaAtualizar"
      ? FRASES_DO_CONJUNTO_A_DISTANCIA.precisaAtualizar
      : falha === "NaoConectado"
        ? FRASES_DO_CONJUNTO_A_DISTANCIA.naoConectado
        : falha?.ModIncorporado
          ? FRASES_DOS_PERFIS.incorporado
          : fraseDeErro(falha);
    salvando = false;
    await desenharMods();
    return;
  }
  erro.hidden = false;
  erro.textContent = FRASES_DO_CONJUNTO_A_DISTANCIA.esperando;
  const resposta = await desfecho;
  salvando = false;
  if (resposta?.Definido) {
    erro.hidden = true;
  } else if (resposta?.Recusado) {
    erro.hidden = false;
    erro.textContent = fraseDaRecusaDoConjunto(resposta.Recusado);
    if (resposta.Recusado.motivo === "ConjuntoMudou" && resposta.Recusado.atual) {
      baseDoConjunto = resposta.Recusado.atual;
    }
  } else {
    erro.hidden = false;
    erro.textContent = FRASES_DO_CONJUNTO_A_DISTANCIA.semResposta;
  }
  await desenharMods();
}

/**
 * A pergunta de quem pinta este servidor, sem desenhar nada (D-api-5; tarefa
 * 17f.0 da F3).
 *
 * Um tema por servidor: com dois MODs com a porta ligados, só um pinta, e
 * quem hospeda escolhe qual — como escolhe quem desenha cada parte da tela.
 * Quem pinta é o que o servidor diz (`pinta`, de `mods_instalados`), e não uma
 * conta desta tela: o escolhido é guardado no banco do servidor.
 *
 * @param {object[]} instalados A lista de `mods_instalados`.
 * @param {boolean} hospedando Se esta janela hospeda: escolher é de quem
 *   administra.
 * @returns {{ pergunta: boolean, nota: string, linhas: { id: string, pinta: boolean }[] }}
 */
function aEscolhaDoTema(instalados, hospedando) {
  const comAPorta = hospedando
    ? instalados.filter((m) => m.enabled && m.tema && !m.refused)
    : [];
  if (comAPorta.length < 2) return { pergunta: false, nota: "", linhas: [] };
  const quemPinta = comAPorta.find((m) => m.pinta === true)?.id ?? null;
  const quantos = comAPorta.length === 2 ? "os dois" : `os ${comAPorta.length}`;
  const nota = quemPinta
    ? `${quemPinta} define a aparência deste servidor. Só um mod pode fazer isso por vez; os temas ` +
      "dos outros ficam guardados. A troca vale na hora para quem está no servidor."
    : `Nenhum dos ${comAPorta.length === 2 ? "dois" : comAPorta.length} define a aparência ainda: ` +
      `o primeiro que tiver um tema passa a valer. Escolha entre ${quantos}.`;
  return {
    pergunta: true,
    nota,
    linhas: comAPorta.map((m) => ({ id: m.id, pinta: m.pinta === true })),
  };
}

/** Desenha a pergunta de quem pinta este servidor, ou a esconde. */
function desenharAEscolhaDoTema(instalados, hospedando) {
  const secao = $("mods-aparencia-do-servidor");
  const { pergunta, nota, linhas } = aEscolhaDoTema(instalados, hospedando);
  secao.hidden = !pergunta;
  $("mods-aparencia-nota").textContent = nota;
  // **Linhas de rádio** (canvas `Config-mods`, 0.19): uma escolha entre N é um
  // grupo de rádio, e não N botões. A ação é a mesma (`escolherQuemPinta`); o
  // que já pinta é o marcado, e marcá-lo de novo não manda nada.
  const lista = $("lista-aparencia-do-servidor");
  lista.setAttribute("role", "radiogroup");
  lista.setAttribute("aria-label", "Mods que mudam a aparência");
  repovoar(lista, linhas.map(({ id, pinta }) => {
    const item = elemento("li", "server-dispositivo mods-linha-gestao mods-linha-radio");
    const rotulo = elemento("label", "mods-radio");
    const radio = elemento("input", "mods-radio-marca");
    radio.type = "radio";
    radio.name = "mods-quem-pinta";
    radio.value = id;
    radio.checked = pinta;
    radio.disabled = escolhendoQuemPinta;
    radio.addEventListener("change", () => {
      if (!radio.checked || pinta) return;
      escolherQuemPinta(id).catch((falha) => console.warn("escolher quem pinta:", falha));
    });
    const texto = elemento("span", "mods-linha-texto");
    texto.append(elemento("span", "mods-id", id));
    if (pinta) texto.append(elemento("span", "mods-estado", "Define a aparência"));
    rotulo.append(radio, texto);
    item.append(rotulo);
    return item;
  }));
}

/**
 * Faz de `id` o MOD que pinta este servidor.
 *
 * Sem confirmação, ao contrário do SALVAR: o conjunto exigido não muda,
 * ninguém cai, e o tema de quem está dentro troca na hora (`TemaMudou`).
 * Desfazer é escolher o outro.
 */
async function escolherQuemPinta(id) {
  if (escolhendoQuemPinta) return;
  escolhendoQuemPinta = true;
  const erro = $("mods-gestao-erro");
  erro.hidden = true;
  let recusa = null;
  try {
    await invoke("escolher_o_tema_do_servidor", { id });
  } catch (falha) {
    recusa = falha;
  } finally {
    escolhendoQuemPinta = false;
  }
  await desenharMods();
  // **A recusa depois do redesenho**, e não antes: `desenharMods` escreve no
  // mesmo lugar o que ele mesmo sabe (a lista que não veio, o catálogo do
  // servidor que não respondeu), e a recusa desta escolha sumiria debaixo.
  if (recusa) {
    erro.hidden = false;
    erro.textContent = fraseDeErro(recusa);
  }
}

/** Desenha as duas listas desta seção. */
/** Mantém uma revisão por MOD à vista, sem esconder as alternativas. */
function linhasDasRevisoes(instalados, hospedando) {
  const abertos = new Set([...$("lista-mods").querySelectorAll("details[open][data-mod]")]
    .map((no) => no.dataset.mod));
  const grupos = new Map();
  for (const mod of instalados) {
    if (!grupos.has(mod.id)) grupos.set(mod.id, []);
    grupos.get(mod.id).push(mod);
  }
  // **A lista é de opções para ESTE servidor** (hotfix da 0.19.1). Ela vem do
  // cache da máquina, que guarda toda versão que algum servidor já usou: num
  // servidor novo, a linha principal era a primeira da listagem — o ESTILO
  // 1.0.1 da API 2, que este SEELE nem roda —, e o PERFIS, que agora é do
  // produto, aparecia como opção. Medido no Mac de quem hospeda: 15 pacotes de
  // 4 MODs, lidos como «MODs de outro servidor». O que está em uso aqui vem
  // primeiro; depois a versão mais nova que este SEELE roda. Versão que ele
  // não roda não é opção: fica na manutenção local, que diz por quê e apaga.
  const emUso = (mod) => rascunho.has(chaveDoPacote(mod)) || mod.enabled;
  // Sem a lista de APIs (a resposta do Rust ainda não chegou), não filtra
  // por API — como `ultimaQueEsteBuildEntende`.
  const apis = Array.isArray(apisDeModAceitas) ? apisDeModAceitas : [];
  const roda = (mod) => !mod.refused && (apis.length === 0 || apis.includes(mod.api));
  return [...grupos].flatMap(([id, todas]) => {
    if (MODS_INCORPORADOS_AO_PRODUTO.has(id) && !todas.some(emUso)) return [];
    const revisoes = todas.filter((mod) => emUso(mod) || roda(mod));
    if (revisoes.length === 0) return [];
    const prioridade = (mod) => rascunho.has(chaveDoPacote(mod)) ? 2 : mod.enabled ? 1 : 0;
    revisoes.sort((a, b) => prioridade(b) - prioridade(a)
      || String(b.version).localeCompare(String(a.version), undefined, { numeric: true }));
    const principal = linhaDeModInstalado(revisoes[0], hospedando);
    if (revisoes.length === 1) return [principal];
    const item = elemento("li", "mods-revisoes");
    const detalhes = elemento("details", "");
    detalhes.dataset.mod = id;
    detalhes.open = abertos.has(id);
    const titulo = elemento("summary", "", `Outras versões de ${revisoes[0].name || id} (${revisoes.length - 1})`);
    const lista = elemento("ul", "mods-revisoes-lista");
    lista.append(...revisoes.slice(1).map((mod) => linhaDeModInstalado(mod, hospedando)));
    detalhes.append(titulo, lista);
    item.append(detalhes);
    return [principal, item];
  });
}

async function desenharMods() {
  let instalados = [];
  try {
    instalados = await invoke("mods_instalados");
  } catch (falha) {
    const erro = $("mods-gestao-erro");
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
  }

  // **A falha que não é de nenhum MOD** — A06. O carregador guarda sob a chave
  // vazia o caso em que o próprio catálogo do servidor não respondeu: aí não dá
  // para saber o que é exigido, e nenhuma linha da lista pode dizer isso por
  // ele. Sem esta frase, a tela mostraria MODs instalados e quietos, como se
  // estivesse tudo certo.
  const doCatalogo = estadoDosMods.get("");
  if (doCatalogo) {
    const erro = $("mods-gestao-erro");
    erro.hidden = false;
    erro.textContent =
      "Não deu para saber quais mods este servidor usa, e nenhum foi " +
      "carregado. Reconecte para tentar de novo.";
  }

  // Hospedar é o que decide se LIGAR vale. `mods_instalados` devolve `enabled`
  // falso para todos quando esta janela não hospeda, e não há como distinguir
  // isso de «nenhum ligado» olhando só a lista — daí a pergunta separada.
  let hospedando = false;
  try {
    hospedando = Boolean(await invoke("estou_hospedando"));
  } catch {
    hospedando = false;
  }
  // **O dono de um servidor remoto também mexe** (2.0.5, protocolo 19): sem
  // hospedar, a pergunta é à sessão da vista. Quem não é dono continua lendo
  // «Só o dono…»; o dono num servidor antigo lê que ele precisa atualizar.
  gestaoDosMods = "hospedando";
  if (!hospedando) {
    try {
      gestaoDosMods = String((await invoke("gestao_dos_mods")) ?? "fora");
    } catch {
      gestaoDosMods = "fora";
    }
  }
  const remoto = gestaoDosMods === "remoto";
  const semPoder = $("mods-sem-hospedar");
  semPoder.dataset.frase ??= semPoder.textContent;
  semPoder.textContent = gestaoDosMods === "servidor-precisa-atualizar"
    ? FRASES_DO_CONJUNTO_A_DISTANCIA.precisaAtualizar
    : semPoder.dataset.frase;
  semPoder.hidden = hospedando || remoto;

  // **De qual servidor esta tela fala.**
  //
  // Antes ela dizia «é do servidor que esta janela hospeda» e parava aí. Com a
  // lista de servidores guardados, quem tem dois não tinha como saber em qual
  // estava mexendo — e o conjunto de MODs é de um servidor, não da máquina.
  const alvo = $("mods-alvo-do-servidor");
  if (hospedando) {
    let qual = null;
    try {
      qual = await invoke("servidor_hospedado");
    } catch (falha) {
      console.warn("servidor hospedado:", falha);
    }
    let nome = null;
    if (qual) {
      try {
        const lista = await invoke("servidores_guardados");
        nome = lista.find((s) => s.id === qual)?.nome ?? null;
      } catch (falha) {
        console.warn("servidores guardados:", falha);
      }
    }
    // Sem identificador é o legado: a máquina que já hospedava antes de haver
    // lista. Dizer «o servidor de sempre» é mais honesto que inventar um nome.
    alvo.textContent = nome
      ? `Estas escolhas valem para: ${nome}`
      : "Estas escolhas valem para o seu servidor neste computador";
    alvo.hidden = false;
  } else if (remoto) {
    alvo.textContent = "Estas escolhas valem para o servidor em que você está";
    alvo.hidden = false;
  } else {
    alvo.hidden = true;
  }

  // **O conjunto de pé, e o rascunho por cima dele.**
  //
  // O rascunho só é semeado quando não há edição pendente. Refazê-lo a cada
  // desenho — e esta tela redesenha sozinha — apagaria o que a pessoa acabou
  // de marcar, no meio de ela marcar. Se o conjunto mudar por baixo enquanto
  // há rascunho, quem avisa é a conferência de conflito do SALVAR, que diz o
  // que houve em vez de escolher sozinha qual das duas decisões vale.
  const tinhaPendencia = haRascunhoPorSalvar();
  // O dono remoto lê o conjunto do anúncio do servidor (`modsExigidos`), e não
  // do banco daqui, que não é o dele.
  conjuntoNoServidor = remoto
    ? new Set([...modsExigidos].map(([id, hash]) => chaveDoPacote({ id, hash })))
    : new Set(instalados.filter((m) => m.enabled).map(chaveDoPacote));
  pacotesComAPortaDoTema = new Set(instalados.filter((m) => m.tema).map(chaveDoPacote));
  if (!tinhaPendencia) {
    rascunho.clear();
    for (const id of conjuntoNoServidor) rascunho.add(id);
    try {
      baseDoConjunto = remoto ? identidadeDoConjuntoExigido : await invoke("conjunto_exigido_agora");
    } catch (falha) {
      console.warn("conjunto exigido:", falha);
      baseDoConjunto = "";
    }
  }

  // **O que o servidor exige e não está aqui também é uma linha.**
  //
  // A lista era só `mods_instalados`, e o carregador anotava `sem-pacote` para
  // o que faltava. A anotação não tinha onde aparecer: a linha daquele MOD não
  // existia. Quem entrava num servidor que exige um MOD que esta máquina não
  // tem via a lista sem ele e nada mais — o produto sabia e não contava, que é
  // o defeito que o `CLAUDE.md` deste repositório nomeia como o mais caro.
  const faltando = [...modsExigidos]
    .filter(([id]) => !instalados.some((m) => m.id === id))
    .map(([id, hash]) => linhaDeModQueFalta(id, hash));

  const lista = $("lista-mods");
  const revisoes = linhasDasRevisoes(instalados, hospedando || remoto);
  if (faltando.length === 0 && revisoes.length === 0) {
    // Com pacotes no cache que não são opção (versões que este SEELE não roda,
    // o PERFIS), a lista sai vazia — e diz onde está o resto.
    repovoar(lista, [
      elemento(
        "li",
        "server-dispositivos-vazio",
        instalados.length === 0
          ? "Nenhum mod instalado neste computador"
          : "Nenhum mod neste servidor ainda. Instale pelo catálogo. As versões antigas estão em Manutenção.",
      ),
    ]);
  } else {
    repovoar(lista, [
      ...faltando,
      ...revisoes,
    ]);
  }

  desenharRascunho(hospedando || remoto);
  // Quem pinta é escolhido no banco de quem hospeda: à distância, ainda não.
  desenharAEscolhaDoTema(instalados, hospedando);
  desenharApresentacoes();
  desenharQuemPinta();
  // **A frase da última instalação não sobrevive ao redesenho** — U11.
  //
  // Ela dizia «instalado, e desligado» e ficava na tela enquanto a pessoa
  // ligava o MOD logo abaixo dela: uma afirmação verdadeira no instante em que
  // foi escrita e falsa dois cliques depois. A linha de cada MOD passou a dizer
  // o estado dele, derivado do que é verdade agora, e esta frase volta a ser o
  // que ela é — o resultado de um ato, que dura até a tela se redesenhar.
  if (catalogoJaRedesenhou) $("catalogo-estado").textContent = "";
  catalogoJaRedesenhou = true;
  await desenharOCache();
  await desenharAceites();
  // O que o computador aceitou rodar é do produto, e mora em `camada-maquina.js`.
  await desenharMaquinasAceitas();
}

// ------------------------------------------------------- a manutenção local
//
// Plano de isolamento de 18/09: «gerenciar espaço do cache sem chamar isso de
// configuração de MOD». O cache é endereçado pelo conteúdo, então cada versão
// que passou por aqui deixou uma pasta, e nada nunca a tirava.

// O tamanho é escrito pelo `emBytes` de `frases.js`, e não por um daqui: são
// duas telas mostrando a mesma grandeza, e duas escadas de unidade fariam o
// mesmo arquivo ter dois tamanhos no mesmo produto.

/**
 * A API que este aplicativo oferece, e as que ele executa.
 *
 * Escritas aqui e conferidas contra o Rust por `a_api_da_casca_bate_com_a_do_nucleo`
 * em `tests/frontend.rs`: duas cópias de um número são duas cópias que
 * discordam no dia em que só uma sobe, e esta é usada para dizer a alguém se o
 * problema está no aplicativo ou no pacote.
 */
// Na 0.17 a API 7 entra (as permissões de MOD dos cargos, ADR 0063), e a 6
// continua rodando: `seele_proto::mods::{MOD_API_VERSION, APIS_ACEITAS}`. A 8
// (`plataformas` no manifesto) entra na linha 2 ao lado delas.
const API_DESTE_APLICATIVO = 8;

/** Os pacotes guardados nesta máquina, com tamanho e com quem os exige. */
async function desenharOCache() {
  let pacotes = [];
  const erro = $("cache-erro");
  erro.hidden = true;
  try {
    pacotes = await invoke("pacotes_no_cache");
  } catch (falha) {
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
    return;
  }

  await desenharOsContadoresDaSessao();

  const total = pacotes.reduce((soma, p) => soma + Number(p.bytes ?? 0), 0);
  $("cache-total").textContent = pacotes.length === 0
    ? "Nenhum mod guardado."
    : `${pacotes.length} ${pacotes.length === 1 ? "mod" : "mods"}, ${emBytes(total)} no total.`;

  const lista = $("lista-cache");
  if (pacotes.length === 0) {
    repovoar(lista, []);
    return;
  }
  repovoar(
    lista,
    // Do maior para o menor: quem abre esta seção veio por espaço, e o que
    // ocupa mais é o que responde a pergunta que trouxe a pessoa aqui.
    [...pacotes]
      .sort((a, b) => Number(b.bytes ?? 0) - Number(a.bytes ?? 0))
      .map(linhaDePacoteNoCache),
  );
}

/**
 * Os contadores da sessão — etapa E2.
 *
 * Dois números e uma geração. O que eles respondem é a pergunta que uma tela
 * não responde: **sobrou alguma coisa da sessão anterior?** Um evento
 * descartado ou um comando recusado depois de uma saída quer dizer que algo da
 * execução passada continuou falando — e sem o contador isso é invisível,
 * porque o produto já os está recusando em silêncio, que é o certo a fazer com
 * eles e o errado a fazer com a informação.
 *
 * Zeros aparecem, e é de propósito: um contador que só se mostra quando é
 * diferente de zero é um contador que ninguém sabe que existe até o dia em que
 * precisa dele.
 */
async function desenharOsContadoresDaSessao() {
  const linha = $("sessao-contadores");
  if (!linha) return;
  try {
    const estado = await invoke("estado_da_sessao");
    const onde = estado.geracao === 0 ? "fora de sessão" : `sessão nº ${estado.geracao}`;
    // **E o que ainda está de pé do lado da janela.** Os dois números de cima
    // são do Rust e contam o que foi recusado; este é da interface e conta o
    // que **existe** — uma instância `encerrada` com recurso na lista é a forma
    // que «sobrou alguma coisa» tem quando ela acontece.
    const abertos = recursosDePe(modsCarregados);
    const sobra = abertos.length === 0 ? "" : ` · recursos de pé: ${abertos.join(", ")}`;
    // **Uma linha por instância nativa, com a identidade inteira.** Um total
    // não responde «qual delas não está saindo», que é a pergunta de quem abre
    // esta seção depois de desconfiar da máquina.
    const nativos = (estado.mods_nativos ?? [])
      .map(
        (m) =>
          `#${m.instancia} ${m.id} (sessão ${m.geracao}, ${m.hash}…)` +
          (m.encerrando ? " encerrando" : "") +
          ` · fila ${m.entrada_na_fila}↓/${m.saida_na_fila}↑` +
          (m.saida_recusadas + m.entrada_recusadas > 0
            ? ` · recusadas ${m.entrada_recusadas}↓/${m.saida_recusadas}↑`
            : ""),
      )
      .join(" | ");
    linha.textContent =
      `${onde} · ${estado.eventos_descartados} eventos e ` +
      `${estado.comandos_recusados} comandos recusados por serem de uma sessão encerrada` +
      sobra +
      (nativos ? ` · nativos: ${nativos}` : "");
  } catch (falha) {
    linha.textContent = "";
    console.warn("contadores da sessão:", falha);
  }
}

/** Uma linha da manutenção local. */
function linhaDePacoteNoCache(pacote) {
  const linha = elemento("li");
  const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
  const texto = elemento("span", "server-dispositivo-nome");
  // **O nome, e não o hash** — U10. «MODs antigos aparecem como hashes
  // compridos, `api-too-old`, versão vazia e 0 B. O usuário perde a identidade
  // do pacote justamente quando precisa atualizá-lo.» O identificador vem do
  // manifesto mesmo quando o manifesto foi recusado; só quando nem o JSON abriu
  // é que sobra o nome da pasta, e aí ele é o que há.
  texto.append(elemento("span", "mods-id", pacote.id));
  const medidas = [
    pacote.version ? `Versão ${pacote.version}` : "Versão não informada",
    emBytes(pacote.bytes),
    `${String(pacote.hash).slice(0, 12)}…`,
  ];
  texto.append(elemento("span", "mods-versao", medidas.join(" · ")));

  // **A incompatibilidade explicada, com o caminho de saída** — U10.
  //
  // `api-too-old` era tudo o que a tela dizia, e é um código de erro: ele não
  // responde a pergunta que quem lê tem, que é «e agora?». A resposta depende
  // de qual dos dois lados está para trás, e é o número da API que a decide.
  if (pacote.recusado) {
    const nossa = API_DESTE_APLICATIVO;
    const dele = Number(pacote.api) || 0;
    const explicacao = dele === 0
      ? "Não deu para ler as informações deste mod; ele não vai funcionar, e não dá "
        + "para saber de que versão ele é."
      : dele > nossa
        ? "Este mod foi feito para uma versão mais nova do SEELE. "
          + `Atualize o SEELE em Configurações › Atualização. (Versão dos mods: ${dele}; este SEELE: ${nossa}.)`
        // **As APIs 3, 4 e 5 não sumiram: rodam no Servidor 0.15**
        // (o corte da API 6; tarefa 13 do plano da F3). Quem tem um MOD
        // delas tem dois caminhos, e a frase diz os dois: a versão dele para
        // a API 6, quando existir, ou o Servidor 0.15 pelo launcher, que as
        // roda como sempre rodou.
        : APIS_DO_SERVIDOR_0_15.includes(dele)
          ? "Este mod foi feito para uma versão antiga do SEELE (servidor 0.15). "
            + "Procure uma versão nova dele no catálogo, ou hospede com a versão 0.15 do servidor, pela tela de versões do SEELE, que roda o mod como está. "
            + `(Versão dos mods: ${dele}; este SEELE: ${APIS_ACEITAS_DITAS_E}.)`
          // Uma mais velha que essas, como as do layout antigo, nenhum
          // servidor de hoje roda (lote 58-1, rodada 2): só a versão nova serve.
          : "Este mod foi feito para uma versão que nenhum servidor atual usa. "
            + "Procure uma versão nova dele no catálogo. "
            + `(Versão dos mods: ${dele}; este SEELE: ${APIS_ACEITAS_DITAS_E}; servidor 0.15: ${APIS_DO_SERVIDOR_0_15_DITAS}.)`;
    texto.append(elemento("span", "mods-recusado", explicacao));
  }
  caixa.append(texto);

  // **Exigido não ganha botão morto, ganha frase.** Um botão desabilitado
  // sugere que apagar seria possível noutro momento — e seria, depois de
  // desligar o MOD naquele servidor, que é outro ato e mora no bloco de cima.
  if (pacote.exigido_aqui) {
    caixa.append(
      elemento("span", "mods-exigido", "Em uso neste servidor"),
    );
    linha.append(caixa);
    return linha;
  }

  const botao = elemento("button", "botao-fantasma");
  botao.type = "button";
  botao.textContent = "Apagar";
  botao.addEventListener("click", () => {
    apagarUmPacote(pacote.hash).catch((falha) =>
      console.warn("apagar pacote:", falha),
    );
  });
  caixa.append(botao);
  linha.append(caixa);
  return linha;
}

/** Tira um pacote do disco e redesenha as duas listas. */
async function apagarUmPacote(hash) {
  const erro = $("cache-erro");
  erro.hidden = true;
  try {
    await invoke("apagar_pacote_do_cache", { hash });
  } catch (falha) {
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
  }
  // As duas: um pacote que sai do cache sai também da lista de instalados.
  await desenharMods();
}

/** A lista de servidores a quem esta máquina já disse sim. */
async function desenharAceites() {
  let aceites = [];
  try {
    aceites = await invoke("aceites_de_mods");
  } catch (falha) {
    console.warn("aceites:", falha);
  }
  const lista = $("lista-aceites");
  if (aceites.length === 0) {
    repovoar(lista, [
      elemento("li", "server-dispositivos-vazio", "Você ainda não autorizou mods em nenhum servidor"),
    ]);
    return;
  }
  repovoar(
    lista,
    aceites.map((aceite) => {
      const linha = elemento("li");
      const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
      const texto = elemento("span", "server-dispositivo-nome");
      texto.append(elemento("span", "mods-id", aceite.alvo));
      // A identidade do conjunto, cortada: são 64 caracteres, e o que importa
      // na tela é distinguir um sim de outro, não lê-lo inteiro.
      texto.append(
        elemento(
          "span",
          "mods-versao",
          `lista ${String(aceite.conjunto).slice(0, 12)}…`,
        ),
      );
      caixa.append(texto);
      const botao = elemento("button", "botao-fantasma");
      botao.type = "button";
      botao.textContent = "Desfazer";
      botao.addEventListener("click", () => {
        esquecerUmAceite(aceite.alvo).catch((falha) =>
          console.warn("esquecer aceite:", falha),
        );
      });
      caixa.append(botao);
      linha.append(caixa);
      return linha;
    }),
  );
}

/** Desfaz um sim e redesenha. */
async function esquecerUmAceite(alvo) {
  try {
    await invoke("esquecer_aceite_de_mods", { alvo });
  } catch (falha) {
    const erro = $("mods-gestao-erro");
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
  }
  await desenharAceites();
}

/** Escolhe uma pasta e instala o que houver nela. */
async function instalarUmMod() {
  const erro = $("mods-gestao-erro");
  const botao = $("mods-instalar");
  erro.hidden = true;
  botao.disabled = true;
  try {
    const id = await invoke("instalar_mod");
    // `null` é a pessoa tendo fechado o diálogo. Não é falha e não merece
    // frase: desistir de escolher é uma resposta.
    if (id) {
      erro.hidden = false;
      erro.classList.add("mods-aviso-bom");
      erro.textContent = `${id} foi instalado e está desativado. Ative quando quiser usar.`;
    }
  } catch (falha) {
    erro.hidden = false;
    erro.classList.remove("mods-aviso-bom");
    erro.textContent = fraseDeErro(falha);
  } finally {
    botao.disabled = false;
  }
  await desenharMods();
  // **QA-05: o catálogo em mãos também envelheceu.** Instalar por pasta muda o
  // que está nesta máquina, e é disso que a lista do catálogo tira o JÁ
  // INSTALADO e o ATUALIZAR. Sem esta linha, ela continuava marcando como
  // instalada a versão que acabou de ser substituída — e fechar e reabrir as
  // configurações não resolvia, porque o que estava velho era a lista em
  // memória, não a tela.
  if (catalogoEmMaos) await desenharCatalogoEmMaos();
}

$("mods-salvar").addEventListener("click", () => {
  salvarAlteracoes().catch((falha) => console.warn("salvar mods:", falha));
});
$("mods-descartar").addEventListener("click", descartarORascunho);

$("mods-instalar").addEventListener("click", () => {
  instalarUmMod().catch((falha) => console.warn("instalar mod:", falha));
});

// ------------------------------------------------------ o catálogo, no cliente
//
// A outra metade do ADR 0045, e a que não existia: o indexador tinha gerador,
// assinador e site — 167 testes — e o cliente não tinha **uma linha** sobre o
// catálogo. Nem a chave pública de MOD estava embutida.
//
// **Nada é consultado ao abrir a seção.** A busca sai de um botão, pela mesma
// regra do botão de atualizar (ADR 0026): um produto que fala com a rede por ter
// sido aberto é um produto que conta a alguém que ele foi aberto.

/** O que o catálogo devolveu na última busca, para instalar sem buscar de novo. */
let catalogoEmMaos = null;
/**
 * A tela já se redesenhou desde a última instalação?
 *
 * O resultado de uma instalação é dito e dura **um** desenho: o seguinte já
 * tem, na linha do próprio MOD, o estado que é verdade agora.
 */
let catalogoJaRedesenhou = false;

/** O nível de avaliação, escrito como a pessoa lê. */
const NIVEIS = {
  oficial: "Oficial",
  verificado: "Verificado",
  "com-notas": "Publicado com observações",
};

/**
 * As versões da API de MOD que este build aceita. Vem do Rust.
 *
 * Vazio até a resposta chegar, e vazio quer dizer «não sei» — ver
 * `ultimaQueEsteBuildEntende`, que nesse caso não filtra nada em vez de
 * esconder tudo.
 */
let apisDeModAceitas = [];

/**
 * A última versão publicada que **este** build sabe executar.
 *
 * **Era a última da lista, e isso quebrava no dia seguinte a toda subida de
 * API.** O catálogo lista tudo o que já foi publicado; a última entrada pode
 * pedir uma API que este build não tem. Oferecê-la faz quem ainda não atualizou
 * apertar instalar e receber uma recusa — e não lhe dá caminho de volta para a
 * versão que funciona para ele, que está publicada logo acima, na mesma lista.
 *
 * O runbook da v0.12.0 escreveu este conserto e o deixou por fazer. Ele voltou
 * na subida para a API 5.
 *
 * **Sem a lista, não filtra.** Se a resposta do Rust não chegou, `apisDeModAceitas`
 * está vazia, e aí o comportamento é o de antes: a última da lista. Filtrar por
 * uma lista vazia esconderia o catálogo inteiro, que é pior do que oferecer uma
 * versão que o produto recusa com uma frase.
 */
function ultimaQueEsteBuildEntende(versoes) {
  const lista = versoes ?? [];
  if (apisDeModAceitas.length === 0) return lista[lista.length - 1];
  for (let i = lista.length - 1; i >= 0; i--) {
    if (apisDeModAceitas.includes(lista[i].api)) return lista[i];
  }
  return undefined;
}

/**
 * **A versão do catálogo que este app roda**, para o ATUALIZAR de quem hospeda
 * com um MOD de API antiga (o corte da API 6; tarefa 13 do plano da F3, Step
 * 5b; decisão (ii) da orquestradora, 15/10): a mais nova cuja API este app
 * aceita, **ou nenhuma**.
 *
 * Ao contrário de `ultimaQueEsteBuildEntende`, ela não cai na última da lista:
 * ali, oferecer uma versão que o app recusa ainda deixa a pessoa na gestão,
 * com a frase da recusa; aqui, ATUALIZAR para ela seria uma saída que não sai
 * — e a tela diz que ainda não há versão para a API deste app.
 */
function versaoParaEsteApp(versoes) {
  const lista = versoes ?? [];
  for (let i = lista.length - 1; i >= 0; i--) {
    if (APIS_QUE_ESTE_APLICATIVO_ACEITA.includes(Number(lista[i].api))) return lista[i];
  }
  return undefined;
}

/** Desenha uma linha do catálogo. */
function linhaDoCatalogo(mod, instalados) {
  const linha = elemento("li");
  const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
  const texto = elemento("span", "server-dispositivo-nome");

  texto.append(elemento("span", "mods-id", mod.titulo || mod.id));
  texto.append(elemento("span", "mods-versao", mod.id));
  if (mod.resumo) texto.append(elemento("span", "mods-versao", mod.resumo));

  // **A última versão, e o selo dela — não o do MOD.** O `nivel` do topo é a
  // avaliação mais recente e serve para listar; quem carimba um número de
  // versão é o `nivel` de dentro daquela versão, porque o veredito ao lado de
  // um hash tem de ser o veredito daqueles bytes.
  const ultima = ultimaQueEsteBuildEntende(mod.versoes);
  if (!ultima) {
    texto.append(elemento("span", "mods-recusado", "sem versão publicada"));
    caixa.append(texto);
    linha.append(caixa);
    return linha;
  }
  texto.append(
    elemento("span", "mods-versao", `Versão ${ultima.versao} · ${NIVEIS[ultima.nivel] ?? ultima.nivel}`),
  );
  const alcances = elemento("div", "mods-alcances");
  for (const alcance of ultima.alcanca ?? []) {
    alcances.append(elemento("span", "mods-etiqueta", alcance));
  }
  texto.append(alcances);
  caixa.append(texto);

  // **A09 da auditoria: instalado não é a mesma coisa que igual.**
  //
  // A decisão saía só de `i.id === mod.id`, e versão e hash não entravam nela.
  // Quem tinha uma versão diferente da que o servidor exige via JÁ INSTALADO e
  // nenhum caminho: instalar de novo era recusado, e o conserto virava apagar
  // pasta à mão.
  const instalado = instalados.find(i => i.id === mod.id && i.hash === ultima.hash)
    ?? instalados.find(i => i.id === mod.id);
  const mesmoConteudo = instalado?.hash === ultima.hash;
  if (instalado && mesmoConteudo) {
    caixa.append(elemento("span", "server-dispositivo-marca", "Já instalado"));
  } else {
    if (instalado) {
      texto.append(
        elemento(
          "span",
          "mods-recusado",
          `Você tem a versão ${instalado.version || "?"}; esta é a ${ultima.versao}`,
        ),
      );
    }
    const botao = elemento("button", "botao-fantasma");
    botao.type = "button";
    // Nomear a versão de destino evita chamar downgrade de atualização,
    // inclusive quando versões locais não obedecem à mesma ordenação.
    botao.textContent = instalado
      ? (instalado.version === ultima.versao ? "Reinstalar" : `Instalar ${ultima.versao}`)
      : "Instalar";
    botao.addEventListener("click", () => {
      // **Desabilitado enquanto baixa** — A11. Sem isto, dois cliques começam
      // duas instalações sobre o mesmo destino.
      botao.disabled = true;
      instalarDoCatalogo(mod.id, ultima.versao)
        .catch((falha) => {
          console.warn("instalar do catálogo:", falha);
          const estado = $("catalogo-estado");
          estado.classList.add("mods-recusado");
          estado.textContent = fraseDeErro(falha);
        })
        .finally(() => {
          botao.disabled = false;
        });
    });
    caixa.append(botao);
  }

  linha.append(caixa);
  return linha;
}

/** Busca o catálogo e desenha o que veio. */
async function buscarOCatalogo() {
  const botao = $("catalogo-buscar");
  const estado = $("catalogo-estado");
  botao.disabled = true;
  estado.classList.remove("mods-recusado");
  estado.textContent = "Buscando…";
  try {
    catalogoEmMaos = await invoke("catalogo_de_mods");
  } catch (falha) {
    estado.classList.add("mods-recusado");
    estado.textContent = fraseDeErro(falha);
    botao.disabled = false;
    return;
  }
  botao.disabled = false;
  await desenharCatalogoEmMaos();
  const mods = catalogoEmMaos.mods ?? [];
  estado.textContent =
    mods.length === 0
      ? "O catálogo ainda não tem mods."
      : `${mods.length} no catálogo.`;
}

/**
 * Desenha a lista que já está em mãos, sem ir à rede.
 *
 * Separado da busca por causa do A11: depois de instalar, o que mudou é o que
 * está **nesta máquina**, e não o catálogo. Buscar de novo só para redesenhar
 * dava à rede a chance de apagar, com um erro de consulta, a frase que dizia
 * que a instalação tinha dado certo.
 */
async function desenharCatalogoEmMaos() {
  let instalados = [];
  try {
    instalados = await invoke("mods_instalados");
  } catch {
    instalados = [];
  }
  repovoar(
    $("lista-catalogo"),
    (catalogoEmMaos?.mods ?? []).map((mod) => linhaDoCatalogo(mod, instalados)),
  );
}

/**
 * Baixa e instala uma versão do catálogo.
 *
 * Devolve o desfecho (`{ ok, frase }`) para quem desenhou o botão: o modal do
 * Ramal diz a falha na linha do próprio MOD, e a frase é a mesma desta tela.
 */
async function instalarDoCatalogo(id, versao) {
  const estado = $("catalogo-estado");
  estado.classList.remove("mods-recusado");
  estado.textContent = `Baixando ${id} ${versao}…`;
  let resultado;
  try {
    // **QA-03: a frase era fixa e mentia na metade dos casos.** Ela dizia
    // «instalado, e desligado» também quando a atualização acabara de reaplicar
    // a exigência num MOD que estava ligado. O comando devolve o que de fato
    // aconteceu, e a frase passa a sair daí. E só este uso reaplica (lote X da
    // F5): é a gestão atualizando um MOD do servidor que esta janela hospeda.
    const reaplicado = await invoke("instalar_mod_do_catalogo", { id, versao, uso: "atualizar" });
    // **«Instalado, e desligado» também mentia** (P1 da 0.17, combinado com o
    // hosting-lifecycle): sem servidor no ar, nada foi ligado nem desligado —
    // o pacote só chegou a esta máquina, e um servidor parado que liga este
    // MOD continua exigindo a versão que tinha, até a escolha no ANTES DE
    // HOSPEDAR dele. Com servidor no ar, o MOD só não está ligado nele.
    const hospedando = reaplicado ? true : Boolean(await invoke("estou_hospedando").catch(() => false));
    resultado = reaplicado
      ? FRASES_DO_CATALOGO.aplicadoAqui(id, versao)
      : hospedando
        ? FRASES_DO_CATALOGO.naoLigadoAqui(id, versao)
        : FRASES_DO_CATALOGO.soNestaMaquina(id, versao);
  } catch (falha) {
    const frase = fraseDeErro(falha);
    estado.classList.add("mods-recusado");
    estado.textContent = frase;
    await desenharMods();
    return { ok: false, frase };
  }
  estado.textContent = resultado;
  catalogoJaRedesenhou = false;
  await desenharMods();

  // **A11: o resultado da instalação não é apagado pelo estado da consulta.**
  //
  // Aqui havia um `buscarOCatalogo()`, que escreve «buscando…» e depois a
  // contagem — por cima da frase que dizia que a instalação deu certo. Se a
  // rede caísse logo depois de instalar, quem lia via um erro de catálogo e
  // concluía que a instalação falhara.
  //
  // E não é preciso ir à rede: a lista já está em `catalogoEmMaos`, e o que
  // mudou foi o que está instalado nesta máquina. Redesenhar basta.
  if (catalogoEmMaos) {
    await desenharCatalogoEmMaos();
    estado.textContent = resultado;
  }
  return { ok: true, frase: resultado };
}

// **Uma falha aqui tem de chegar à tela.** Ela já chegou só ao console uma
// vez: a contagem é escrita antes da lista, então quem usava lia «1 no
// catálogo» ao lado de lista nenhuma e não tinha o que fazer com isso. Um
// `console.warn` num aplicativo empacotado é uma mensagem para ninguém.
$("catalogo-buscar").addEventListener("click", () => {
  buscarOCatalogo().catch((falha) => {
    console.warn("catálogo:", falha);
    const estado = $("catalogo-estado");
    estado.classList.add("mods-recusado");
    estado.textContent = fraseDeErro(falha);
    $("catalogo-buscar").disabled = false;
  });
});

// O painel redesenha quando uma fase muda, e não só quando alguém o abre: um
// MOD que falha quatro segundos depois de a tela estar aberta é justamente o
// caso em que ninguém vai reabrir para descobrir.
globalThis.addEventListener("seele-mods-estado", () => {
  if (!painelDeModsAberto()) return;
  desenharMods().catch((falha) => console.warn("mods:", falha));
});


// ------------------------------------------------- as abas da gestão de MODs

/**
 * Cinco abas: as quatro atividades de U12 e U32, e o DIAGNÓSTICO da fase M1.
 *
 * «Gestão de MODs junta ativação, catálogo, cache, consentimentos e contadores
 * técnicos numa página longa», e a consequência: «Pacotes repetidos em
 * instalados, catálogo e disco». O mesmo pacote aparecia três vezes na mesma
 * rolagem, e achar um MOD instalado para ligá-lo passava pelas outras duas.
 *
 * **Ativação manual**, como o renderer dos MODs faz e pela mesma razão: o
 * catálogo vai à rede, e percorrer as abas com a seta não pode disparar uma
 * busca por tecla. Seguindo o padrão de abas da WAI-ARIA APG.
 *
 * A quinta aba, DIAGNÓSTICO, veio com a fase M1 (especificação de 23/09): ela
 * é desenhada ao abrir, e a cada mudança só enquanto está à vista — ver
 * `quemPintaEstaAVista`.
 */
function ligarAsAbasDeMods() {
  const tiras = document.querySelector(".mods-tiras");
  if (!tiras || tiras.dataset.ligada === "sim") return;
  tiras.dataset.ligada = "sim";

  const botoes = () => Array.from(tiras.querySelectorAll("[role=\"tab\"]"));

  const abrir = (chave) => {
    for (const botao of botoes()) {
      const ativa = botao.dataset.aba === chave;
      botao.setAttribute("aria-selected", ativa ? "true" : "false");
      // Uma parada de tabulação para o grupo, como o APG pede: Tab entra e sai
      // das abas, e as setas percorrem por dentro.
      botao.tabIndex = ativa ? 0 : -1;
      const painel = $(`mods-painel-${botao.dataset.aba}`);
      if (painel) painel.hidden = !ativa;
    }
    // A aba de diagnóstico é desenhada ao abrir: ela lê o registro e a mídia
    // de agora, e ninguém a olha sem abri-la.
    if (chave === "diagnostico") desenharQuemPinta();
  };

  tiras.addEventListener("click", (evento) => {
    const alvo = evento.target.closest?.("[data-aba]");
    if (alvo) abrir(alvo.dataset.aba);
  });

  tiras.addEventListener("keydown", (evento) => {
    const lista = botoes();
    const atual = lista.indexOf(document.activeElement);
    if (atual < 0) return;
    const passo = evento.key === "ArrowRight" ? 1
      : evento.key === "ArrowLeft" ? -1
        : evento.key === "Home" ? -atual
          : evento.key === "End" ? lista.length - 1 - atual
            : 0;
    if (!passo) return;
    evento.preventDefault();
    lista[(atual + passo + lista.length) % lista.length]?.focus();
  });
}

ligarAsAbasDeMods();

// A lista de APIs que este build aceita, para `ultimaQueEsteBuildEntende`.
// Pedida uma vez, na carga: ela não muda enquanto o aplicativo roda.
invoke("apis_de_mod_aceitas")
  .then((apis) => {
    apisDeModAceitas = apis;
  })
  .catch((falha) => console.warn("apis_de_mod_aceitas:", falha));

// **Quem pinta cada lugar acompanha a tela.** O registro muda quando um MOD
// contribui ou sai, e a mídia muda quando os bytes chegam — às vezes minutos
// depois de a aba ter sido aberta. Redesenhar só com a aba à vista: fora dela,
// abrir a aba já desenha.
contribuicoesDosMods.aoMudar(() => {
  if (quemPintaEstaAVista()) desenharQuemPinta();
});
globalThis.addEventListener("seele-mods-midia", () => {
  if (quemPintaEstaAVista()) desenharQuemPinta();
});

// O modo de desenvolvedor: a marca da configuração liga e desliga, e o que
// esta máquina guardou vale desde a abertura da janela.
$("mods-modo-desenvolvedor").addEventListener("change", (evento) => {
  ligarModoDeDesenvolvedor(evento.target.checked);
});
aplicarModoDeDesenvolvedor(modoDeDesenvolvedorLigado());

// ------------------------------------------------ o foco preso no aceite
//
// O aceite de MODs é `aria-modal`: o Tab não sai dele para a tela de trás. Tab no último controle visível volta ao primeiro, Shift+Tab no primeiro
// vai ao último, e um foco que já está fora é trazido de volta. (A bancada de área útil mediu o Tab saindo do diálogo para a entrada.)

function focaveisDoAceiteDeMods() {
  const seletor = 'button, [href], input, select, textarea, summary, [tabindex]:not([tabindex="-1"])';
  return [...$("mods-aceite").querySelectorAll(seletor)]
    .filter((e) => !e.disabled && !e.closest("[hidden]") && e.getClientRects().length > 0);
}

function prenderOFocoDoAceiteDeMods(evento) {
  if (evento.key !== "Tab" || $("mods-aceite").hidden) return;
  const raiz = $("mods-aceite");
  const lista = focaveisDoAceiteDeMods();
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

window.addEventListener("keydown", prenderOFocoDoAceiteDeMods);
