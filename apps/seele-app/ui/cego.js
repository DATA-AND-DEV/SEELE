// **O servidor cego na tela** (ADR 0076): o selo no cabeçalho do servidor, a
// seção CONVITES E SEGURANÇA das Configurações do servidor (o que ele vê e não
// vê, quem tem a chave, o código do servidor e o convite com a chave), a
// mensagem trancada e o aviso ao dono na primeira chave.
//
// Quem tranca e abre é o Rust (o chaveiro no `Room`, o `seele-core` no fio):
// aqui só se desenha o que o retrato diz (`snapshot.cego`, `mensagem.cego`).
// A página usa este mesmo arquivo; a canalização dela é `cego-web.js`.
//
// **Uma seção das Configurações, e não um painel solto** (pedido do dono de
// 04/12). Até a 2.0.2 isto era um popover pendurado no `body`, que abria
// sozinho no primeiro aviso ao dono — por cima da tela de entrada, que ainda
// estava à vista. Agora o selo, o «Convidar pessoas» do menu e dos membros e
// os dois avisos que abrem sozinhos levam à mesma seção, no grupo ESTE
// SERVIDOR, montada aqui (como as da casca larga, `larga-casca.js`) para não
// disputar o `index.html`. Os avisos só a abrem com a sessão à vista.
//
// **O link do convite com a chave aparece e fica** (o mesmo pedido): o segredo
// do `cego=` nunca vai ao servidor nem ao disco, então o link só existe na
// hora em que nasce. A seção o mostra com COPIAR LINK e guarda, na memória
// desta janela e só desta sessão, os criados agora, cada um com o seu COPIAR.
//
// **Quem tem a chave** também mora aqui: a lista que o servidor guarda e o
// Rust confere (`cego.lista`, `seele_proto::quem_tem_a_chave`). Quando algo
// não confere, o selo fica vermelho e a seção abre sozinha, uma vez por lista.
//
// Os ganchos fora daqui são dois: `desenharCabecaDoServidor` chama
// `desenharServidorCego`, e `itemDeMensagem` pergunta a `corpoDaMensagemCega`
// antes de desenhar o corpo. As frases são `FRASES_DO_CEGO` (`frases.js`).

"use strict";

/** O último retrato cego visto, para a seção redesenhar sem esperar outro. */
let retratoCego = null;
/** Se o aviso ao dono já abriu a seção sozinho (abre uma vez por aviso). */
let avisoAoDonoMostrado = false;
/** O convite cego pedido agora, esperando o `ConviteCegoCriado`. */
let conviteCegoNoAr = false;
/** O código da lista cujo alarme já abriu a seção (abre uma vez por lista). */
let alarmeDaListaMostrado = null;
/** O `snapshot` inteiro, para os nomes de quem não está na lista. */
let retratoDoServidorCego = null;
/**
 * Os links criados nesta sessão, o mais novo primeiro: `{ sessao, itens }`,
 * cada item `{ link, observacao }`. Só na memória: o link leva o segredo da
 * chave, que não vai a disco nenhum. Outra sessão começa a lista do zero.
 */
let convitesCegosCriados = { sessao: null, itens: [] };
/** A observação do convite no ar, para o item da lista quando ele voltar. */
let observacaoDoConviteNoAr = "";
/** O código do servidor desta sessão: `{ sessao, codigo }`, pedido uma vez. */
let codigoDoServidorCego = { sessao: undefined, codigo: null };
/**
 * Se o servidor disse a esta pessoa que ela é a dona (`suas.proprietario` do
 * `pedir_cargos`): `{ sessao, dono, tentativas, noAr }`. O quadro chega pelo
 * servidor depois do pedido, e a pergunta se repete algumas vezes até ele.
 */
let donoDoServidorCego = { sessao: undefined, dono: false, tentativas: 0, noAr: false };
/** Quantas vezes perguntar, um segundo entre elas, antes de desistir. */
const TENTATIVAS_DO_DONO_CEGO = 6;

/** A sessão à vista nesta janela (`base.js`), ou `null` sem sessão. */
function sessaoDaVistaCega() {
  return typeof vistaDaJanela === "object" && vistaDaJanela ? (vistaDaJanela.sessao ?? null) : null;
}

/** O selo «SERVIDOR CEGO», criado ao lado do selo da conexão na primeira vez. */
function seloDoServidorCego() {
  let selo = $("cego-selo");
  if (selo) return selo;
  const linha = document.querySelector(".canais-servidor-linha");
  if (!linha) return null;
  selo = elemento("button", "cego-selo", FRASES_DO_CEGO.selo);
  selo.id = "cego-selo";
  selo.type = "button";
  selo.setAttribute("aria-label", FRASES_DO_CEGO.seloRotulo);
  selo.setAttribute("aria-controls", "cego-painel");
  selo.addEventListener("click", () => abrirPainelCego(true));
  linha.append(selo);
  return selo;
}

/** Um bloco das Configurações (`server-bloco`), com o nome em cima. */
function blocoDasConfiguracoesCego(nome, ...filhos) {
  const bloco = elemento("div", "server-bloco");
  const topo = elemento("div", "server-bloco-topo");
  topo.append(elemento("h3", "server-bloco-nome", nome));
  const corpo = elemento("div", "server-bloco-corpo");
  corpo.append(...filhos);
  bloco.append(topo, corpo);
  return bloco;
}

