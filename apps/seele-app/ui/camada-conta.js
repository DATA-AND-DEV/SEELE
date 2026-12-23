// CONTA-APP-INICIO
// ------------------------------------------------------------------ CONTA
//
// CONFIGURAÇÕES › CONTA, no app (desenho da conta; plano alcance e conta, C3).
// A regra é do núcleo (`seele_core::conta`, pela FFI e por `conta.rs`): cada
// comando devolve a tela nova (`TelaDaConta`), que este arquivo só desenha, ou
// o código da falha, que vira a frase de `FRASES_DA_CONTA.erros`.
//
// A senha e as palavras saem do campo assim que o pedido parte, deu certo ou
// não: um segredo esquecido num campo fica à vista de quem passar pela tela. A
// chave nunca vem para cá; a frase só vem quando a pessoa pede, depois do aviso.

/** A última tela que o Rust mandou. */
let contaEmMaos = null;
/** As posições que a confirmação da frase pede agora. */
let posicoesDaFrase = [];

/** A frase de uma falha do Rust, pelo código; nunca o texto colado. */
function fraseDaContaRecusada(codigo) {
  return FRASES_DA_CONTA.erros[codigo] ?? FRASES_DA_CONTA.desconhecida;
}

/** Uma data em ms (ou s, com `emSegundos`) por extenso, curta. */
function quandoNaConta(valor, emSegundos = false) {
  const ms = Number(valor || 0) * (emSegundos ? 1000 : 1);
  if (!ms) return "";
  return new Date(ms).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

/** O corpo do bloco do último botão apertado na seção: a resposta vai para lá. */
let blocoDaUltimaAcao = null;
$("painel-conta").addEventListener("click", (evento) => {
  const corpo = evento.target.closest?.("button")?.closest(".server-bloco-corpo");
  if (corpo) blocoDaUltimaAcao = corpo;
});

/** Um elemento que está de fato na tela (nem ele nem um pai escondido). */
function aVistaNaConta(el) {
  return Boolean(el?.isConnected && !el.closest("[hidden]"));
}

/**
 * Escreve a resposta, no fim do bloco de quem apertou: no pé da seção, ela
 * ficava a uma tela de rolagem do botão («E-mail ou senha não conferem» longe
 * do «Entrar»). Se o pedido escondeu aquele bloco, ela vai para o primeiro.
 * `tom` é `"erro"` para uma recusa.
 */
function statusDaConta(texto, tom = "") {
  const status = $("conta-status");
  const alvo = aVistaNaConta(blocoDaUltimaAcao)
    ? blocoDaUltimaAcao
    : $("painel-conta").querySelector(".server-bloco:not([hidden]) .server-bloco-corpo");
  if (alvo && status.parentElement !== alvo) alvo.append(status);
  status.textContent = texto;
  if (tom) status.dataset.tom = tom;
  else delete status.dataset.tom;
  // Na janela pequena, a resposta pode cair abaixo da dobra: ela vem à vista.
  if (texto && texto !== FRASES_DA_CONTA.aguarde) status.scrollIntoView?.({ block: "nearest" });
}

/** Um `<li>` com texto e, se vier, um botão. */
function itemDaConta(texto, botao) {
  const li = document.createElement("li");
  const rotulo = document.createElement("span");
  rotulo.textContent = texto;
  li.append(rotulo);
  if (botao) li.append(botao);
  return li;
}

function botaoDaConta(rotulo, aoClicar) {
  const botao = document.createElement("button");
  botao.type = "button";
  botao.className = "botao-fantasma";
  botao.textContent = rotulo;
  botao.addEventListener("click", aoClicar);
  return botao;
}

/** A frase em blocos numerados, numa `<ol>`. */
function desenharFraseEmBlocos(alvo, blocos) {
  // Uma palavra por casa, com o número dela, numa grade de três colunas: a
  // folha de anotar do protótipo (`Entry.tsx`, «Anote as 24 palavras na
  // ordem»). Os blocos de quatro do Rust continuam sendo a ordem de leitura.
  alvo.replaceChildren();
  alvo.classList.add("conta-palavras-grade");
  for (const bloco of blocos) {
    for (const [n, palavra] of bloco) {
      const li = document.createElement("li");
      const numero = document.createElement("span");
      numero.className = "conta-palavra-numero";
      numero.setAttribute("aria-hidden", "true");
      numero.textContent = String(n);
      li.append(numero, document.createTextNode(palavra));
      li.setAttribute("aria-label", `${n}. ${palavra}`);
      alvo.append(li);
    }
  }
  alvo.hidden = false;
}

/** Desenha a seção a partir da tela do Rust. */
function pintarConta(tela) {
  if (!tela) return;
  const antes = contaEmMaos?.estado;
  contaEmMaos = tela;
  const { estado } = tela;
  // Entrou, trocou de pessoa, saiu ou sincronizou: a tela inicial, que está
  // atrás destas CONFIGURAÇÕES, relê os servidores (`camada-servidores.js`).
  if (antes?.entrou !== estado.entrou || antes?.codigo !== estado.codigo || antes?.sincronizado_em !== estado.sincronizado_em) {
    document.dispatchEvent(new Event("seele:servidores-da-conta"));
  }
  const entrou = Boolean(estado.entrou);
  const faltaConfirmar = !entrou && Boolean(estado.email);

  $("conta-estado").textContent = entrou
    ? `${FRASES_DA_CONTA.entrou(estado.email ?? "", estado.aparelho ?? "")} ${
        estado.sincronizado_em
          ? FRASES_DA_CONTA.sincronizadoEm(quandoNaConta(estado.sincronizado_em))
          : FRASES_DA_CONTA.nuncaSincronizou
      }`
    : faltaConfirmar
      ? FRASES_DA_CONTA.faltaConfirmar(estado.email)
      : FRASES_DA_CONTA.semConta();
  $("conta-formulario").hidden = entrou;
  $("conta-confirmar").hidden = !faltaConfirmar;
  // Uma ação principal por vez: esperando a confirmação, é colar o link; sem
  // conta, é criá-la.
  $("conta-criar").className = faltaConfirmar ? "botao-fantasma" : "botao";
  $("conta-aberta").hidden = !entrou;
  $("conta-bloco-aparelhos").hidden = !entrou;
  $("conta-bloco-servidores").hidden = !entrou;
  $("conta-bloco-senha").hidden = !entrou;
  $("conta-exportar").hidden = !entrou;
  $("conta-apagar").hidden = !entrou;
  if (!entrou) {
    $("conta-aviso-aparelhos").hidden = true;
    $("conta-exportado").hidden = true;
  }

  // O endereço só é reescrito quando ninguém está digitando nele.
  if (document.activeElement !== $("conta-url")) $("conta-url").value = estado.url_padrao ? "" : estado.url;
  $("conta-url").placeholder = estado.url_padrao ? estado.url : "";

  // A troca de pessoa esperando o «trocar» (decisões C e G).
  const troca = tela.troca;
  $("conta-troca").hidden = !troca;
  if (troca) {
    $("conta-troca-texto").textContent = FRASES_DA_CONTA.troca(troca);
    const lista = $("conta-troca-hospedados");
    lista.replaceChildren();
    if (troca.hospedados.length) {
      // A frase abre a lista e não é um item dela: sem a linha de baixo.
      const titulo = itemDaConta(FRASES_DA_CONTA.trocaHospedados);
      titulo.className = "conta-lista-titulo";
      lista.append(titulo);
      for (const nome of troca.hospedados) lista.append(itemDaConta(nome));
    }
  }

  // Os servidores da conta, com «hospedado no PC X».
  const servidores = $("conta-servidores");
  servidores.replaceChildren();
  for (const servidor of tela.servidores ?? []) {
    const onde = servidor.hospedado_em ? ` · ${FRASES_DA_CONTA.hospedadoEm(servidor.hospedado_em)}` : "";
    servidores.append(itemDaConta(`${servidor.nome}${onde}`));
  }
  if (!servidores.children.length) servidores.append(itemDaConta(FRASES_DA_CONTA.semServidores));

  // As identidades guardadas, cada uma com a frase à mão.
  const arquivadas = $("conta-arquivadas");
  arquivadas.replaceChildren();
  for (const guardada of tela.arquivadas ?? []) {
    arquivadas.append(
      itemDaConta(
        FRASES_DA_CONTA.arquivadaEm(guardada.codigo, quandoNaConta(guardada.arquivada_em, true)),
        botaoDaConta(FRASES_DA_CONTA.verFrase, () => verFraseArquivada(guardada.nome)),
      ),
    );
  }
  if (!arquivadas.children.length) arquivadas.append(itemDaConta(FRASES_DA_CONTA.semArquivadas));
}

/** Desenha a seção: chamada ao abrir (`abrirSecao`, `tela-server.js`). */
async function desenharConta() {
  $("conta-criar-nota").textContent = FRASES_DA_CONTA.criarNota();
  $("conta-sair-nota").textContent = FRASES_DA_CONTA.sairNota();
  $("conta-frase-aviso").textContent = FRASES_DA_CONTA.avisoDaFrase;
  $("conta-esqueci-nota").textContent = FRASES_DA_CONTA.esqueciNota;
  $("conta-remover-nota").textContent = FRASES_DA_CONTA.removerNota;
  $("conta-aparelhos-nota").textContent = FRASES_DA_CONTA.encerrarNota;
  $("conta-lgpd").textContent = FRASES_DA_CONTA.lgpd;
  try {
    pintarConta(await invoke("conta_estado"));
  } catch (falha) {
    statusDaConta(fraseDaContaRecusada(falha), "erro");
    return;
  }
  if (contaEmMaos?.estado.entrou) {
    desenharAparelhos().catch((falha) => console.warn("conta:", falha));
    desenharSeloDaConta().catch((falha) => console.warn("selo:", falha));
    desenharTurmaBeta().catch((falha) => console.warn("turma beta:", falha));
  } else {
    $("conta-selo").hidden = true;
    $("conta-beta").hidden = true;
  }
}

/**
 * **Os seus efeitos especiais** (2.0.2; 2.0.6, pedido do dono de 05/12): qual
 * selo a conta tem e o que os outros veem dela — o selo no perfil, o brilho e
 * o carimbo nos cartões dos servidores dela —, guardado na conta
 * (`meus_efeitos`). Sem selo (sem Premium, ou o serviço sem resposta e nenhum
 * guardado) o bloco não aparece: não há o que esconder. Cada linha só aparece
 * com o selo que dá aquele efeito: o brilho é dos tipos Premium, o carimbo,
 * da turma beta. Sem o serviço, só o selo se escolhe, neste aparelho.
 */
const TIPOS_COM_BRILHO = new Set(["premium", "premium_beta"]);
const TIPOS_COM_CARIMBO = new Set(["premium_beta", "beta"]);
let meusEfeitos = null;

function notaDosMeusEfeitos(efeitos, tipo) {
  if (!efeitos.servico) return FRASES_DA_CONTA.efeitosSemServico;
  const ligados = [efeitos.selo, TIPOS_COM_BRILHO.has(tipo) && efeitos.brilho, TIPOS_COM_CARIMBO.has(tipo) && efeitos.carimbo];
  return ligados.some(Boolean) ? FRASES_DA_CONTA.efeitosNota : FRASES_DA_CONTA.efeitosEscondidos;
}

async function desenharSeloDaConta() {
  const selo = typeof lerMeuSelo === "function" ? await lerMeuSelo() : await invoke("meu_selo");
  const bloco = $("conta-selo");
  bloco.hidden = !selo?.tipo;
  if (!selo?.tipo) return;
  const marca = marcaDoSelo(selo);
  $("conta-selo-qual").replaceChildren(...(marca ? [marca] : []));
  try {
    meusEfeitos = await invoke("meus_efeitos");
  } catch (falha) {
    console.debug("meus_efeitos:", falha);
    meusEfeitos = { selo: Boolean(selo.mostrar), brilho: true, carimbo: true, servico: false };
  }
  bloco.dataset.tipo = selo.tipo;
  $("conta-selo-mostrar").checked = Boolean(meusEfeitos.selo);
  const linhas = [
    ["conta-efeito-brilho", TIPOS_COM_BRILHO, meusEfeitos.brilho],
    ["conta-efeito-carimbo", TIPOS_COM_CARIMBO, meusEfeitos.carimbo],
  ];
  for (const [id, tipos, ligado] of linhas) {
    $(`${id}-linha`).hidden = !tipos.has(selo.tipo);
    $(id).checked = Boolean(ligado);
    $(id).disabled = !meusEfeitos.servico;
  }
  $("conta-selo-nota").textContent = notaDosMeusEfeitos(meusEfeitos, selo.tipo);
}

/**
 * Uma chave dos seus efeitos mudou: vai à conta (ou, sem o serviço, o selo
 * fica neste aparelho). O selo é republicado nos servidores abertos e os
 * cartões perguntam os selos de novo: o seu servidor muda na hora.
 */
async function escolherMeuEfeito(nome, ligado, chave) {
  const tipo = $("conta-selo").dataset.tipo;
  try {
    if (meusEfeitos?.servico) {
      meusEfeitos = await invoke("escolher_meus_efeitos", { [nome]: ligado });
    } else if (nome === "selo") {
      await invoke("escolher_mostrar_selo", { mostrar: ligado });
      meusEfeitos = { ...(meusEfeitos ?? {}), selo: ligado };
    } else {
      throw new Error("sem o serviço");
    }
  } catch (falha) {
    console.warn("escolher_meus_efeitos:", falha);
    chave.checked = !ligado;
    $("conta-selo-nota").textContent = meusEfeitos?.servico ? FRASES_DA_CONTA.efeitosNaoGuardados : FRASES_DA_CONTA.seloNaoGuardado;
    return;
  }
  $("conta-selo-nota").textContent = notaDosMeusEfeitos(meusEfeitos, tipo);
  // O servidor da vista recebe o selo agora; os outros, na próxima leitura
  // dos perfis de cada um (ou na publicação de hora em hora).
  if (nome === "selo") {
    if (typeof lerMeuSelo === "function") lerMeuSelo();
    if (typeof publicarOSelo === "function") publicarOSelo();
  } else if (typeof renovarOsSelos === "function") {
    renovarOsSelos();
  }
}

for (const [id, nome] of [["conta-selo-mostrar", "selo"], ["conta-efeito-brilho", "brilho"], ["conta-efeito-carimbo", "carimbo"]]) {
  $(id).addEventListener("change", (evento) => escolherMeuEfeito(nome, evento.target.checked, evento.target));
}

/**
 * **A escolha mudou noutro lugar** (o painel do site, outro aparelho): a
 * espera longa da conta avisa — `seele://conta-mudou` com `conta`, ou a marca
 * dos efeitos (`seele://efeitos-premium`). O Rust relê e guarda o selo; o
 * bloco aberto se redesenha e o selo vai de novo aos servidores.
 */
async function relerOsMeusEfeitos() {
  try {
    meusEfeitos = await invoke("meus_efeitos");
  } catch (falha) {
    console.debug("meus_efeitos:", falha);
    return;
  }
  if (!$("conta-selo").hidden) desenharSeloDaConta().catch((falha) => console.warn("selo:", falha));
  if (typeof lerMeuSelo === "function") lerMeuSelo();
  if (typeof publicarOSelo === "function") publicarOSelo();
}
listen("seele://conta-mudou", (mensagem) => {
  if (mensagem?.payload?.conta) relerOsMeusEfeitos();
});
listen("seele://efeitos-premium", () => relerOsMeusEfeitos());

// ------------------------------------------- os efeitos especiais dos outros

/**
 * **Os efeitos especiais dos outros** (2.0.6, CONFIGURAÇÕES › APARÊNCIA): uma
 * chave por efeito, com o que vale agora (`efeitoDosOutrosLigado`, `base.js`).
 * Com o movimento reduzido do sistema, o brilho e a moldura ficam desligados e
 * a chave deles também, com a frase que diz por quê.
 */
function desenharEfeitosDosOutros() {
  let peloSistema = false;
  for (const chave of document.querySelectorAll("[data-efeito-dos-outros]")) {
    const nome = chave.dataset.efeitoDosOutros;
    const parado = efeitoParadoPeloSistema(nome);
    peloSistema ||= parado;
    chave.checked = efeitoDosOutrosLigado(nome);
    chave.disabled = parado;
  }
  $("efeitos-dos-outros-nota").textContent = peloSistema
    ? FRASES_DOS_EFEITOS_DOS_OUTROS.pelosistema
    : FRASES_DOS_EFEITOS_DOS_OUTROS.nota;
}

for (const chave of document.querySelectorAll("[data-efeito-dos-outros]")) {
  chave.addEventListener("change", async (evento) => {
    const nome = evento.target.dataset.efeitoDosOutros;
    try {
      await escolherEfeitoDosOutros(nome, evento.target.checked);
    } catch (falha) {
      console.warn("escolher_efeitos_dos_outros:", falha);
      $("efeitos-dos-outros-nota").textContent = FRASES_DOS_EFEITOS_DOS_OUTROS.naoGuardado;
      evento.target.checked = efeitoDosOutrosLigado(nome);
      return;
    }
    desenharEfeitosDosOutros();
  });
}
document.addEventListener("seele:efeitos-dos-outros", desenharEfeitosDosOutros);
desenharEfeitosDosOutros();

// ------------------------------------------------------- o programa beta

/**
 * **O programa beta** (2.0.3). Sem resposta do serviço o bloco some: não há
 * o que mostrar sem saber se a pessoa está na turma.
 */
async function desenharTurmaBeta() {
  const bloco = $("conta-beta");
  let turma;
  try {
    turma = await invoke("turma_beta");
  } catch (falha) {
    console.warn("turma_beta:", falha);
    bloco.hidden = true;
    return;
  }
  bloco.hidden = false;
  $("conta-beta-convite-nota").textContent = FRASES_DO_BETA.conviteNota;
  $("conta-beta-fora").hidden = Boolean(turma.turma);
  $("conta-beta-dentro").hidden = !turma.turma;
  if (!turma.turma) return;
  $("conta-beta-glifo").replaceChildren(glifo("selo-turma"));
  $("conta-beta-numero").textContent = FRASES_DO_BETA.numero(turma.numero ?? "?");
  const desde = turma.desde ? new Date(turma.desde * 1000).toLocaleDateString("pt-BR") : "";
  $("conta-beta-desde").textContent = FRASES_DO_BETA.desde(desde, turma.origem);
  $("conta-beta-canal").checked = Boolean(turma.canal_beta);
  $("conta-beta-canal-nota").textContent = FRASES_DO_BETA.canalNota;
  const agradecendo = typeof turma.agradecimentos === "string";
  $("conta-beta-agradecer").checked = agradecendo;
  $("conta-beta-apelido-campo").hidden = !agradecendo;
  $("conta-beta-apelido").value = turma.agradecimentos ?? "";
  $("conta-beta-premium-nota").textContent = FRASES_DO_BETA.premiumNota;
}

/** A frase do bloco beta: a de um código de erro conhecido, ou a da conta. */
function fraseDoBeta(codigo) {
  return FRASES_DO_BETA.erros[codigo] ?? fraseDaContaRecusada(codigo);
}

/** Depois de entrar ou sair: o selo novo vai ao perfil, à prévia e à lista. */
function relerOSeloDaTurma() {
  if (typeof lerMeuSelo === "function") lerMeuSelo();
  if (typeof publicarOSelo === "function") publicarOSelo();
  desenharSeloDaConta().catch((falha) => console.warn("selo:", falha));
}

$("conta-beta-aceitar").addEventListener("click", async () => {
  const codigo = $("conta-beta-codigo").value.trim();
  if (!codigo) return;
  const botao = $("conta-beta-aceitar");
  botao.disabled = true;
  try {
    const numero = await invoke("aceitar_convite_beta", { codigo });
    $("conta-beta-codigo").value = "";
    await desenharTurmaBeta();
    $("conta-beta-nota").textContent = FRASES_DO_BETA.entrou(numero);
    relerOSeloDaTurma();
  } catch (falha) {
    $("conta-beta-nota").textContent = fraseDoBeta(String(falha));
  } finally {
    botao.disabled = false;
  }
});

$("conta-beta-canal").addEventListener("change", async (evento) => {
  const receber = evento.target.checked;
  try {
    await invoke("escolher_canal_beta", { receber });
    $("conta-beta-nota").textContent = "";
  } catch (falha) {
    console.warn("escolher_canal_beta:", falha);
    evento.target.checked = !receber;
    $("conta-beta-nota").textContent = FRASES_DO_BETA.canalNaoGuardado;
  }
});

/** Grava o apelido dos agradecimentos (`null` desliga). */
async function gravarAgradecimentos(apelido) {
  try {
    const salvo = await invoke("agradecimentos_beta", { apelido });
    $("conta-beta-agradecer").checked = typeof salvo === "string";
    $("conta-beta-apelido-campo").hidden = typeof salvo !== "string";
    $("conta-beta-nota").textContent = typeof salvo === "string" ? FRASES_DO_BETA.apelidoSalvo : "";
  } catch (falha) {
    $("conta-beta-nota").textContent = fraseDoBeta(String(falha));
    await desenharTurmaBeta().catch(() => {});
  }
}

$("conta-beta-agradecer").addEventListener("change", (evento) => {
  if (evento.target.checked) {
    // Ligar só abre o campo: o nome vai ao ar quando a pessoa o escreve.
    $("conta-beta-apelido-campo").hidden = false;
    $("conta-beta-nota").textContent = FRASES_DO_BETA.agradecimentosNota;
    $("conta-beta-apelido").focus();
  } else {
    gravarAgradecimentos(null);
  }
});

// O apelido vale quando a pessoa sai do campo (ou aperta Enter), como as
// outras escolhas da tela: sem botão de salvar.
$("conta-beta-apelido").addEventListener("change", () => {
  const apelido = $("conta-beta-apelido").value.trim();
  if (apelido) gravarAgradecimentos(apelido);
  else $("conta-beta-nota").textContent = FRASES_DO_BETA.erros.pedido_invalido;
});

$("conta-beta-sair").addEventListener("click", () => {
  abrirConfirmacao("Sair da turma beta?", FRASES_DO_BETA.confirmarSair, "Sair da turma", async () => {
    try {
      await invoke("sair_da_turma_beta");
      await desenharTurmaBeta();
      $("conta-beta-nota").textContent = FRASES_DO_BETA.saiu;
      relerOSeloDaTurma();
    } catch (falha) {
      $("conta-beta-nota").textContent = fraseDoBeta(String(falha));
    }
  });
});

/** A lista de aparelhos conectados. */
async function desenharAparelhos(lista) {
  const aparelhos = lista ?? (await invoke("conta_aparelhos"));
  const alvo = $("conta-aparelhos");
  alvo.replaceChildren();
  const daqui = contaEmMaos?.estado.aparelho;
  for (const aparelho of aparelhos) {
    const visto = FRASES_DA_CONTA.vistoEm(quandoNaConta(aparelho.visto_em, true));
    const este = aparelho.nome === daqui ? ` (${FRASES_DA_CONTA.esteAparelho})` : "";
    alvo.append(
      itemDaConta(
        `${aparelho.nome}${este} · ${visto}`,
        botaoDaConta(FRASES_DA_CONTA.encerrar, () =>
          mexerNaConta(() => invoke("conta_encerrar_aparelho", { id: aparelho.id }), null).then((nova) => {
            if (Array.isArray(nova)) desenharAparelhos(nova);
          }),
        ),
      ),
    );
  }
}

// Sair da conta apaga as senhas de servidor do cofre do sistema; quando ele não
// confirma, a pessoa precisa saber (`esquecer_as_senhas`, em `main.rs`).
let senhasFicaram = false;
listen("seele://senhas-nao-apagadas", () => { senhasFicaram = true; });

/**
 * Faz um pedido, desenha a tela que volta (quando volta uma) e escreve a frase.
 * Devolve o que o Rust devolveu, ou `undefined` na falha.
 */
async function mexerNaConta(pedido, frase) {
  statusDaConta(FRASES_DA_CONTA.aguarde);
  try {
    const resposta = await pedido();
    if (resposta && typeof resposta === "object" && "estado" in resposta) pintarConta(resposta);
    statusDaConta(typeof frase === "function" ? frase(resposta) : (frase ?? ""));
    if (senhasFicaram) {
      senhasFicaram = false;
      statusDaConta(FRASES_DO_MENU_DO_SERVIDOR.senhasNaoApagadas, "erro");
    }
    return resposta ?? null;
  } catch (falha) {
    statusDaConta(fraseDaContaRecusada(falha), "erro");
    return undefined;
  }
}

/** Tira o valor de um campo de segredo e o esvazia já. */
function tirarSegredo(id) {
  const valor = $(id).value;
  $(id).value = "";
  return valor;
}

$("conta-criar").addEventListener("click", () => {
  const email = $("conta-email").value.trim();
  const senha = tirarSegredo("conta-senha");
  mexerNaConta(() => invoke("conta_criar", { email, senha }), FRASES_DA_CONTA.criada);
});

$("conta-entrar").addEventListener("click", async () => {
  const email = $("conta-email").value.trim();
  const senha = tirarSegredo("conta-senha");
  const entrada = await mexerNaConta(() => invoke("conta_entrar", { email, senha }), null);
  if (!entrada) return;
  pintarConta(entrada.tela);
  const aviso = $("conta-aviso-aparelhos");
  aviso.hidden = !(entrada.outros_aparelhos > 0);
  aviso.textContent = entrada.outros_aparelhos > 0 ? FRASES_DA_CONTA.outrosAparelhos(entrada.outros_aparelhos) : "";
  statusDaConta(entrada.tela.troca ? "" : FRASES_DA_CONTA.entrouAgora);
  if (entrada.tela.estado.entrou) desenharAparelhos().catch((falha) => console.warn("conta:", falha));
});

$("conta-confirmar-email").addEventListener("click", async () => {
  const link = $("conta-link").value.trim();
  const tela = await mexerNaConta(() => invoke("conta_confirmar_email", { link }), FRASES_DA_CONTA.confirmado);
  if (tela) $("conta-link").value = "";
});

$("conta-troca-confirmar").addEventListener("click", () => {
  mexerNaConta(() => invoke("conta_confirmar_troca"), FRASES_DA_CONTA.trocou).then((tela) => {
    if (tela?.estado?.entrou) desenharAparelhos().catch((falha) => console.warn("conta:", falha));
  });
});

$("conta-troca-desistir").addEventListener("click", () => {
  mexerNaConta(() => invoke("conta_desistir_da_troca"), FRASES_DA_CONTA.naoTrocou);
});

$("conta-sincronizar").addEventListener("click", () => {
  mexerNaConta(() => invoke("conta_sincronizar"), null).then((tela) => {
    if (tela) statusDaConta(FRASES_DA_CONTA.sincronizadoEm(quandoNaConta(tela.estado.sincronizado_em)));
  });
});

/** Esconde a pergunta do Cloudflare ao sair e devolve os botões de sempre. */
function fecharSairComCloudflare() {
  $("conta-sair-cloudflare").hidden = true;
  $("conta-sair").disabled = false;
}

/**
 * **Sair da conta** (decisão H). Com a configuração da Cloudflare neste
 * computador (desde a 2.0.6 ela vem junto com a conta), a tela pergunta antes
 * se ela fica só aqui ou sai daqui; sem ela, sai direto, como sempre. Uma
 * falha ao perguntar não segura ninguém na conta: sai mantendo, que é como
 * era antes.
 */
$("conta-sair").addEventListener("click", async () => {
  let temCloudflare = false;
  try {
    temCloudflare = (await invoke("conta_tem_cloudflare")) === true;
  } catch (falha) {
    console.warn("conta: não deu para saber da Cloudflare deste computador:", falha);
  }
  if (!temCloudflare) {
    mexerNaConta(() => invoke("conta_sair"), FRASES_DA_CONTA.saiu());
    return;
  }
  $("conta-sair-cloudflare-texto").textContent = FRASES_DA_CONTA.sairCloudflare;
  $("conta-sair-cloudflare").hidden = false;
  $("conta-sair").disabled = true;
  $("conta-sair-manter").focus();
});

$("conta-sair-cancelar").addEventListener("click", () => {
  fecharSairComCloudflare();
  $("conta-sair").focus();
});

$("conta-sair-manter").addEventListener("click", () => {
  fecharSairComCloudflare();
  mexerNaConta(() => invoke("conta_sair", { cloudflare: "manter" }), FRASES_DA_CONTA.saiuMantendoCloudflare);
});

$("conta-sair-apagar").addEventListener("click", () => {
  fecharSairComCloudflare();
  mexerNaConta(() => invoke("conta_sair", { cloudflare: "apagar" }), FRASES_DA_CONTA.saiuApagandoCloudflare);
});

$("conta-trocar-senha").addEventListener("click", () => {
  const senha = tirarSegredo("conta-senha-nova");
  mexerNaConta(() => invoke("conta_trocar_senha", { senha }), FRASES_DA_CONTA.senhaTrocada);
});

// A frase: o aviso já está escrito acima do botão; ela só vem pedida.
$("conta-mostrar-frase").addEventListener("click", async () => {
  const frase = await mexerNaConta(() => invoke("conta_mostrar_frase"), "");
  if (!frase) return;
  desenharFraseEmBlocos($("conta-frase"), frase.blocos);
  posicoesDaFrase = frase.posicoes;
  $("conta-frase-pedido").textContent = FRASES_DA_CONTA.pedidoDaFrase(posicoesDaFrase);
  const campos = $("conta-frase-campos");
  campos.replaceChildren();
  for (const n of posicoesDaFrase) {
    const rotulo = document.createElement("label");
    rotulo.className = "server-nome-campo";
    const nome = document.createElement("span");
    nome.className = "rotulo";
    nome.textContent = FRASES_DA_CONTA.palavraN(n);
    const campo = document.createElement("input");
    campo.dataset.posicao = String(n);
    campo.spellcheck = false;
    campo.autocomplete = "off";
    campo.setAttribute("autocapitalize", "none");
    rotulo.append(nome, campo);
    campos.append(rotulo);
  }
  $("conta-frase-confirmar").hidden = false;
  // Com as palavras à vista, o «Mostrar» não tem mais o que mostrar.
  $("conta-mostrar-frase").hidden = true;
});

$("conta-conferir-frase").addEventListener("click", async () => {
  const respostas = [...$("conta-frase-campos").querySelectorAll("input")].map((campo) => [
    Number(campo.dataset.posicao),
    campo.value.trim(),
  ]);
  const confere = await mexerNaConta(() => invoke("conta_conferir_frase", { respostas }), null);
  if (confere === undefined) return;
  statusDaConta(confere ? FRASES_DA_CONTA.fraseConfere : FRASES_DA_CONTA.fraseNaoConfere, confere ? "" : "erro");
  if (confere) {
    // Conferida, a frase sai da tela: ela foi para o papel.
    $("conta-frase").replaceChildren();
    $("conta-frase").hidden = true;
    $("conta-frase-confirmar").hidden = true;
    $("conta-frase-campos").replaceChildren();
    $("conta-mostrar-frase").hidden = false;
  }
});

// Enquanto digita as 24 palavras, a última sugere a da lista mais perto.
$("conta-palavras").addEventListener("input", async () => {
  const ultima = $("conta-palavras").value.match(/\S+$/)?.[0] ?? "";
  if (ultima.length < 3) {
    $("conta-sugestao").textContent = "";
    return;
  }
  try {
    const sugerida = await invoke("conta_sugerir_palavra", { palavra: ultima });
    $("conta-sugestao").textContent = sugerida && sugerida !== ultima ? FRASES_DA_CONTA.sugestao(sugerida) : "";
  } catch {
    $("conta-sugestao").textContent = "";
  }
});

$("conta-recuperar").addEventListener("click", async () => {
  const palavras = tirarSegredo("conta-palavras");
  $("conta-sugestao").textContent = "";
  await mexerNaConta(
    () => invoke("conta_recuperar_pela_frase", { palavras }),
    (tela) => (tela?.troca ? "" : FRASES_DA_CONTA.recuperarMesma),
  );
});

$("conta-nova-senha-pela-frase").addEventListener("click", () => {
  const palavras = tirarSegredo("conta-palavras");
  const senha = tirarSegredo("conta-senha-pela-frase");
  $("conta-sugestao").textContent = "";
  mexerNaConta(() => invoke("conta_nova_senha_pela_frase", { palavras, senha }), FRASES_DA_CONTA.senhaTrocada);
});

async function verFraseArquivada(nome) {
  const frase = await mexerNaConta(() => invoke("conta_frase_arquivada", { nome }), "");
  if (frase) desenharFraseEmBlocos($("conta-frase-arquivada"), frase.blocos);
}

$("conta-remover-identidade").addEventListener("click", () => {
  abrirConfirmacao("Remover minha identidade?", FRASES_DA_CONTA.confirmarRemover, "Remover", () =>
    mexerNaConta(() => invoke("conta_remover_identidade"), FRASES_DA_CONTA.removida),
  );
});

$("conta-exportar").addEventListener("click", async () => {
  const dados = await mexerNaConta(() => invoke("conta_exportar"), FRASES_DA_CONTA.exportado);
  if (typeof dados !== "string") return;
  $("conta-exportado").textContent = dados;
  $("conta-exportado").hidden = false;
});

$("conta-apagar").addEventListener("click", () => {
  abrirConfirmacao("Apagar a conta?", FRASES_DA_CONTA.confirmarApagar, "Apagar", () =>
    mexerNaConta(() => invoke("conta_apagar"), FRASES_DA_CONTA.apagada),
  );
});

$("conta-guardar-url").addEventListener("click", () => {
  const url = $("conta-url").value.trim();
  mexerNaConta(
    () => invoke("conta_definir_url", { url }),
    (tela) => (tela?.estado?.url_padrao ? FRASES_DA_CONTA.urlPadrao : FRASES_DA_CONTA.urlGuardada),
  );
});
// CONTA-APP-FIM
