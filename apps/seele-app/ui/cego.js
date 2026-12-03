// **O servidor cego na tela** (ADR 0076): o selo no cabeçalho do servidor, o
// painel do que ele vê e não vê, a mensagem trancada, o aviso ao dono na
// primeira chave e o convite com a chave.
//
// Quem tranca e abre é o Rust (o chaveiro no `Room`, o `seele-core` no fio):
// aqui só se desenha o que o retrato diz (`snapshot.cego`, `mensagem.cego`).
// A página usa este mesmo arquivo; a canalização dela é `cego-web.js`.
//
// **Quem tem a chave** também mora no painel: a lista que o servidor guarda e
// o Rust confere (`cego.lista`, `seele_proto::quem_tem_a_chave`). Aqui só se
// diz o que veio conferido; quando algo não confere, o selo fica vermelho e o
// painel abre sozinho, uma vez por lista.
//
// Os ganchos fora daqui são dois: `desenharCabecaDoServidor` chama
// `desenharServidorCego`, e `itemDeMensagem` pergunta a `corpoDaMensagemCega`
// antes de desenhar o corpo. As frases são `FRASES_DO_CEGO` (`frases.js`).

"use strict";

/** O último retrato cego visto, para o painel redesenhar sem esperar outro. */
let retratoCego = null;
/** Se o aviso ao dono já abriu o painel sozinho (abre uma vez por aviso). */
let avisoAoDonoMostrado = false;
/** O convite cego pedido agora, esperando o `ConviteCegoCriado`. */
let conviteCegoNoAr = false;
/** O código da lista cujo alarme já abriu o painel (abre uma vez por lista). */
let alarmeDaListaMostrado = null;
/** O `snapshot` inteiro, para os nomes de quem não está na lista. */
let retratoDoServidorCego = null;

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
  selo.setAttribute("aria-haspopup", "dialog");
  selo.setAttribute("aria-controls", "cego-painel");
  selo.addEventListener("click", () => abrirPainelCego(!painelCegoAberto()));
  linha.append(selo);
  return selo;
}

/** O painel, montado uma vez: o redesenho só troca textos e o escondido. */
function painelCego() {
  let painel = $("cego-painel");
  if (painel) return painel;
  painel = elemento("section", "cego-painel");
  painel.id = "cego-painel";
  painel.hidden = true;
  painel.setAttribute("role", "dialog");
  painel.setAttribute("aria-labelledby", "cego-painel-titulo");

  const titulo = elemento("h2", "cego-titulo", FRASES_DO_CEGO.titulo);
  titulo.id = "cego-painel-titulo";
  const estado = elemento("p", "cego-estado");
  estado.id = "cego-estado";
  estado.setAttribute("aria-live", "polite");

  const aviso = elemento("div", "cego-aviso-ao-dono");
  aviso.id = "cego-aviso-ao-dono";
  aviso.hidden = true;
  aviso.setAttribute("role", "alert");
  const entendi = elemento("button", "cego-botao", FRASES_DO_CEGO.entendi);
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

  painel.append(
    titulo,
    elemento("p", "cego-texto", FRASES_DO_CEGO.explicacao),
    elemento("p", "cego-texto cego-texto-ve", FRASES_DO_CEGO.oQueVe),
    estado,
    aviso,
    recusa,
    blocoDeQuemTemAChave(),
    blocoDoConviteCego(),
  );

  const fechar = elemento("button", "cego-botao cego-fechar", FRASES_DO_CEGO.fechar);
  fechar.type = "button";
  fechar.addEventListener("click", () => abrirPainelCego(false));
  painel.append(fechar);
  painel.addEventListener("keydown", (evento) => {
    if (evento.key === "Escape") abrirPainelCego(false);
  });
  document.body.append(painel);
  return painel;
}