/** Uma linha rotulada de A PORTA: o rótulo, o campo só de leitura e o COPIAR. */
function linhaDeCopiarCego({ rotulo, rotuloDoCampo, copiar, classeDoCampo = "" }) {
  const linha = elemento("div", "porta-linha porta-linha-rotulada");
  const campo = elemento("input", `convite-link ${classeDoCampo}`.trim());
  campo.readOnly = true;
  campo.spellcheck = false;
  campo.setAttribute("aria-label", rotuloDoCampo);
  const botao = elemento("button", "botao-fantasma", copiar);
  botao.type = "button";
  botao.addEventListener("click", () => copiarCampoCego(campo, botao, copiar));
  linha.append(elemento("span", "rotulo", rotulo), campo, botao);
  return { linha, campo, botao };
}

/**
 * A seção, montada uma vez: o botão no grupo ESTE SERVIDOR, logo antes de
 * ENTRADA, e o painel na coluna da direita. O redesenho só troca textos e o
 * escondido. `null` numa casca sem as Configurações.
 */
function painelCego() {
  let painel = $("cego-painel");
  if (painel) return painel;
  const coluna = document.querySelector("#tela-server .server-painel");
  const vizinho = $("secao-porta-item");
  if (!coluna || !vizinho) return null;

  const botao = elemento("button", "server-secao");
  botao.id = "secao-cego";
  botao.type = "button";
  botao.dataset.painel = "cego-painel";
  botao.dataset.titulo = FRASES_DO_CEGO.secaoTitulo;
  botao.dataset.sub = FRASES_DO_CEGO.secaoSub;
  botao.addEventListener("click", () => abrirSecao("secao-cego"));
  const icone = elemento("span", "server-secao-icone");
  icone.dataset.glifo = "chave";
  if (typeof glifo === "function") icone.append(glifo("chave"));
  const texto = elemento("span", "server-secao-texto");
  texto.append(elemento("span", "server-secao-nome", FRASES_DO_CEGO.secaoNome));
  botao.append(icone, texto);
  const item = elemento("li");
  item.id = "secao-cego-item";
  item.hidden = true;
  item.append(botao);
  vizinho.before(item);

  painel = elemento("section", "server-painel-secao cego-painel");
  painel.id = "cego-painel";
  painel.hidden = true;
  painel.setAttribute("aria-labelledby", "secao-cego");
  painel.append(blocoDoConviteCego(), blocoDaPrivacidadeCega());
  coluna.append(painel);
  return painel;
}

/**
 * **Convidar pessoas**: o código do servidor, o «para quem», CRIAR LINK, o
 * link que volta com COPIAR LINK e a lista dos criados agora.
 */
function blocoDoConviteCego() {
  const doCodigo = linhaDeCopiarCego({
    rotulo: FRASES_DO_CEGO.codigoDoServidor,
    rotuloDoCampo: FRASES_DO_CEGO.codigoDoServidor,
    copiar: FRASES_DO_CEGO.copiarCodigo,
    classeDoCampo: "convite-codigo",
  });
  const codigo = doCodigo.linha;
  codigo.id = "cego-codigo-linha";
  doCodigo.campo.id = "cego-codigo";
  codigo.hidden = true;
  // **O link do servidor**: `seele://nome`, ou `seele://CÓDIGO` sem nome. É por
  // onde quem já é membro volta; quem nunca entrou precisa de um convite.
  const doServidor = linhaDeCopiarCego({
    rotulo: FRASES_DO_CEGO.linkDoServidor,
    rotuloDoCampo: FRASES_DO_CEGO.linkDoServidor,
    copiar: FRASES_DO_CEGO.copiarLinkDoServidor,
  });
  const servidor = elemento("div", "cego-servidor");
  servidor.id = "cego-servidor-linha";
  servidor.hidden = true;
  doServidor.campo.id = "cego-servidor-link";
  doServidor.botao.id = "cego-servidor-link-copiar";
  servidor.append(doServidor.linha, elemento("p", "nota", FRASES_DO_CEGO.linkDoServidorNota));
  // **Você é o dono**: o que o servidor diz a esta pessoa, dito na tela.
  const dono = elemento("p", "nota cego-dono", FRASES_DO_CEGO.voceEDono);
  dono.id = "cego-dono";
  dono.hidden = true;

  const convite = elemento("div", "cego-convite");
  convite.id = "cego-convite";
  convite.hidden = true;
  const campo = elemento("input", "cego-campo");
  campo.id = "cego-convite-para-quem";
  campo.type = "text";
  campo.autocomplete = "off";
  campo.placeholder = FRASES_DO_CEGO.paraQuemExemplo;
  const rotulo = elemento("label", "rotulo", FRASES_DO_CEGO.paraQuem);
  rotulo.htmlFor = campo.id;
  const criar = elemento("button", "botao", FRASES_DO_CEGO.criarLink);
  criar.type = "button";
  criar.id = "cego-convite-criar";
  const linhaDoPedido = elemento("div", "porta-linha porta-linha-rotulada cego-convite-pedido");
  linhaDoPedido.append(rotulo, campo, criar);
  const situacao = elemento("p", "nota cego-convite-situacao");
  situacao.id = "cego-convite-situacao";
  situacao.setAttribute("aria-live", "polite");
  const doLink = linhaDeCopiarCego({
    rotulo: FRASES_DO_CEGO.linkRotulo,
    rotuloDoCampo: FRASES_DO_CEGO.linkRotulo,
    copiar: FRASES_DO_CEGO.copiarLink,
  });
  const link = doLink.linha;
  link.id = "cego-convite-link-linha";
  doLink.campo.id = "cego-convite-link";
  doLink.botao.id = "cego-convite-link-copiar";
  link.hidden = true;
  // **O mesmo convite no navegador** (`https://<origem do navegador>/#…`), para quem não
  // tem o app: a mesma chave, o mesmo uso único.
  const doNavegador = linhaDeCopiarCego({
    rotulo: FRASES_DO_CEGO.linkDoNavegador,
    rotuloDoCampo: FRASES_DO_CEGO.linkDoNavegador,
    copiar: FRASES_DO_CEGO.copiarLinkDoNavegador,
  });
  const navegador = elemento("div", "cego-convite-navegador");
  navegador.id = "cego-convite-navegador-linha";
  navegador.hidden = true;
  doNavegador.campo.id = "cego-convite-navegador";
  doNavegador.botao.id = "cego-convite-navegador-copiar";
  navegador.append(doNavegador.linha, elemento("p", "nota", FRASES_DO_CEGO.linkDoNavegadorNota));
  const criados = elemento("div", "cego-criados");
  criados.id = "cego-criados";
  criados.hidden = true;
  const listaDosCriados = elemento("ul", "cego-criados-lista");
  listaDosCriados.id = "cego-criados-lista";
  criados.append(elemento("p", "rotulo cego-criados-titulo", FRASES_DO_CEGO.criadosAgora), listaDosCriados,
    elemento("p", "nota", FRASES_DO_CEGO.naoGuarda));

  criar.addEventListener("click", () => {
    if (conviteCegoNoAr) return;
    conviteCegoNoAr = true;
    observacaoDoConviteNoAr = campo.value.trim();
    situacao.textContent = FRASES_DO_CEGO.criando;
    link.hidden = true;
    navegador.hidden = true;
    invoke("criar_convite_cego", { observacao: observacaoDoConviteNoAr, entraDireto: true }).catch((falha) => {
      conviteCegoNoAr = false;
      situacao.textContent = fraseDaFalhaCega(falha);
    });
  });

  convite.append(elemento("p", "nota", FRASES_DO_CEGO.convidarExplicacao), linhaDoPedido, situacao, link, navegador, criados);
  const semConvite = elemento("p", "nota cego-sem-convite");
  semConvite.id = "cego-sem-convite";
  semConvite.hidden = true;
  return blocoDasConfiguracoesCego(FRASES_DO_CEGO.convidarTitulo, dono, codigo, servidor, convite, semConvite);
}

/**
 * **O servidor cego**: o estado da chave neste aparelho, o resumo curto do que
 * o servidor vê e não vê, o aviso ao dono, a recusa, quem tem a chave e o
 * resto em SAIBA MAIS.
 */
function blocoDaPrivacidadeCega() {
  const estado = elemento("p", "cego-estado");
  estado.id = "cego-estado";
  estado.setAttribute("aria-live", "polite");

  const aviso = elemento("div", "cego-aviso-ao-dono");
  aviso.id = "cego-aviso-ao-dono";
  aviso.hidden = true;
  aviso.setAttribute("role", "alert");
  const entendi = elemento("button", "botao-fantasma", FRASES_DO_CEGO.entendi);
  entendi.type = "button";
  entendi.addEventListener("click", () => {
    invoke("dispensar_aviso_cego").catch((falha) => console.warn("dispensar_aviso_cego:", falha));
  });
  aviso.append(
    elemento("strong", "cego-aviso-titulo", FRASES_DO_CEGO.avisoAoDonoTitulo),
    elemento("p", "cego-aviso-texto", FRASES_DO_CEGO.avisoAoDono),
    entendi,
  );

  const recusa = elemento("p", "cego-recusa");
  recusa.id = "cego-recusa";
  recusa.hidden = true;
  recusa.setAttribute("role", "status");

  const quem = blocoDeQuemTemAChave();
  const saibaMais = elemento("details", "porta-detalhes cego-saiba-mais");
  saibaMais.id = "cego-saiba-mais";
  saibaMais.append(
    elemento("summary", "", FRASES_DO_CEGO.saibaMais),
    elemento("p", "nota", FRASES_DO_CEGO.explicacao),
    elemento("p", "nota", FRASES_DO_CEGO.oQueVe),
  );
  // A explicação da lista desce para SAIBA MAIS: o id continua o mesmo, e
  // `desenharQuemTemAChave` a mostra e esconde onde ela estiver.
  const explicacaoDaLista = quem.querySelector("#cego-quem-explicacao");
  if (explicacaoDaLista) {
    explicacaoDaLista.className = "nota";
    saibaMais.append(explicacaoDaLista);
  }

  return blocoDasConfiguracoesCego(
    FRASES_DO_CEGO.titulo,
    estado,
    elemento("p", "nota cego-resumo", FRASES_DO_CEGO.resumo),
    aviso,
    recusa,
    quem,
    saibaMais,
  );
}