/** O convite com a chave: para quem, o botão, e o link que volta. */
function blocoDoConviteCego() {
  const bloco = elemento("div", "cego-convite");
  bloco.id = "cego-convite";
  bloco.hidden = true;
  const campo = elemento("input", "cego-campo");
  campo.id = "cego-convite-para-quem";
  campo.type = "text";
  campo.autocomplete = "off";
  const rotulo = elemento("label", "cego-rotulo", FRASES_DO_CEGO.paraQuem);
  rotulo.htmlFor = campo.id;
  const criar = elemento("button", "cego-botao", FRASES_DO_CEGO.criarLink);
  criar.type = "button";
  criar.id = "cego-convite-criar";
  const situacao = elemento("p", "cego-convite-situacao");
  situacao.id = "cego-convite-situacao";
  situacao.setAttribute("aria-live", "polite");
  const link = elemento("input", "cego-campo cego-link");
  link.id = "cego-convite-link";
  link.type = "text";
  link.readOnly = true;
  link.hidden = true;
  link.setAttribute("aria-label", FRASES_DO_CEGO.convidarTitulo);
  const copiar = elemento("button", "cego-botao", FRASES_DO_CEGO.copiar);
  copiar.type = "button";
  copiar.id = "cego-convite-copiar";
  copiar.hidden = true;
  copiar.addEventListener("click", () => copiarLinkCego(link.value));

  criar.addEventListener("click", () => {
    if (conviteCegoNoAr) return;
    conviteCegoNoAr = true;
    situacao.textContent = FRASES_DO_CEGO.criando;
    link.hidden = true;
    copiar.hidden = true;
    invoke("criar_convite_cego", { observacao: campo.value.trim(), entraDireto: true }).catch((falha) => {
      conviteCegoNoAr = false;
      situacao.textContent = fraseDaFalhaCega(falha);
    });
  });

  bloco.append(
    elemento("h3", "cego-subtitulo", FRASES_DO_CEGO.convidarTitulo),
    elemento("p", "cego-texto", FRASES_DO_CEGO.convidarExplicacao),
    rotulo,
    campo,
    criar,
    situacao,
    link,
    copiar,
  );
  return bloco;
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

/** Copia o link; sem a área de transferência, ele fica no campo para copiar à mão. */
async function copiarLinkCego(link) {
  const situacao = $("cego-convite-situacao");
  try {
    await navigator.clipboard.writeText(link);
    if (situacao) situacao.textContent = FRASES_DO_CEGO.linkPronto;
  } catch {
    if (situacao) situacao.textContent = FRASES_DO_CEGO.linkSemCopia;
    $("cego-convite-link")?.select();
  }
}

function painelCegoAberto() {
  const painel = $("cego-painel");
  return Boolean(painel && !painel.hidden);
}

/** Abre ou fecha o painel. Aberto, o foco vai ao título; fechado, volta ao selo. */
function abrirPainelCego(abrir) {
  const painel = painelCego();
  const selo = $("cego-selo");
  painel.hidden = !abrir;
  if (selo) selo.setAttribute("aria-expanded", String(abrir));
  if (abrir) {
    desenharPainelCego(retratoCego);
    const titulo = $("cego-painel-titulo");
    if (titulo) {
      titulo.tabIndex = -1;
      titulo.focus();
    }
  } else if (selo && painel.contains(document.activeElement)) {
    selo.focus();
  }
}

/**
 * **«Convidar pessoas» num servidor cego** (o item do menu do servidor e o
 * botão sob a lista de membros, `menu-servidor.js`): o painel do selo com o
 * convite com a chave, e o foco no «Para quem». Nunca o link de A PORTA, que
 * não leva a chave. Sem a chave neste aparelho, o painel diz por que ainda
 * não dá para convidar.
 */
function abrirConviteCego() {
  abrirPainelCego(true);
  const campo = $("cego-convite-para-quem");
  if (campo && !$("cego-convite").hidden) campo.focus();
}

/** O que muda no painel com o retrato. */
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
  $("cego-convite").hidden = !cego.tem_a_chave;
  desenharQuemTemAChave(cego);
}

/**
 * **O gancho do cabeçalho**: chamado por `desenharCabecaDoServidor` a cada
 * retrato. Num servidor comum (`snapshot.cego` ausente) nada aparece.
 */
function desenharServidorCego(snapshot) {
  const cego = snapshot?.cego ?? null;
  retratoCego = cego;
  retratoDoServidorCego = snapshot ?? null;
  if (!cego) {
    const selo = $("cego-selo");
    if (selo) selo.hidden = true;
    if (painelCegoAberto()) abrirPainelCego(false);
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
  desenharPainelCego(cego);
  // **O aviso ao dono abre o painel sozinho, uma vez**: é a única hora em
  // que dá para guardar a chave noutro aparelho antes de precisar dela.
  if (cego.aviso_ao_dono && !avisoAoDonoMostrado) {
    avisoAoDonoMostrado = true;
    abrirPainelCego(true);
  }
  if (!cego.aviso_ao_dono) avisoAoDonoMostrado = false;
  // **O alarme da lista também abre o painel sozinho**, uma vez por lista: é
  // quando alguém estranho pode estar lendo, e o aviso não pode ficar
  // escondido atrás de um clique.
  if (listaComAlarme(cego.lista)) {
    if (alarmeDaListaMostrado !== cego.lista.codigo) {
      alarmeDaListaMostrado = cego.lista.codigo;
      if (!painelCegoAberto()) abrirPainelCego(true);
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

// O convite que o servidor criou volta com o segredo (que ele nunca viu):
// o link sai do Rust, com o endereço e a impressão desta sessão.
listen("seele://event", (evento) => {
  const criado = evento?.payload?.ConviteCegoCriado;
  if (!criado) return;
  conviteCegoNoAr = false;
  invoke("link_do_convite_cego", { token: criado.token, segredo: criado.segredo ?? null })
    .then((link) => {
      const campo = $("cego-convite-link");
      const copiar = $("cego-convite-copiar");
      if (campo) {
        campo.value = link;
        campo.hidden = false;
      }
      if (copiar) copiar.hidden = false;
      return copiarLinkCego(link);
    })
    .catch((falha) => {
      const situacao = $("cego-convite-situacao");
      if (situacao) situacao.textContent = fraseDaFalhaCega(falha);
    });
});