/** **Quem tem a chave**: o resumo, os avisos, as pessoas e os detalhes. */
function blocoDeQuemTemAChave() {
  const bloco = elemento("div", "cego-quem");
  bloco.id = "cego-quem";
  bloco.hidden = true;
  const titulo = elemento("h3", "cego-subtitulo", FRASES_DO_CEGO.quemTitulo);
  titulo.id = "cego-quem-titulo";
  bloco.setAttribute("aria-labelledby", titulo.id);
  bloco.setAttribute("role", "region");
  const resumo = elemento("p", "cego-quem-resumo");
  resumo.id = "cego-quem-resumo";
  resumo.setAttribute("aria-live", "polite");
  const alarme = elemento("div", "cego-quem-alarme");
  alarme.id = "cego-quem-alarme";
  alarme.hidden = true;
  alarme.setAttribute("role", "alert");
  const lista = elemento("ul", "cego-quem-lista");
  lista.id = "cego-quem-lista";
  const detalhes = elemento("details", "cego-quem-detalhes");
  detalhes.id = "cego-quem-detalhes";
  const codigo = elemento("p", "cego-quem-codigo");
  codigo.id = "cego-quem-codigo";
  const historia = elemento("ul", "cego-quem-historia");
  historia.id = "cego-quem-historia";
  detalhes.append(
    elemento("summary", "cego-quem-sumario", FRASES_DO_CEGO.detalhes),
    elemento("p", "cego-rotulo", FRASES_DO_CEGO.codigoTitulo),
    codigo,
    elemento("p", "cego-texto cego-texto-ve", FRASES_DO_CEGO.codigoExplicacao),
    historia,
  );
  const explicacao = elemento("p", "cego-texto cego-texto-ve", FRASES_DO_CEGO.quemExplicacao);
  explicacao.id = "cego-quem-explicacao";
  bloco.append(
    titulo,
    explicacao,
    resumo,
    alarme,
    lista,
    detalhes,
  );
  return bloco;
}

/** `"Conferida"` ou `{ NaoConfere: "Assinatura" }` → `["NaoConfere", "Assinatura"]`. */
function tipoDaSituacao(situacao) {
  if (typeof situacao === "string") return [situacao, null];
  const [tipo] = Object.keys(situacao ?? {});
  return [tipo ?? "NaoConfere", situacao?.[tipo] ?? null];
}

/** A data de um registro, curta, no fuso de quem lê. */
function quandoDoRegistro(segundos) {
  if (!segundos) return FRASES_DO_CEGO.semData;
  return new Date(segundos * 1000).toLocaleString("pt-BR", { dateStyle: "medium", timeStyle: "short" });
}

/** O nome de uma pessoa: o da lista, o do retrato, ou o número dela. */
function nomeNaListaDaChave(lista, id) {
  if (id == null) return null;
  if (id === retratoDoServidorCego?.me) return FRASES_DO_CEGO.voce;
  const naLista = lista?.pessoas?.find((p) => p.pessoa === id)?.nome;
  if (naLista) return naLista;
  const presente = (retratoDoServidorCego?.presentes ?? []).find((p) => p.id === id)?.nickname;
  return presente || FRASES_DO_CEGO.pessoaSemNome(id);
}

/** Se esta lista pede atenção: algo não confere, ou some uma entrega. */
function listaComAlarme(lista) {
  return Boolean(lista && (lista.alarmes > 0 || lista.duas_origens || lista.sumidas?.length));
}

/** Uma pessoa da lista: nome, quem pôs e quando, e a situação. */
function itemDeQuemTemAChave(lista, pessoa) {
  const [tipo, motivo] = tipoDaSituacao(pessoa.situacao);
  const item = elemento("li", "cego-quem-pessoa");
  item.dataset.situacao = tipo;
  item.dataset.atual = pessoa.tem_a_atual ? "sim" : "nao";
  const cabeca = elemento("div", "cego-quem-cabeca");
  const nome = pessoa.pessoa === retratoDoServidorCego?.me
    ? `${pessoa.nome || FRASES_DO_CEGO.pessoaSemNome(pessoa.pessoa)} (${FRASES_DO_CEGO.voce})`
    : pessoa.nome || nomeNaListaDaChave(lista, pessoa.pessoa);
  cabeca.append(elemento("strong", "cego-quem-nome", nome));
  if (tipo !== "Conferida") {
    const marca = elemento("span", "cego-quem-marca", FRASES_DO_CEGO.situacoes[tipo] ?? FRASES_DO_CEGO.situacoes.NaoConfere);
    marca.dataset.situacao = tipo;
    cabeca.append(marca);
  }
  const origem = pessoa.criou_a_chave
    ? FRASES_DO_CEGO.criouAChave
    : pessoa.adicionada_por != null
      ? FRASES_DO_CEGO.adicionadaPor(pessoa.nome_de_quem_adicionou || nomeNaListaDaChave(lista, pessoa.adicionada_por))
      : FRASES_DO_CEGO.quemAdicionouNaoSeSabe;
  const linha = elemento("p", "cego-quem-origem", pessoa.quando ? `${origem} · ${quandoDoRegistro(pessoa.quando)}` : origem);
  item.append(cabeca, linha);
  if (!pessoa.tem_a_atual) item.append(elemento("p", "cego-quem-nota", FRASES_DO_CEGO.semAAtual));
  if (tipo !== "Conferida") {
    const porque = elemento("p", "cego-quem-porque", FRASES_DO_CEGO.explicacoes[tipo] ?? FRASES_DO_CEGO.explicacoes.NaoConfere);
    item.append(porque);
    if (motivo && FRASES_DO_CEGO.motivos[motivo]) item.append(elemento("p", "cego-quem-nota", FRASES_DO_CEGO.motivos[motivo]));
  }
  return item;
}

/** A lista no painel: `cego.lista` nula num servidor que não a guarda. */
function desenharQuemTemAChave(cego) {
  const bloco = $("cego-quem");
  if (!bloco) return;
  bloco.hidden = Boolean(cego.esperando);
  const lista = cego.lista ?? null;
  const resumo = $("cego-quem-resumo");
  const alarme = $("cego-quem-alarme");
  const ul = $("cego-quem-lista");
  const detalhes = $("cego-quem-detalhes");
  ul.replaceChildren();
  alarme.replaceChildren();
  $("cego-quem-explicacao").hidden = !lista;
  if (!lista) {
    bloco.dataset.lista = "sem";
    resumo.textContent = FRASES_DO_CEGO.quemSemLista;
    resumo.hidden = false;
    alarme.hidden = true;
    detalhes.hidden = true;
    return;
  }
  const comAlarme = listaComAlarme(lista);
  bloco.dataset.lista = comAlarme ? "alarme" : lista.para_conferir > 0 ? "confira" : "confere";
  const pessoas = [...(lista.pessoas ?? [])].sort((a, b) => {
    // O que não confere primeiro; depois o que pede conferência; depois quem tem a de agora.
    const peso = (p) => ({ NaoConfere: 0, SemOrigem: 1, SemRegistro: 1 })[tipoDaSituacao(p.situacao)[0]] ?? 2;
    return peso(a) - peso(b) || Number(b.tem_a_atual) - Number(a.tem_a_atual) || (a.quando ?? 0) - (b.quando ?? 0);
  });
  const comAAtual = pessoas.filter((p) => p.tem_a_atual).length;
  resumo.textContent = !pessoas.length
    ? FRASES_DO_CEGO.quemVazia
    : lista.para_conferir > 0 && !comAlarme
      ? FRASES_DO_CEGO.quemConfira(lista.para_conferir)
      : comAlarme
        ? ""
        : FRASES_DO_CEGO.quemTudoConfere(comAAtual);
  resumo.hidden = !resumo.textContent;
  alarme.hidden = !comAlarme;
  if (comAlarme) {
    alarme.append(
      elemento("strong", "cego-aviso-titulo", FRASES_DO_CEGO.quemAlarmeTitulo),
      elemento("p", "cego-aviso-texto", FRASES_DO_CEGO.quemAlarme),
    );
    if (lista.duas_origens) alarme.append(elemento("p", "cego-aviso-texto", FRASES_DO_CEGO.quemDuasOrigens));
    for (const sumida of lista.sumidas ?? []) {
      alarme.append(elemento("p", "cego-aviso-texto", FRASES_DO_CEGO.quemSumida(nomeNaListaDaChave(lista, sumida.para))));
    }
  }
  for (const pessoa of pessoas) ul.append(itemDeQuemTemAChave(lista, pessoa));
  detalhes.hidden = !pessoas.length;
  $("cego-quem-codigo").textContent = lista.codigo;
  const historia = $("cego-quem-historia");
  historia.replaceChildren();
  for (const pessoa of pessoas) {
    const item = elemento("li", "cego-quem-historia-pessoa");
    item.append(elemento("strong", "cego-quem-nome", pessoa.nome || nomeNaListaDaChave(lista, pessoa.pessoa)));
    if (pessoa.impressao) item.append(elemento("p", "cego-quem-impressao", FRASES_DO_CEGO.impressao(pessoa.impressao)));
    const entregas = elemento("ul", "cego-quem-entregas");
    for (const linha of pessoa.linhas ?? []) {
      const [tipo] = tipoDaSituacao(linha.situacao);
      const texto = FRASES_DO_CEGO.entrega({
        quando: quandoDoRegistro(linha.quando),
        por: linha.por != null ? nomeNaListaDaChave(lista, linha.por) : null,
      });
      const entrega = elemento("li", "cego-quem-entrega", `${texto} · ${FRASES_DO_CEGO.situacoes[tipo] ?? ""}`);
      entrega.dataset.situacao = tipo;
      entregas.append(entrega);
    }
    item.append(entregas);
    historia.append(item);
  }
}

/** A frase de uma falha que voltou do `invoke`: a de `FRASES`, ou a genérica. */
function fraseDaFalhaCega(falha) {
  if (typeof falha === "string" && typeof FRASES === "object" && FRASES[falha]) return FRASES[falha];
  return FRASES_DO_CEGO.recusaDesconhecida;
}

/**
 * Copia um campo e diz no botão, por dois segundos, que copiou. Pelo
 * `copiarLink` de A PORTA (`camada-portaria.js`) quando ele existe: no
 * WKWebView do macOS a área de transferência é negada, e ele cai no comando
 * antigo e, por fim, deixa o link selecionado com a tecla de copiar no botão.
 */
async function copiarCampoCego(campo, botao, rotulo) {
  if (!campo.value) return;
  if (typeof copiarLink === "function") {
    await copiarLink(campo, botao);
  } else {
    campo.select();
    try {
      await navigator.clipboard.writeText(campo.value);
      botao.textContent = FRASES_DO_CEGO.copiado;
    } catch {
      botao.textContent = rotulo;
    }
  }
  if (botao.textContent === "copiado") botao.textContent = FRASES_DO_CEGO.copiado;
  clearTimeout(botao._voltaDoRotulo);
  botao._voltaDoRotulo = setTimeout(() => {
    botao.textContent = rotulo;
  }, 2000);
}

function painelCegoAberto() {
  const painel = $("cego-painel");
  return Boolean(painel && !painel.hidden && !$("tela-server").hidden);
}

/**
 * Abre a seção nas Configurações do servidor, ou a fecha (fechando as
 * Configurações, se é ela que está à vista). Devolve a abertura, para quem
 * quer pôr o foco depois dela.
 */
function abrirPainelCego(abrir) {
  const painel = painelCego();
  if (!painel) return Promise.resolve();
  if (!abrir) {
    if (painelCegoAberto() && typeof fecharServer === "function") fecharServer();
    return Promise.resolve();
  }
  desenharPainelCego(retratoCego);
  const selo = $("cego-selo");
  if (selo) selo.setAttribute("aria-expanded", "true");
  // **No celular as Configurações são a aba AJUSTES** (`celular-ajustes.js`):
  // entrar na aba abre a camada na lista das seções; depois dela, esta seção
  // e a página dela, que é o que a pessoa pediu.
  const abrirAba = globalThis.CELULAR?.ajudante?.("abrirAba") ?? null;
  if (abrirAba) {
    if ($("tela-server").hidden) abrirAba("ajustes");
    return new Promise((pronto) => setTimeout(pronto, 0)).then(() => {
      abrirSecao("secao-cego");
      $("tela-server").setAttribute("data-cel-pagina", "secao");
    });
  }
  if (!$("tela-server").hidden) {
    abrirSecao("secao-cego");
    return Promise.resolve();
  }
  // O padrão do menu do servidor: a camada na porta do servidor, e a seção
  // logo depois (`abrirServer` reabre a que estiver marcada quando terminar).
  const abrindo = abrirServer("tela-sessao", "servidor");
  abrirSecao("secao-cego");
  return Promise.resolve(abrindo).catch((falha) => console.warn("convites e segurança:", falha));
}

/**
 * **«Convidar pessoas» num servidor cego** (o item do menu do servidor e o
 * botão sob a lista de membros, `menu-servidor.js`): a seção com o convite
 * com a chave, e o foco no «Para quem». Nunca o link de A PORTA, que não leva
 * a chave. Sem a chave neste aparelho, a seção diz por que ainda não dá.
 */
function abrirConviteCego() {
  const focar = () => {
    const campo = $("cego-convite-para-quem");
    if (campo && !$("cego-convite").hidden) campo.focus();
  };
  focar();
  return abrirPainelCego(true).then(focar);
}

/** Pede o código do servidor desta sessão, uma vez por sessão. */
function pedirOCodigoDoServidorCego() {
  const sessao = sessaoDaVistaCega();
  if (codigoDoServidorCego.sessao === sessao) return;
  codigoDoServidorCego = { sessao, codigo: null };
  if (sessao === null) return;
  invoke("codigo_do_servidor_da_sessao")
    .then((codigo) => {
      if (codigoDoServidorCego.sessao !== sessao) return;
      codigoDoServidorCego.codigo = typeof codigo === "string" && codigo ? codigo : null;
      desenharOCodigoDoServidorCego();
    })
    .catch((falha) => {
      if (falha !== "NotConnected") console.warn("codigo_do_servidor_da_sessao:", falha);
    });
}

function desenharOCodigoDoServidorCego() {
  const linha = $("cego-codigo-linha");
  if (!linha) return;
  const codigo = codigoDoServidorCego.sessao === sessaoDaVistaCega() ? codigoDoServidorCego.codigo : null;
  linha.hidden = !codigo;
  if (codigo && $("cego-codigo").value !== codigo) $("cego-codigo").value = codigo;
  const servidor = $("cego-servidor-linha");
  servidor.hidden = !codigo;
  const doServidor = codigo ? linkDoServidorCego(codigo) : "";
  if ($("cego-servidor-link").value !== doServidor) $("cego-servidor-link").value = doServidor;
}

/**
 * O `seele://` do servidor: o nome conferido (`camada-servidores.js`), ou o
 * código. O nome é perguntado uma vez; quando chega, a linha se redesenha.
 */
function linkDoServidorCego(codigo) {
  const nomes = typeof NOMES_DOS_CODIGOS === "object" && NOMES_DOS_CODIGOS ? NOMES_DOS_CODIGOS : null;
  if (nomes && !nomes.has(codigo) && typeof conhecerOsNomes === "function") {
    Promise.resolve(conhecerOsNomes([codigo])).then((mudou) => {
      if (mudou) desenharOCodigoDoServidorCego();
    });
  }
  const nome = nomes?.get(codigo);
  return `seele://${nome || codigo}`;
}

/** Pergunta ao servidor, pelo quadro de cargos, se esta pessoa é a dona. */
function perguntarSeEDonoCego() {
  const sessao = sessaoDaVistaCega();
  if (donoDoServidorCego.sessao !== sessao) {
    donoDoServidorCego = { sessao, dono: false, tentativas: 0, noAr: false };
  }
  const estado = donoDoServidorCego;
  if (sessao === null || estado.noAr || estado.tentativas >= TENTATIVAS_DO_DONO_CEGO) return;
  estado.noAr = true;
  estado.tentativas += 1;
  Promise.resolve(invoke("pedir_cargos", {}))
    .then((resposta) => {
      if (donoDoServidorCego !== estado) return;
      estado.noAr = false;
      const suas = resposta?.suas ?? resposta?.valor?.suas ?? null;
      if (!suas) {
        setTimeout(perguntarSeEDonoCego, 1000);
        return;
      }
      estado.dono = suas.proprietario === true;
      estado.tentativas = TENTATIVAS_DO_DONO_CEGO;
      desenharODonoCego();
    })
    .catch(() => {
      if (donoDoServidorCego === estado) estado.noAr = false;
    });
}

function desenharODonoCego() {
  const dono = $("cego-dono");
  if (!dono) return;
  dono.hidden = !(donoDoServidorCego.sessao === sessaoDaVistaCega() && donoDoServidorCego.dono);
}

/** A lista dos links criados nesta sessão, cada um com o seu COPIAR. */
function desenharOsConvitesCriados() {
  const caixa = $("cego-criados");
  if (!caixa) return;
  if (convitesCegosCriados.sessao !== sessaoDaVistaCega()) {
    convitesCegosCriados = { sessao: sessaoDaVistaCega(), itens: [] };
    for (const id of ["cego-convite-link-linha", "cego-convite-navegador-linha"]) {
      const ultimo = $(id);
      if (ultimo) ultimo.hidden = true;
    }
  }
  const itens = convitesCegosCriados.itens;
  caixa.hidden = itens.length === 0;
  const lista = $("cego-criados-lista");
  lista.replaceChildren(...itens.map(({ link, navegador, observacao }) => {
    const item = elemento("li", "cego-criado");
    const daLinha = linhaDeCopiarCego({
      rotulo: observacao || FRASES_DO_CEGO.semObservacao,
      rotuloDoCampo: FRASES_DO_CEGO.linkDe(observacao),
      copiar: FRASES_DO_CEGO.copiarLink,
    });
    daLinha.campo.value = link;
    item.append(daLinha.linha);
    if (navegador) {
      const doNavegador = linhaDeCopiarCego({
        rotulo: FRASES_DO_CEGO.linkDoNavegador,
        rotuloDoCampo: FRASES_DO_CEGO.linkDoNavegadorDe(observacao),
        copiar: FRASES_DO_CEGO.copiarLinkDoNavegador,
        classeDoCampo: "cego-criado-navegador",
      });
      doNavegador.campo.value = navegador;
      item.append(doNavegador.linha);
    }
    return item;
  }));
}

/** O que muda na seção com o retrato. */
function desenharPainelCego(cego) {
  const painel = $("cego-painel");
  if (!painel || !cego) return;
  const estado = cego.esperando
    ? FRASES_DO_CEGO.esperando
    : cego.tem_a_chave
      ? FRASES_DO_CEGO.comAChave
      : FRASES_DO_CEGO.semAChave;
  const noEstado = $("cego-estado");
  if (noEstado.textContent !== estado) noEstado.textContent = estado;
  noEstado.dataset.chave = cego.tem_a_chave ? "sim" : "nao";
  $("cego-aviso-ao-dono").hidden = !cego.aviso_ao_dono;
  const recusa = $("cego-recusa");
  const fraseDaRecusa = cego.recusa ? (FRASES_DO_CEGO.recusas[cego.recusa] ?? FRASES_DO_CEGO.recusaDesconhecida) : "";
  recusa.hidden = !fraseDaRecusa;
  if (recusa.textContent !== fraseDaRecusa) recusa.textContent = fraseDaRecusa;
  // Quem convida é quem tem a chave e administra o servidor (o servidor
  // confere `AdministerServer`); quem hospeda também. Os outros leem o porquê.
  const podeConvidar = retratoDoServidorCego?.may_customise_server === true
    || (typeof hospedaEsteServidor === "function" && hospedaEsteServidor());
  $("cego-convite").hidden = !(cego.tem_a_chave && podeConvidar);
  const semConvite = $("cego-sem-convite");
  const porque = !podeConvidar ? FRASES_DO_CEGO.semPermissaoParaConvidar : !cego.tem_a_chave ? FRASES_DO_CEGO.semAChaveParaConvidar : "";
  semConvite.hidden = !porque;
  if (semConvite.textContent !== porque) semConvite.textContent = porque;
  // Uma recusa ao pedido de convite tira o «Criando o link…» do ar.
  if (conviteCegoNoAr && cego.recusa) {
    conviteCegoNoAr = false;
    $("cego-convite-situacao").textContent = fraseDaRecusa;
  }
  pedirOCodigoDoServidorCego();
  desenharOCodigoDoServidorCego();
  if (podeConvidar) perguntarSeEDonoCego();
  desenharODonoCego();
  desenharOsConvitesCriados();
  desenharQuemTemAChave(cego);
}

/** Abre a seção sozinho só com a sessão à vista: nunca por cima da entrada. */
function abrirSozinhoComASessaoAVista() {
  if ($("tela-sessao")?.hidden !== false) return false;
  if (!painelCegoAberto()) abrirPainelCego(true);
  return true;
}

/**
 * **O gancho do cabeçalho**: chamado por `desenharCabecaDoServidor` a cada
 * retrato. Num servidor comum (`snapshot.cego` ausente) nada aparece.
 */
function desenharServidorCego(snapshot) {
  const cego = snapshot?.cego ?? null;
  retratoCego = cego;
  retratoDoServidorCego = snapshot ?? null;
  const item = $("secao-cego-item");
  if (!cego) {
    const selo = $("cego-selo");
    if (selo) selo.hidden = true;
    if (item) item.hidden = true;
    // Sem servidor cego, a seção some; aberta, a camada volta à primeira.
    if ($("secao-cego")?.getAttribute("aria-current") === "true" && $("cego-painel") && !$("cego-painel").hidden) {
      abrirSecao("secao-audio");
    }
    avisoAoDonoMostrado = false;
    return;
  }
  const selo = seloDoServidorCego();
  if (selo) {
    selo.hidden = false;
    selo.dataset.chave = cego.tem_a_chave ? "sim" : "nao";
    // O selo fica vermelho quando a lista de quem tem a chave não confere.
    const alarme = listaComAlarme(cego.lista);
    selo.dataset.alarme = alarme ? "sim" : "nao";
    selo.textContent = alarme ? FRASES_DO_CEGO.seloComAlarme : FRASES_DO_CEGO.selo;
    selo.setAttribute("aria-label", alarme ? FRASES_DO_CEGO.seloRotuloComAlarme : FRASES_DO_CEGO.seloRotulo);
  }
  painelCego();
  if ($("secao-cego-item")) $("secao-cego-item").hidden = false;
  desenharPainelCego(cego);
  // **O aviso ao dono abre a seção sozinho, uma vez**: é a única hora em que
  // dá para guardar a chave noutro aparelho antes de precisar dela. Com a
  // sessão à vista: o retrato chega antes de a tela de entrada sair, e o
  // aviso espera o próximo.
  if (cego.aviso_ao_dono && !avisoAoDonoMostrado) {
    avisoAoDonoMostrado = abrirSozinhoComASessaoAVista();
  }
  if (!cego.aviso_ao_dono) avisoAoDonoMostrado = false;
  // **O alarme da lista também abre a seção sozinho**, uma vez por lista: é
  // quando alguém estranho pode estar lendo, e o aviso não pode ficar
  // escondido atrás de um clique.
  if (listaComAlarme(cego.lista)) {
    if (alarmeDaListaMostrado !== cego.lista.codigo && abrirSozinhoComASessaoAVista()) {
      alarmeDaListaMostrado = cego.lista.codigo;
    }
  } else {
    alarmeDaListaMostrado = null;
  }
}

/**
 * **O gancho da mensagem**: o corpo de uma mensagem cega que não abriu, ou
 * `null` (a mensagem comum e a cega já aberta seguem pelo corpo de sempre).
 */
function corpoDaMensagemCega(mensagem) {
  const cega = mensagem?.cego;
  if (!cega || (!cega.trancada && !cega.nao_abriu)) return null;
  const corpo = elemento("span", "corpo cego-trancada", cega.nao_abriu ? FRASES_DO_CEGO.naoAbriu : FRASES_DO_CEGO.trancada);
  corpo.dataset.cego = cega.nao_abriu ? "nao-abriu" : "trancada";
  return corpo;
}

/**
 * **O link curto no convite cego** (`seele://CÓDIGO?convite=…&cego=…`, sem o
 * IP), **desligado**: a 2.0.3 já o lê (o `cego=` do link curto), mas um app
 * de antes ignora o `cego=` e entraria no servidor cego sem a chave. Ligar
 * numa versão depois que a 2.0.3 estiver com todos (decisão do t6f, 04/12).
 *
 * **Continua desligado na 2.0.6** (05/12): o link do navegador sai do link
 * do app, e o curto do navegador (`https://<origem do navegador>/#CÓDIGO?…&cego=…`) só
 * leva a chave numa página com o `cego=` do link curto, que sai junto com a
 * 2.0.6. O completo abre em qualquer página, sem depender do ponto de
 * encontro. Quem entrou pelo código já recebe o curto, que é a única forma
 * que ele tem (`seele_proto::uri::link_do_convite_cego`).
 */
const LINK_CURTO_NO_CONVITE_CEGO = false;

// O convite que o servidor criou volta com o segredo (que ele nunca viu):
// o link sai do Rust, com o endereço e a impressão desta sessão. Ele aparece
// no campo LINK DE CONVITE, vai para a lista dos criados agora e é copiado.
listen("seele://event", (evento) => {
  const criado = evento?.payload?.ConviteCegoCriado;
  if (!criado) return;
  conviteCegoNoAr = false;
  const observacao = observacaoDoConviteNoAr;
  observacaoDoConviteNoAr = "";
  invoke("link_do_convite_cego", { token: criado.token, segredo: criado.segredo ?? null, curto: LINK_CURTO_NO_CONVITE_CEGO })
    .then(async (link) => {
      // **O mesmo convite no navegador**, pela escrita do Rust: um app ou uma
      // página sem o comando fica só com o do app.
      const navegador = await Promise.resolve(invoke("link_do_navegador_do_convite_cego", { link }))
        .then((texto) => (typeof texto === "string" && texto ? texto : null))
        .catch(() => null);
      painelCego();
      desenharOsConvitesCriados();
      convitesCegosCriados.itens.unshift({ link, navegador, observacao });
      desenharOsConvitesCriados();
      const campo = $("cego-convite-link");
      const linha = $("cego-convite-link-linha");
      const situacao = $("cego-convite-situacao");
      const para = $("cego-convite-para-quem");
      if (para) para.value = "";
      if (!campo || !linha) return null;
      campo.value = link;
      linha.hidden = false;
      const doNavegador = $("cego-convite-navegador");
      if (doNavegador) {
        doNavegador.value = navegador ?? "";
        $("cego-convite-navegador-linha").hidden = !navegador;
      }
      if (situacao) situacao.textContent = FRASES_DO_CEGO.linkPronto;
      return copiarCampoCego(campo, $("cego-convite-link-copiar"), FRASES_DO_CEGO.copiarLink);
    })
    .catch((falha) => {
      const situacao = $("cego-convite-situacao");
      if (situacao) situacao.textContent = fraseDaFalhaCega(falha);
    });
});

// A seção existe desde o começo (escondida), para o selo e o menu a acharem.
painelCego();
