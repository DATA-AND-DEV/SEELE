// SEELE — a portaria: a porta do servidor que esta janela hospeda.
//
// ADR 0030. O buraco que isto fecha, nas palavras do dono: «precisava ter uma
// tela de permissão para usuários não registrados nos servidores, assim não entra
// qualquer um». O servidor sabia fechar a porta desde o ADR 0021 e o único
// caminho até lá era o terminal — que é exatamente o que o público do botão
// HOSPEDAR AQUI não abre.
//
// ---- as três camadas, e por que as três aparecem juntas ----
//
// Senha e convite decidem sobre um **segredo**; a portaria decide sobre
// **gente**. Elas são conjuntivas: passar por uma não dispensa a outra. Um
// painel que mostrasse uma de cada vez faria quem hospeda achar que fechou a
// porta ao pôr uma senha, quando o que ele fez foi fechar um dos três trincos.
// Por isso as três estão sempre na tela, sempre com o estado em palavras.
//
// ---- o que esta camada não faz ----
//
// Não modera. Revogar uma admissão **não** derruba quem está dentro e **não** é
// banir: é «pergunte-me outra vez». Derrubar e barrar têm verbos próprios e
// moram na caixa de moderação, e misturar as duas coisas aqui faria um ato
// brando ter consequência violenta — que é como uma interface ensina a não
// apertar nada.
//
// ---- toda classe daqui começa por `portaria-` ----
//
// As folhas caem num só espaço de nomes, na ordem em que `index.html` as
// carrega, e duas escolhendo o mesmo nome não é conflito que o navegador
// reporte: é a de baixo ganhando todo empate em silêncio.
// `no_two_screens_claim_the_same_class_name` guarda isso.

"use strict";

/** Para onde o teclado volta quando esta camada fecha. */
let focoAntesDaPortaria = null;

/**
 * Os degraus do ADR 0022 que significam «dá para chegar aqui de fora».
 *
 * Os nomes são os de `Degrau::nome()`, no `seele-server`, e são exatamente as
 * variantes em que `Degrau::alcanca_de_fora()` responde `true`. Não é
 * coincidência a manter à mão: `the_alarm_names_the_rungs_the_ladder_actually_reports`
 * lê as duas listas e reprova quando elas divergem.
 *
 * Nasceu divergente. A lista dizia `EnderecoGlobal`, `PortaAberta` e
 * `PontoDeEncontro`, e **nenhum desses três nomes existe** do lado Rust — o
 * alarme comparava contra invenções, nunca dava igual, e o vermelho de «este
 * Server está aberto e alcançável de fora» simplesmente não aparecia. Um alarme
 * que não dispara não é um alarme silencioso: é um alarme que ninguém sabe que
 * está quebrado.
 *
 * `SoRedeLocal` e `RedeLocalOuVpn` são os que não estão aqui, e a distinção é o
 * alarme inteiro: um servidor aberto na rede de casa é o padrão que o ADR 0021
 * defende de propósito; o mesmo Server aberto com endereço alcançável da
 * internet é outra coisa, e é dessa que o vermelho é reservado.
 */
const ALCANCA_DE_FORA = [
  "PortaNoRoteador",
  "FuroDeNat",
  "Ipv6Direto",
  "EnderecoDireto",
];

/**
 * A impressão digital, quebrada em grupos para uma pessoa conferir.
 *
 * Sessenta e quatro caracteres seguidos não se comparam por olho — quem tenta
 * perde o lugar no meio e conclui que bate. Em grupos de oito, a conferência é
 * de oito pedaços curtos, que é a mesma razão de o ADR 0006 pôr a impressão do
 * Server num link em vez de mandar alguém ditá-la.
 */
function agrupar(impressao) {
  return (impressao.match(/.{1,8}/g) ?? [impressao]).join(" ");
}

/** Com que segredo a pessoa chegou, em palavras. */
function comoChegou(pedido) {
  // O convite que entra direto (ADR 0071): quem admitiu foi ele, em nome de
  // quem o criou, e o cartão diz qual.
  if (pedido.segredo === "convite-direto") {
    return pedido.observacao === ""
      ? "Entrou direto com um convite"
      : `Entrou direto com o convite «${pedido.observacao}»`;
  }
  if (pedido.segredo === "convite") {
    return pedido.observacao === ""
      ? "Pediu para entrar com um convite de uso único"
      : `Pediu para entrar com o convite «${pedido.observacao}»`;
  }
  if (pedido.segredo === "senha") return "Pediu para entrar com a senha do servidor";
  return "Pediu para entrar sem convite nem senha (o servidor estava aberto)";
}

/**
 * O cartão de um pedido.
 *
 * O apelido permite localizar o pedido, mas continua sendo uma afirmação
 * («diz chamar-se»). A impressão digital completa está no bloco de conferência
 * e na confirmação da admissão; nunca é substituída pelo nome como identidade.
 */
function cartao(pedido, botoes, veredito = null) {
  const linha = elemento("li", "portaria-cartao");

  const impressao = elemento("p", "portaria-impressao", agrupar(pedido.impressao));
  impressao.title = pedido.impressao;

  // **Um apelido vazio não vira aspas vazias** — U14.
  //
  // «Portaria lista uma identidade admitida como hash e "diz chamar-se «»".»
  // Quem bate sem escolher apelido produzia `«»`, e duas aspas coladas não são
  // um nome: são o produto anunciando uma ausência como se fosse um dado.
  //
  // A distinção do ADR 0030 continua valendo — a impressão digital
  // é o que se confere, e o apelido é afirmação de quem bateu —, e por isso a
  // ausência dele é dita e não escondida.
  const escolhido = String(pedido.apelido ?? "").trim();
  const apelido = elemento("p", "portaria-apelido");
  if (escolhido) {
    apelido.append(
      elemento("span", "portaria-diz", "Diz chamar-se"),
      elemento("span", "portaria-nome", `«${escolhido}»`),
    );
  } else {
    apelido.append(
      elemento("span", "portaria-diz", "Nome:"),
      elemento("span", "portaria-nome ausente", "sem nome"),
    );
  }

  const contexto = elemento("p", "portaria-contexto", comoChegou(pedido));
  const batida = elemento(
    "p",
    "portaria-quando",
    pedido.batidas > 1
      ? `Pediu ${quando(pedido.bateu_em)} · ${pedido.batidas} pedidos`
      : `Pediu ${quando(pedido.bateu_em)}`,
  );

  const acoes = elemento("div", "portaria-acoes");
  acoes.append(...botoes);
  const identidade = elemento("details", "portaria-identidade");
  identidade.append(
    elemento("summary", "", "Conferir código de segurança"),
    impressao,
    elemento(
      "p",
      "portaria-identidade-nota",
      "Qualquer um pode usar esse nome. O código de segurança, não. Antes de aprovar, confirme o código com a pessoa por mensagem ou chamada.",
    ),
  );

  // O desenho: uma inicial, o texto (nome, de onde veio e quando) e os botões
  // na mesma linha; a conferência da impressão abaixo. A inicial é decoração
  // (`aria-hidden`): o nome já está escrito ao lado.
  const inicial = elemento("span", "portaria-avatar", (escolhido[0] ?? "?").toLocaleUpperCase("pt-BR"));
  inicial.setAttribute("aria-hidden", "true");
  const texto = elemento("div", "portaria-texto");
  texto.append(apelido);
  if (veredito) apelido.append(veredito);
  const meta = elemento("div", "portaria-meta");
  meta.append(contexto, batida);
  texto.append(meta);
  const topo = elemento("div", "portaria-topo");
  topo.append(inicial, texto, acoes);
  linha.append(topo, identidade);
  return linha;
}

/** Um botão desta camada. */
function botao(rotulo, aoApertar) {
  const alvo = elemento("button", "botao-fantasma", rotulo);
  alvo.type = "button";
  alvo.addEventListener("click", aoApertar);
  return alvo;
}

// ------------------------------------------------------------------ desenhar

/**
 * Lê o estado da porta e a fila, e redesenha tudo.
 *
 * Sob demanda, e não no tique de `atualizar()`. Duas razões, e a segunda é a
 * que importa: uma fila que se reconstrói duas vezes por segundo troca o botão
 * debaixo do dedo de quem ia apertar ADMITIR, e tira do documento o elemento
 * para onde a caixa de confirmação devolveria o foco — que é o defeito que
 * `opening_the_moderation_carries_the_keyboard_and_closing_gives_it_back`
 * descreve por inteiro.
 */
async function desenharPortaria() {
  const erro = $("portaria-erro");
  erro.hidden = true;

  let estado;
  let pedidos;
  let convites;
  try {
    estado = await invoke("estado_da_porta");
    pedidos = await invoke("pedidos_da_portaria");
    // Sem hospedar não há convite de que falar, e o comando recusaria.
    convites = estado.hospedando ? await invoke("convites_do_server") : [];
  } catch (falha) {
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
    return;
  }

  desenharCamadas(estado);
  desenharAlarme(estado);
  portariaAberta = hospedagemDaPorta(estado);
  // De qual servidor é esta porta, escrito: com a vista noutro servidor, ou
  // na entrada, a camada não pode deixar dúvida de que hospedagem ela decide.
  const qual = $("portaria-qual-servidor");
  const nomeDaPorta = portariaAberta.nome ?? meuServidorNoAr?.nome ?? null;
  // Como a caixa do protótipo (`Admin.tsx`, painel `requests`): «Pedidos para
  // entrar» no título e o nome do servidor embaixo, no lugar do rótulo de cima.
  $("portaria-titulo").textContent = estado.hospedando ? "Pedidos para entrar" : "Quem pode entrar neste servidor";
  if (qual) {
    qual.textContent = estado.hospedando
      ? `Pedidos para entrar em ${portariaAberta.nome ?? meuServidorNoAr?.nome ?? "seu servidor"} · neste computador`
      : "Nenhum servidor ligado neste computador.";
  }
  desenharFila(pedidos, estado);
  desenharConvites(convites ?? [], estado);
}

/** A hospedagem da porta que a camada mostra, e que os atos carregam. */
let portariaAberta = { servidor: null, geracao: 0, nome: null };

/**
 * Confere, logo antes de um ato, que a hospedagem ainda é a mesma da camada
 * aberta: parar A e subir B durante o diálogo não aplica a decisão a B, nem
 * com a mesma impressão.
 */
async function aindaEAMesmaHospedagem(hospedagem) {
  const agora = hospedagemDaPorta(await invoke("estado_da_porta"));
  return agora.servidor === hospedagem.servidor && agora.geracao === hospedagem.geracao;
}

/** As três camadas, cada uma com o estado escrito. */
function desenharCamadas(estado) {
  $("portaria-estado-senha").textContent = estado.tem_senha
    ? "Definida"
    : "Sem senha";
  // A senha posta ou tirada aqui muda o aviso junto do link.
  mostrarOAvisoDaSenha(Boolean(estado.tem_senha));
  $("portaria-estado-convites").textContent = estado.aceita_convites
    ? "Há convites ativos"
    : "Nenhum convite ativo";

  const ligada = estado.portaria_ligada;
  $("portaria-estado-portaria").textContent = ligada
    ? "Ativada: quem entra pela primeira vez precisa da sua aprovação"
    : "Desativada: quem tem convite ou senha entra direto";

  const interruptor = $("portaria-ligar");
  interruptor.textContent = ligada ? "Desativar" : "Ativar";
  interruptor.setAttribute("aria-pressed", String(ligada));

  // O rótulo do botão que abre esta camada carrega o estado, porque é a única
  // coisa visível quando ela está fechada.
  $("portaria-abrir").textContent = rotuloDaPorta(estado);
  // O mesmo estado no cabeçalho da camada, como o chip do desenho. Laranja
  // quando alguém bate; sem dado nenhum (não hospeda), o chip some.
  const chip = $("portaria-chip");
  chip.hidden = !estado.hospedando;
  chip.textContent = rotuloDaPorta(estado);
  chip.dataset.batendo = String(estado.pendentes > 0);
  // O nome do servidor, embaixo do título, como o subtítulo do protótipo.
  $("portaria-eyebrow").textContent = estado.hospedando
    ? (hospedagemDaPorta(estado).nome ?? meuServidorNoAr?.nome ?? "Neste computador")
    : "Nenhum servidor ligado neste computador";
}

/**
 * O número de quem espera, no «Pedidos para entrar» do menu do nome do servidor
 * (o `<b>` laranja do protótipo, `ServerMenu.tsx`). Só o número: o nome
 * acessível do item ganha a frase inteira, porque «Pedidos para entrar 2» não
 * diz nada a quem ouve.
 */
function contarNoMenuDoServidor(estado) {
  const contador = $("menu-servidor-pedidos-contador");
  if (!contador) return;
  const n = estado?.hospedando ? Number(estado.pendentes) || 0 : 0;
  porOEscondido(contador, n === 0);
  porOTexto(contador, n > 0 ? String(n) : "");
  const item = $("menu-servidor-pedidos");
  const rotulo = n > 0 ? `${FRASES_DO_MENU_DO_SERVIDOR.pedidos}: ${rotuloDaPorta(estado)}` : null;
  if (rotulo) item.setAttribute("aria-label", rotulo);
  else item.removeAttribute("aria-label");
}

/** O que o botão de abrir esta camada diz sobre a porta. */
function rotuloDaPorta(estado) {
  if (!estado.hospedando) return "Entrada";
  if (estado.pendentes > 0) return estado.pendentes === 1 ? "1 pedido para entrar" : `${estado.pendentes} pedidos para entrar`;
  if (estado.aberto && !estado.portaria_ligada) return "Entrada livre";
  return "Entrada protegida";
}

/**
 * A banda de alerta, e o único vermelho desta camada.
 *
 * As duas condições juntas, e não uma: aberto na rede de casa é o padrão do ADR
 * 0021, defendido lá com um argumento que continua de pé. Alarmar nesse caso
 * gastaria o vermelho que existe para o outro — e um alarme que dispara no caso
 * normal é um alarme que se aprende a ignorar, que é o que o ADR 0003 diz sobre
 * o aviso de troca de chave.
 */
function desenharAlarme(estado) {
  const alarme = $("portaria-alarme");
  const escancarada = estado.aberto && !estado.portaria_ligada;
  const deFora = ALCANCA_DE_FORA.includes(estado.alcance);

  if (!escancarada || !deFora) {
    alarme.hidden = true;
    return;
  }
  alarme.hidden = false;
  alarme.textContent =
    "Qualquer pessoa com o endereço pode entrar neste servidor, mesmo de fora da sua rede.\n" +
    "Quem entra ganha um perfil nele. " +
    "Para controlar quem entra, ative a aprovação de entrada, crie uma senha, ou as duas.";
}

/**
 * A fila está na frente de quem usa: a camada aberta, desenhada com tamanho, e
 * nada que a esconda acima dela (uma tela oculta, ou `display: none`).
 */
function filaAVista() {
  const camada = $("portaria");
  if (camada.hidden || camada.closest("[hidden]")) return false;
  const caixa = camada.getBoundingClientRect();
  return caixa.width > 0 && caixa.height > 0 && getComputedStyle(camada).visibility !== "hidden";
}

/** A fila e o histórico. */
function desenharFila(pedidos, estado) {
  const esperando = pedidos.filter((pedido) => pedido.decidido_em === null);
  const decididos = pedidos.filter((pedido) => pedido.decidido_em !== null);
  const hospedagem = hospedagemDaPorta(estado);

  $("portaria-fila-vazia").hidden = esperando.length > 0;
  $("portaria-decididos-vazio").hidden = decididos.length > 0;

  // Ver a fila já é ter sido avisado. Sem isto a faixa voltaria no instante em
  // que esta camada fechasse, sobre exatamente a gente que acabou de ser lida —
  // e um aviso que reaparece sozinho depois de atendido é o que ensina a
  // dispensá-lo sem ler.
  //
  // **Só se a fila está à vista de verdade** (diagnóstico do H, b6): desenhar a
  // fila numa camada escondida, ou de tamanho zero dentro de uma tela oculta,
  // calava quem ninguém viu. A pergunta é ao desenho, e não ao atributo.
  if (filaAVista()) calarBatidas(chavesDosEsperando(estado, pedidos));

  repovoar(
    $("portaria-fila"),
    esperando.map((pedido) =>
      // RECUSAR antes de ADMITIR, na ordem de leitura e de Tab: o desenho põe o
      // verbo que decide à direita, e a ordem visual e a do teclado são a mesma.
      cartao(pedido, [
        botao("Recusar", () => perguntarEDecidir(pedido, false, hospedagem)),
        botao("Aprovar", () => perguntarEDecidir(pedido, true, hospedagem)),
      ]),
    ),
  );

  repovoar(
    $("portaria-decididos"),
    decididos.map((pedido) => {
      return cartao(
        pedido,
        [botao("Desfazer", () => perguntarERevogar(pedido, hospedagem))],
        elemento(
          "span",
          pedido.admitido ? "portaria-veredito portaria-veredito-sim" : "portaria-veredito",
          pedido.admitido ? "Aprovado" : "Recusado",
        ),
      );
    }),
  );
}

// ----------------------------------------------------------------- convites

/**
 * Os convites, cada um com o que quem hospeda precisa para decidir se ele
 * ainda deve valer (ADR 0071): para quem é, o tipo, os usos, o prazo, **quem
 * entrou com ele** e o REVOGAR.
 *
 * Quem entrou vem com o apelido e o começo da impressão digital: o apelido é
 * o que a pessoa pediu, e não identidade (ADR 0030), e a impressão curta é o
 * que deixa reconhecer na lista de JÁ DECIDIDOS quem é quem.
 */
function desenharConvites(convites, estado) {
  const hospedagem = hospedagemDaPorta(estado);
  $("portaria-convites-vazio").hidden = convites.length > 0;
  const valendo = convites.filter((convite) => convite.estado === "valendo").length;
  $("portaria-estado-convites").textContent = FRASES_DO_CONVITE.camada(valendo);
  repovoar(
    $("portaria-convites"),
    convites.map((convite) => cartaoDoConvite(convite, hospedagem)),
  );
}

/** O cartão de um convite. */
function cartaoDoConvite(convite, hospedagem) {
  const linha = elemento("li", "portaria-cartao portaria-convite");
  linha.dataset.estado = convite.estado;

  const titulo = elemento("p", "portaria-apelido");
  const observacao = String(convite.observacao ?? "").trim();
  const vale = convite.estado === "valendo";
  titulo.append(
    observacao
      ? elemento("span", "portaria-nome", `«${observacao}»`)
      : elemento("span", "portaria-nome ausente", FRASES_DO_CONVITE.semObservacao),
    elemento(
      "span",
      vale ? "portaria-veredito portaria-veredito-sim" : "portaria-veredito",
      FRASES_DO_CONVITE.estados[convite.estado] ?? convite.estado,
    ),
  );

  const [dia, hora] = convite.expira_em === null ? [] : diaEHora(convite.expira_em);
  const prazo =
    convite.revogado_em !== null
      ? FRASES_DO_CONVITE.revogadoEm(diaEHora(convite.revogado_em).join(" "))
      : convite.expira_em === null
        ? FRASES_DO_CONVITE.semPrazo
        : convite.estado === "vencido"
          ? FRASES_DO_CONVITE.venceu(`${dia} ${hora}`)
          : FRASES_DO_CONVITE.valeAte(`${dia} ${hora}`);
  const meta = elemento("div", "portaria-meta");
  meta.append(
    elemento("p", "portaria-contexto", FRASES_DO_CONVITE.tipo(convite.entra_direto)),
    elemento(
      "p",
      "portaria-quando",
      `${FRASES_DO_CONVITE.usos(convite.usos_gastos, convite.usos_maximos)} · ${prazo}`,
    ),
  );

  const quem = elemento("div", "portaria-quem-entrou");
  if (convite.quem_entrou.length === 0) {
    quem.append(elemento("p", "portaria-quem-nota", FRASES_DO_CONVITE.ninguemEntrou));
  } else {
    const lista = elemento("ul", "portaria-quem-lista");
    for (const pessoa of convite.quem_entrou) {
      const item = elemento("li", "portaria-quem");
      const apelido = String(pessoa.apelido ?? "").trim();
      const curta = elemento("span", "portaria-quem-impressao", agrupar(pessoa.impressao.slice(0, 16)));
      curta.title = pessoa.impressao;
      item.append(
        elemento("span", apelido ? "portaria-quem-nome" : "portaria-quem-nome ausente", apelido || FRASES_DO_CONVITE.semApelido),
        curta,
      );
      lista.append(item);
    }
    quem.append(elemento("p", "portaria-quem-nota", FRASES_DO_CONVITE.quemEntrou), lista);
  }

  const acoes = elemento("div", "portaria-acoes");
  if (vale) {
    acoes.append(
      botao(FRASES_DO_CONVITE.copiar, () => copiarOConvite(convite.link)),
      botao(FRASES_DO_CONVITE.revogar, () => perguntarERevogarOConvite(convite, hospedagem)),
    );
  }

  const texto = elemento("div", "portaria-texto");
  texto.append(titulo, meta);
  const topo = elemento("div", "portaria-topo");
  topo.append(texto, acoes);
  linha.append(topo);
  // **O link à vista** (pedido do dono de 04/12, «não mostra os links»): o
  // COPIAR sozinho não deixava ver o que ia ser mandado. Só no que vale: o
  // link de um convite desativado, vencido ou esgotado não abre mais nada.
  if (vale) linha.append(campoDoLinkDoConvite(convite.link, FRASES_DO_CONVITE.linkDe(observacao)));
  linha.append(quem);
  return linha;
}

/** O link de um convite, num campo só de leitura que se seleciona inteiro ao clicar. */
function campoDoLinkDoConvite(link, rotulo) {
  const campo = elemento("input", "convite-link portaria-convite-link");
  campo.readOnly = true;
  campo.spellcheck = false;
  campo.value = link;
  campo.setAttribute("aria-label", rotulo);
  campo.addEventListener("focus", () => campo.select());
  return campo;
}

/**
 * **O convite que acabou de nascer, logo abaixo do CRIAR CONVITE**, com o
 * COPIAR. Antes o link ia só para o campo «Convite» de A PORTA, noutra tela,
 * e a portaria dizia «o link no campo Convite agora leva este convite» sem
 * mostrá-lo: o dono criava e não achava o link (04/12).
 */
function mostrarOConviteCriado(link, observacao) {
  let bloco = $("portaria-convite-criado");
  if (!bloco) {
    bloco = elemento("div", "porta-linha porta-linha-rotulada portaria-convite-criado");
    bloco.id = "portaria-convite-criado";
    const campo = campoDoLinkDoConvite("", FRASES_DO_CONVITE.linkCriado);
    campo.id = "portaria-convite-criado-link";
    const copiar = botao(FRASES_DO_CONVITE.copiar, () => copiarOConvite(campo.value));
    copiar.id = "portaria-convite-criado-copiar";
    bloco.append(elemento("span", "rotulo", FRASES_DO_CONVITE.linkCriado), campo, copiar);
    $("portaria-convite-nota").after(bloco);
  }
  const campo = $("portaria-convite-criado-link");
  campo.value = link;
  campo.setAttribute("aria-label", FRASES_DO_CONVITE.linkDe(observacao));
  bloco.hidden = false;
}

/** Copia o link de um convite da lista, pelo mesmo caminho dos campos. */
async function copiarOConvite(link) {
  const campo = document.createElement("textarea");
  campo.value = link;
  campo.setAttribute("readonly", "");
  campo.className = "portaria-copiar-oculto";
  document.body.append(campo);
  const aviso = { textContent: "" };
  try {
    await copiarLink(campo, aviso);
  } finally {
    campo.remove();
  }
  if (aviso.textContent === "copiado") {
    anunciar(FRASES_DO_CONVITE.copiado);
    return;
  }
  // Sem área de transferência, o link vai para o campo CONVITE, de onde se
  // copia pelo teclado — e a frase diz qual tecla.
  guardarOLinkDaPorta(link);
  anunciar(FRASES_DO_CONVITE.naoCopiou(aviso.textContent));
}

/**
 * Revogar um convite passa pela caixa, ao contrário de gerar: fecha a porta,
 * mas **não volta atrás**, e um link revogado por engano é um link que tem de
 * ser mandado de novo a todo mundo que ainda não entrou. A frase diz também
 * que ninguém sai de dentro por isto.
 */
function perguntarERevogarOConvite(convite, hospedagem = portariaAberta) {
  abrirConfirmacao(
    FRASES_DO_CONVITE.tituloRevogar,
    FRASES_DO_CONVITE.consequenciaRevogar(String(convite.observacao ?? "").trim()),
    FRASES_DO_CONVITE.revogar,
    // Da hospedagem em que o diálogo abriu, como o REVOGAR de uma decisão.
    () => atoDaPortaria(async () => {
      if (!(await aindaEAMesmaHospedagem(hospedagem))) throw { HospedagemNaoConfere: { agora: null } };
      await invoke("revogar_convite_do_server", { token: convite.token, hospedagem: hospedagemDoAto(hospedagem) });
    }),
  );
}

/**
 * Os termos que a tela escolheu para o próximo convite, ou `null` se o número
 * de usos digitado não serve. A grafia é a do `TermosNaTela`, no Rust.
 */
function termosDoConvite() {
  const escolhido = $("portaria-convite-usos").value;
  const usos = escolhido === "outro" ? Number($("portaria-convite-usos-outro").value) : Number(escolhido);
  if (!Number.isInteger(usos) || usos < 1) return null;
  const prazo = $("portaria-convite-prazo").value;
  return {
    usos,
    prazo_dias: prazo === "sem" ? null : Number(prazo),
    entra_direto: $("portaria-convite-tipo").value === "direto",
  };
}

/** A nota do tipo escolhido, e o campo do «outro» número de usos. */
function desenharEscolhasDoConvite() {
  const tipo = $("portaria-convite-tipo").value === "direto" ? "direto" : "porteiro";
  $("portaria-convite-nota").textContent = FRASES_DO_CONVITE.notaDoTipo[tipo];
  const outro = $("portaria-convite-usos").value === "outro";
  $("portaria-convite-usos-outro").hidden = !outro;
}

// --------------------------------------------------------------------- atos

/**
 * Admitir ou recusar, com a consequência escrita antes.
 *
 * Os dois passam pela caixa, e admitir também. Não é simetria decorativa: uma
 * admissão vale para sempre e não pergunta de novo — é a promessa inteira do
 * TOFU —, então é tão permanente quanto a recusa e merece a mesma frase.
 *
 * A caixa é a de `camada-moderar.js`, e é uma só de propósito. Uma segunda
 * forma de confirmar seria uma segunda chance de alguém escrever «tem certeza?»,
 * que é a confirmação que não informa nada.
 */
function perguntarEDecidir(pedido, admitir, hospedagem = portariaAberta) {
  const nome = `«${pedido.apelido}»`;
  const consequencia = admitir
    ? `Quem usa o nome ${nome} vai poder entrar neste servidor sempre, sem pedir de novo, ` +
      `até você desfazer a aprovação.\n` +
      `Qualquer um pode usar esse nome; o código de segurança, não. Ele é este: ` +
      `${agrupar(pedido.impressao)}\n` +
      `Confirme o código com a pessoa por mensagem ou chamada antes, porque depois disto ninguém pergunta de novo.`
    : `Quem usa o nome ${nome} não vai entrar e vai ver que o dono do servidor recusou.\n` +
      `Isso não é banimento: você pode mudar de ideia aqui, e a pessoa pode pedir de novo. ` +
      `Quem já está no servidor continua.`;

  abrirConfirmacao(
    admitir ? `Aprovar ${nome}?` : `Recusar ${nome}?`,
    consequencia,
    admitir ? "Aprovar" : "Recusar",
    // **A decisão é do servidor em que o diálogo abriu** (achado do Codex,
    // E7): duas conferências. A da janela, logo antes, para não pedir nada
    // à toa; e a do Rust, que é o portão — a hospedagem vai junto, e outra
    // de pé recusa com `HospedagemNaoConfere`, dita aqui.
    () => atoDaPortaria(async () => {
      if (!(await aindaEAMesmaHospedagem(hospedagem))) throw { HospedagemNaoConfere: { agora: null } };
      await invoke("decidir_pedido", { impressao: pedido.impressao, admitir, hospedagem: hospedagemDoAto(hospedagem) });
    }),
  );
}

/**
 * Revogar, dizendo as duas coisas que a palavra não diz sozinha.
 *
 * Que não derruba quem está dentro, e que não é banir. Sem as duas, a frase
 * descreve um ato mais violento do que este é — e a caixa de moderação existe
 * justamente para a pessoa saber qual dos atos vai acontecer.
 */
function perguntarERevogar(pedido, hospedagem = portariaAberta) {
  abrirConfirmacao(
    "Desfazer a decisão?",
    `Na próxima vez que «${pedido.apelido}» pedir para entrar, você vai ser perguntado de novo.\n` +
      `Quem já está no servidor continua. Isso não é banir: para impedir de vez, ` +
      `use Banir, em Moderação.\n` +
      agrupar(pedido.impressao),
    "Desfazer",
    // Da hospedagem em que o diálogo abriu, como o ADMITIR e o RECUSAR.
    () => atoDaPortaria(async () => {
      if (!(await aindaEAMesmaHospedagem(hospedagem))) throw { HospedagemNaoConfere: { agora: null } };
      await invoke("revogar_admissao", { impressao: pedido.impressao, hospedagem: hospedagemDoAto(hospedagem) });
    }),
  );
}

/**
 * Tirar a senha escancara a porta, e por isso passa pela caixa.
 *
 * Pôr uma senha, gerar convite e ligar a portaria não passam: os três **fecham**
 * a porta, e obrigar uma confirmação para fechar é ensinar a apertar duas vezes
 * pelo ato que não machuca ninguém.
 */
function perguntarETirarSenha(estado) {
  const sobra = estado.portaria_ligada
    ? "A aprovação de entrada continua ativada: quem entra pela primeira vez ainda precisa da sua aprovação."
    : "Sem senha e sem aprovação, qualquer pessoa com o endereço entra.";
  abrirConfirmacao(
    "Remover a senha?",
    `Ninguém mais vai precisar da senha para entrar ou pedir para entrar.\n${sobra}`,
    "Remover",
    async () => {
      await invoke("definir_senha_do_server", { senha: null });
      await desenharPortaria();
    },
  );
}

/**
 * Desligar a portaria também escancara, e também passa pela caixa.
 *
 * As decisões já tomadas não somem — desligar é «pare de perguntar», não
 * «esqueça o que eu decidi» —, e a frase diz isso porque a palavra não diz.
 */
function perguntarEDesligar(estado) {
  const sobra = estado.tem_senha
    ? "A senha continua valendo: quem não tiver a senha não entra."
    : "Sem senha e sem aprovação, qualquer pessoa com o endereço entra e ganha um perfil no servidor.";
  abrirConfirmacao(
    "Desativar a aprovação de entrada?",
    `Quem entra pela primeira vez não vai mais precisar da sua aprovação.\n${sobra}\n` +
      `Suas decisões ficam guardadas e voltam a valer se você ativar de novo.`,
    "Desativar",
    async () => {
      await invoke("ligar_portaria", { ligada: false });
      await desenharPortaria();
    },
  );
}

/** Roda um pedido que fecha a porta, e redesenha. Falha vira frase. */
async function fechando(acao) {
  const erro = $("portaria-erro");
  erro.hidden = true;
  try {
    await acao();
  } catch (falha) {
    erro.hidden = false;
    erro.textContent = fraseDeErro(falha);
    return;
  }
  await desenharPortaria();
}

// ------------------------------------------------------------ abrir e fechar

/**
 * Abre a camada, com o teclado dentro dela.
 *
 * WCAG 2.4.3, a mesma regra por que `abrirTela` existe: um diálogo que aparece
 * sem tomar o foco deixa quem navega por teclado apertando coisas que já não
 * estão na frente, e a um leitor de tela não aconteceu nada.
 */
async function abrirPortaria() {
  // **A camada é da janela, e não da sessão** (E7 da 0.17). Ela nascia na
  // marcação dentro de `#tela-sessao`, e a faixa VER QUEM É a abre de qualquer
  // tela: da entrada, ou com a vista noutro servidor, ela abria escondida com a
  // sessão (medido em `portaria-por-identidade.cjs` e no diagnóstico do H). A
  // marcação agora fica fora das telas; esta linha guarda o caso de uma casca
  // que a mova de volta. Ela é `position: fixed`, e o desenho não muda.
  if ($("portaria").parentElement !== document.body) document.body.append($("portaria"));
  focoAntesDaPortaria = document.activeElement;
  $("portaria").hidden = false;
  $("portaria").focus();
  anunciar("Entrada do servidor: pedidos para entrar e as regras de entrada.");
  await desenharPortaria();
}

/**
 * Fecha, devolvendo o teclado a quem abriu.
 *
 * `focavel` antes de `focus()`: o botão que abriu vive na linha do convite, que
 * pode ter sido escondida enquanto a camada estava aberta — e `focus()` num nó
 * fora do documento não faz nada e não reporta nada, que é o defeito original
 * reintroduzido por dentro.
 */
function fecharPortaria() {
  $("portaria").hidden = true;
  if (focavel(focoAntesDaPortaria)) {
    focoAntesDaPortaria.focus();
  } else {
    // `devolverFocoDaFaixa` e não `$("portaria-abrir").focus()` direto: a camada
    // passou a ser aberta também pela faixa de quem está batendo, que aparece
    // sobre qualquer tela — e quem hospeda de dentro de uma jaula tem o botão da
    // porta escondido junto com a sessão. `focus()` nele não faria nada e não
    // reportaria nada, que é o defeito original de volta.
    devolverFocoDaFaixa();
  }
  focoAntesDaPortaria = null;
}

// ------------------------------------------------------------------ ouvintes

/**
 * Uma leitura da porta, e as duas coisas que ela move.
 *
 * A resposta forte à pergunta «e se ninguém estiver olhando?» é do servidor: o
 * pedido é uma linha em SQLite e sobrevive à janela minimizada, ao app fechado e
 * à máquina reiniciada, então nada se perde por ninguém olhar. Estas duas são as
 * respostas baratas, e são complementares.
 *
 * O **rótulo do botão** carrega o estado da porta e o número de quem espera —
 * é o que se lê sem procurar, para quem está olhando a sessão. A **faixa**
 * chama, e chama de qualquer tela: ver `avisarQueBatem` logo abaixo, e o motivo
 * de ela existir apesar do rótulo.
 *
 * Cinco segundos, e não o quarto de segundo de `atualizar()`: ninguém bate à
 * porta quatro vezes por segundo, e uma consulta ao banco do servidor por quadro
 * seria pagar caro por um número que muda uma vez por dia. Quando não se está
 * hospedando, `estado_da_porta` responde `hospedando: false` na hora, o rótulo
 * volta a ser a palavra sem estado e a faixa some.
 *
 * O toque no ombro com a **janela fora da frente** — a notificação do sistema,
 * que era o que sobrava da pendência 23, item 1 — sai daqui também: a mesma
 * leitura que acende a faixa entrega as chaves de quem espera a
 * `notificacaoDoSistema.notarPorta`, e a regra de lá decide (só com a
 * preferência ligada, só com a janela fora da frente, uma vez por batida).
 */
async function atualizarPorta() {
  try {
    const estado = await invoke("estado_da_porta");
    $("portaria-abrir").textContent = rotuloDaPorta(estado);
    // O número do menu do servidor; pela global, porque quem testa este laço
    // sozinho (`tests/frontend.rs`) o roda sem o resto da camada.
    globalThis.contarNoMenuDoServidor?.(estado);
    // Na entrada, o estado da hospedagem acompanha a porta: um servidor que
    // subiu ou caiu sem a entrada mudar de tela aparece em até cinco segundos
    // (`camada-hospedagem.js`).
    if (!$("tela-boot").hidden && estado.hospedando !== Boolean(meuServidorNoAr)) {
      desenharMeuServidor().catch((falha) => console.warn("o meu servidor:", falha));
    }
    if (!estado.hospedando || !(estado.pendentes > 0)) {
      avisarQueBatem([]);
      return;
    }
    // **Quem bate, e não quantos** (achado do Codex, E7): a faixa lembra cada
    // pedido pela identidade dele — o servidor hospedado, a geração da
    // hospedagem, a impressão e o instante da batida —, e não por um número.
    const pedidos = await invoke("pedidos_da_portaria");
    const esperando = chavesDosEsperando(estado, pedidos);
    avisarQueBatem(esperando);
    // Depois da faixa, e com as mesmas chaves: o que a janela avisa por dentro
    // conta como dito, e uma batida não vira notificação duas vezes.
    globalThis.notificacaoDoSistema?.notarPorta(esperando, hospedagemDaPorta(estado).nome);
  } catch (falha) {
    console.warn("estado_da_porta:", falha);
  }
}

/**
 * A hospedagem de um estado da porta: o servidor guardado e a geração dela
 * (sobe a cada vez que um servidor sobe nesta janela). Pedido ao
 * hosting-lifecycle (`pedidos.md`); sem ele, o nome e zero, e a identidade
 * fica na impressão e no instante da batida.
 */
function hospedagemDaPorta(estado) {
  const h = estado?.hospedagem ?? null;
  // Sem a geração do Rust, a desta janela: ela sobe a cada HOSPEDAR que deu
  // certo e a cada PARAR (`tela-boot.js`, `camada-hospedagem.js`), que é como
  // «parar A e subir B» deixa de parecer a mesma porta.
  return {
    servidor: h?.servidor ?? null,
    geracao: h?.geracao ?? geracaoDaHospedagemNaJanela,
    nome: h?.nome ?? null,
    // A geração é do Rust (e então vai nos atos), ou só desta janela.
    doRust: Boolean(h),
  };
}

/**
 * **A hospedagem que vai junto do ato** (`decidir_pedido`, `revogar_admissao`):
 * a do `estado_da_porta` em que o diálogo abriu, e o Rust recusa com
 * `HospedagemNaoConfere` se outra estiver de pé. Só a que veio do Rust: a
 * geração desta janela é outra conta, e mandá-la recusaria todo ato.
 */
function hospedagemDoAto(hospedagem) {
  return hospedagem?.doRust ? { servidor: hospedagem.servidor, geracao: hospedagem.geracao } : null;
}

/** Faz um ato da portaria; a hospedagem que mudou é dita, e a fila relida. */
async function atoDaPortaria(fazer) {
  let falhou = null;
  try {
    await fazer();
  } catch (falha) {
    falhou = falha;
  }
  // O redesenho apaga o erro anterior; o deste ato é escrito depois dele.
  await desenharPortaria();
  if (falhou !== null) {
    const erro = $("portaria-erro");
    erro.hidden = false;
    erro.textContent = fraseDeErro(falhou);
  }
}

/** Quantas vezes esta janela subiu ou derrubou um servidor (ver acima). */
let geracaoDaHospedagemNaJanela = 0;

/** Uma hospedagem começou ou acabou nesta janela. */
function hospedagemMudou() {
  geracaoDaHospedagemNaJanela += 1;
}

/** A identidade de um pedido esperando, para a faixa e para o DEPOIS. */
function chaveDoPedido(hospedagem, pedido) {
  return [hospedagem.servidor ?? "?", hospedagem.geracao, pedido.impressao, pedido.bateu_em ?? 0].join("#");
}

/** As chaves dos pedidos que ainda esperam decisão. */
function chavesDosEsperando(estado, pedidos) {
  const hospedagem = hospedagemDaPorta(estado);
  return (pedidos ?? []).filter((pedido) => pedido.decidido_em == null).map((pedido) => chaveDoPedido(hospedagem, pedido));
}

// -------------------------------------------------- a faixa de quem está batendo
//
// A pendência 23, item 1, na metade que não precisa de dependência nova: o
// pedido durava e nada *chamava*. O chip acima já contava — e ele mora dentro
// de `#tela-sessao`, então some inteiro quando quem hospeda entra numa jaula ou
// abre o Terminal servidor, que é justo a hora em que ninguém está olhando para
// ele. A faixa fica fora das telas e sobrevive a todas.
//
// O que ela **não** faz está escrito ao lado da marcação e vale repetir aqui,
// porque é a parte que um conserto distraído desfaz: ela nunca chama `focus()`.
// Quem hospeda pode estar falando numa jaula, e o push-to-talk depende de o
// foco não estar num campo de texto. Um aviso que interrompe uma conversa é
// pior que o silêncio que havia antes dele.

/**
 * **Os pedidos calados, pela identidade de cada um** (achado do Codex, E7).
 *
 * Eram dois números: a faixa aparecia quando os pendentes passavam do número
 * calado. Trocar de servidor entre duas leituras, com um pedido em cada,
 * deixava o pedido de B calado pelo DEPOIS dado em A; e no mesmo servidor, um
 * pedido decidido e outro novo mantinham a conta e calavam o novo. Agora o
 * DEPOIS e a leitura da fila calam **estes** pedidos — a chave de cada um tem
 * o servidor, a geração da hospedagem, a impressão e o instante —, e um pedido
 * que não está aqui é sempre novo.
 */
const batidasCaladas = new Set();

/** As chaves lidas por último, que é o que DEPOIS precisa saber para calar. */
let batidasAgora = [];

/** Um número vira chaves sem identidade (o que bancadas antigas passam). */
function chavesDe(pendentes) {
  if (Array.isArray(pendentes)) return pendentes;
  return Array.from({ length: Number(pendentes) || 0 }, (_, i) => `numero#${i}`);
}

/**
 * **A altura da faixa, para os avisos de MOD subirem acima dela** (0.19). A
 * faixa é do núcleo e mora embaixo, ao centro; os avisos de MOD moram embaixo,
 * à direita (`.avisos-de-mod`, z 70). Com a pele da 0.19 a faixa ficou larga o
 * bastante para entrar na coluna deles, e um aviso cobria o DEPOIS
 * (`bancada/nucleo.cjs`). Os avisos sobem enquanto ela está acesa
 * (`mods-superficies.css`), por esta altura medida, e não por um número: a
 * faixa quebra em duas linhas numa janela estreita.
 */
function medirAFaixaDaPortaria() {
  const faixa = $("portaria-batendo");
  const altura = faixa.hidden ? 0 : Math.ceil(faixa.getBoundingClientRect().height);
  document.documentElement.style.setProperty("--portaria-altura", `${altura}px`);
}
if (typeof ResizeObserver === "function") new ResizeObserver(medirAFaixaDaPortaria).observe($("portaria-batendo"));

/**
 * Mostra, esconde e — uma vez por aparição — diz em voz alta que há gente
 * esperando.
 *
 * A frase é dita por `anunciar`, a região viva que a janela já tem, e não por
 * um `aria-live` nesta faixa: duas regiões vivas com a mesma frase são a mesma
 * frase lida duas vezes. Ela sai **uma vez por aparição**, e não a cada leitura
 * de cinco segundos — repetir a mesma notícia doze vezes por minuto é como se
 * ensina alguém a não ouvir a décima terceira.
 */
function avisarQueBatem(pendentes) {
  const chaves = chavesDe(pendentes);
  batidasAgora = chaves;
  const faixa = $("portaria-batendo");
  // A memória só guarda quem ainda espera: o que foi decidido, ou é de uma
  // hospedagem que acabou, sai dela.
  for (const calada of [...batidasCaladas]) if (!chaves.includes(calada)) batidasCaladas.delete(calada);

  if (chaves.length === 0) {
    faixa.hidden = true;
    return;
  }

  const frase =
    chaves.length === 1
      ? "Alguém pediu para entrar no servidor"
      : `${chaves.length} pessoas pediram para entrar`;
  $("portaria-batendo-texto").textContent = frase;

  // Aparece se há UM pedido que ninguém calou, e não se o número subiu.
  const mostrar = chaves.some((chave) => !batidasCaladas.has(chave));
  // Antes de escrever o `hidden`, porque a pergunta é se ela **estava**
  // escondida: é a transição que merece uma frase, não o estado.
  if (mostrar && faixa.hidden) {
    anunciar(`${frase}. Abra a porta do servidor para decidir.`);
    globalThis.alertasSonoros?.tocar("bateu-a-porta");
  }
  faixa.hidden = !mostrar;
  medirAFaixaDaPortaria();
}

/** Cala a faixa para ESTES pedidos, e só para eles. */
function calarBatidas(pendentes) {
  for (const chave of chavesDe(pendentes)) batidasCaladas.add(chave);
  $("portaria-batendo").hidden = true;
}

/**
 * Para onde o teclado vai quando a faixa se fecha debaixo dele.
 *
 * A faixa nunca toma o foco — mas quem aperta DEPOIS está com o foco dentro
 * dela, e esconder o ancestral do elemento focado devolve o foco ao `<body>`.
 * É o mesmo defeito que `abrirTela` existe para consertar, entrando pela porta
 * dos fundos.
 *
 * O botão da porta primeiro, que é o que continua sendo sobre este assunto; e,
 * quando ele não está na frente — quem hospeda numa jaula não vê aquela linha
 * —, a tela que estiver aberta, que carrega `tabindex="-1"` justamente para
 * poder receber o foco nesse caso.
 */
function devolverFocoDaFaixa() {
  const abrir = $("portaria-abrir");
  if (focavel(abrir)) {
    abrir.focus();
    return;
  }
  const tela = document.querySelector(".tela:not([hidden])");
  if (tela) tela.focus();
}

const PORTA_A_CADA_MS = 5000;
setInterval(() => {
  atualizarPorta().catch((falha) => console.warn("porta:", falha));
}, PORTA_A_CADA_MS);

$("portaria-abrir").addEventListener("click", () => {
  if (typeof CASCA === "object" && CASCA.modaisDoServidor) $("portaria-abrir").focus({ preventScroll: true });
  abrirPortaria().catch((falha) => console.warn("portaria:", falha));
});

// Um clique da faixa até a decisão. `abrirPortaria` leva o teclado para dentro
// da camada, e `fecharPortaria` o devolve — inclusive quando o botão que o
// mandou já não está no documento, que é o caso desta faixa.
$("portaria-batendo-ver").addEventListener("click", () => {
  abrirPortaria().catch((falha) => console.warn("portaria:", falha));
});

$("portaria-batendo-depois").addEventListener("click", () => {
  calarBatidas(batidasAgora);
  devolverFocoDaFaixa();
});

$("portaria-fechar").addEventListener("click", fecharPortaria);
fecharAoClicarFora("portaria", fecharPortaria);

$("portaria").addEventListener("keydown", (evento) => {
  if (evento.key === "Escape") {
    evento.preventDefault();
    fecharPortaria();
  }
});

$("portaria-por-senha").addEventListener("click", () => {
  const campo = $("portaria-senha");
  const senha = campo.value;
  if (senha === "") return;
  fechando(async () => {
    await invoke("definir_senha_do_server", { senha });
    campo.value = "";
  });
});

$("portaria-tirar-senha").addEventListener("click", () => {
  invoke("estado_da_porta")
    .then(perguntarETirarSenha)
    .catch((falha) => console.warn("portaria:", falha));
});

$("portaria-gerar").addEventListener("click", () => {
  const observacao = $("portaria-observacao");
  const termos = termosDoConvite();
  if (termos === null) {
    const erro = $("portaria-erro");
    erro.hidden = false;
    erro.textContent = FRASES_DO_CONVITE.usosInvalidos;
    $("portaria-convite-usos-outro").focus();
    return;
  }
  fechando(async () => {
    // O link inteiro aparece logo abaixo do botão, com o COPIAR, e vai
    // também para o campo «Convite» de A PORTA (o mesmo link nos dois, por
    // `guardarOLinkDaPorta`). A lista de CONVITES o mostra com o COPIAR.
    const link = await invoke("criar_convite_do_server", {
      observacao: observacao.value.trim(),
      termos,
    });
    guardarOLinkDaPorta(link);
    mostrarOConviteCriado(link, observacao.value.trim());
    observacao.value = "";
    anunciar(FRASES_DO_CONVITE.gerado(termos.entra_direto));
  });
});

$("portaria-convite-tipo").addEventListener("change", desenharEscolhasDoConvite);
$("portaria-convite-usos").addEventListener("change", () => {
  desenharEscolhasDoConvite();
  if ($("portaria-convite-usos").value === "outro") $("portaria-convite-usos-outro").focus();
});
desenharEscolhasDoConvite();

$("portaria-ligar").addEventListener("click", () => {
  const ligada = $("portaria-ligar").getAttribute("aria-pressed") === "true";
  if (ligada) {
    invoke("estado_da_porta")
      .then(perguntarEDesligar)
      .catch((falha) => console.warn("portaria:", falha));
    return;
  }
  fechando(() => invoke("ligar_portaria", { ligada: true }));
});


// --------------------------------------------------------------- a porta nova
//
// O diálogo que aparece quando a rede sobe, e o painel que guarda o link
// depois. Os dois moram aqui, junto da portaria, porque é ela que sabe o que
// há atrás da porta — e um terceiro arquivo para dois campos e um botão seria
// um lugar a mais para o link ser escrito com outra grafia.

/**
 * Escreve o link da porta **em todos os lugares onde ele aparece**.
 *
 * São três: o campo da tela de entrada, o do diálogo que sobe com a rede, e o
 * do painel `A PORTA` da configuração — que é onde ele mora depois.
 *
 * Uma função e não três atribuições espalhadas, e o motivo apareceu ao
 * escrevê-la: gerar um convite de uso único escrevia **só** no campo da tela
 * de entrada, e o painel da configuração continuava mostrando o link anterior.
 * Dois campos com o mesmo rótulo e conteúdos diferentes é um lugar a mais para
 * alguém copiar o link errado — que é exatamente o risco que o comentário do
 * próprio gerador diz estar evitando.
 *
 * O link não vai para o disco: ele é derivado do servidor que **esta** máquina
 * hospeda agora, e um guardado entre execuções seria o link de um servidor que
 * pode não estar mais no ar, com uma impressão digital que pode ter mudado.
 */
function guardarOLinkDaPorta(link) {
  // O convite completo; o curto, quando vier, toma o lugar dele na linha
  // CONVITE, e ele vai para a reserva (`pintarOsLinksDaPorta`).
  linksDaPorta.convite = link;
  // Os de um convite anterior saem antes dos pedidos: nenhum botão copia um
  // link que não é mais o da porta.
  linksDaPorta.navegador = null;
  linksDaPorta.curto = null;
  pintarOsLinksDaPorta();
  $("secao-porta-item").hidden = false;
  escreverOLinkDoNavegador(link);
  escreverOLinkCurto(link);
  avisarDaSenhaJuntoDoLink();
}

/**
 * **A senha vai à parte, e a tela de copiar o diz** (ADR 0006: a senha nunca
 * viaja no link). Só a portaria avisava, e quem copia o link na hora de mandar
 * não passa por ela: o amigo do relato de 29/11 recebeu o link de um servidor
 * com senha, sem a senha, e não entrou. Nos dois lugares do link, só com senha.
 */
function mostrarOAvisoDaSenha(temSenha) {
  for (const id of ["porta-senha-aviso", "porta-senha-aviso-config"]) {
    const onde = $(id);
    if (!onde) continue;
    onde.textContent = temSenha ? FRASES_DA_PORTA_AO_HOSPEDAR.senhaAParte : "";
    onde.hidden = !temSenha;
  }
}

/** Pergunta ao servidor daqui se ele tem senha, e avisa junto do link. */
async function avisarDaSenhaJuntoDoLink() {
  let estado = null;
  try {
    estado = await invoke("estado_da_porta");
  } catch (falha) {
    console.warn("estado_da_porta, o aviso da senha:", falha);
  }
  mostrarOAvisoDaSenha(Boolean(estado?.tem_senha));
}

/**
 * Os dois lugares do link do navegador, como os do convite: o diálogo que sobe
 * com a rede e o painel `A PORTA` da configuração.
 */
const LUGARES_DO_LINK_DO_NAVEGADOR = Object.freeze([
  Object.freeze({ linha: "porta-navegador", campo: "porta-link-navegador", botao: "porta-copiar-navegador", aviso: "porta-navegador-aviso", nota: "porta-navegador-nota" }),
  Object.freeze({ linha: "porta-navegador-config", campo: "porta-link-navegador-config", botao: "porta-copiar-navegador-config", aviso: "porta-navegador-aviso-config", nota: "porta-navegador-nota-config" }),
]);

/**
 * **O que a porta mostra agora** (ADR 0069, emenda de 30/11/2026): o convite
 * completo, o link completo do navegador e a resposta do `link_curto_do_convite`.
 * Cada um chega por um pedido próprio, e quem decide o que vai em cada linha é
 * [`pintarOsLinksDaPorta`], uma vez, com os três na mão: nenhum pedido que volta
 * escreve por cima do que outro escreveu.
 */
const linksDaPorta = { convite: null, navegador: null, curto: null };

/** Os dois lugares da porta: o diálogo que sobe com a rede e a configuração. */
const LUGARES_DA_PORTA = Object.freeze([
  Object.freeze({
    convite: "porta-link", copiarConvite: "porta-copiar",
    navegador: "porta-navegador", campoDoNavegador: "porta-link-navegador", copiarNavegador: "porta-copiar-navegador",
    codigo: "porta-curto-codigo", nota: "porta-curto-nota",
    reserva: "porta-reserva", notaDaReserva: "porta-reserva-nota",
    linhaDoCompleto: "porta-reserva-convite", linhaDoNavegadorCompleto: "porta-reserva-navegador",
    completo: "porta-link-completo", copiarCompleto: "porta-copiar-completo",
    navegadorCompleto: "porta-link-navegador-completo", copiarNavegadorCompleto: "porta-copiar-navegador-completo",
  }),
  Object.freeze({
    convite: "porta-link-config", copiarConvite: "porta-copiar-config",
    navegador: "porta-navegador-config", campoDoNavegador: "porta-link-navegador-config", copiarNavegador: "porta-copiar-navegador-config",
    codigo: "porta-curto-codigo-config", nota: "porta-curto-nota-config",
    // Só na configuração: o código num campo com o seu COPIAR CÓDIGO, como o
    // «Código curto» do protótipo, e a frase de baixo diz onde se digita.
    linhaDoCodigo: "porta-codigo-linha-config", campoDoCodigo: "porta-codigo-config", copiarCodigo: "porta-copiar-codigo-config",
    reserva: "porta-reserva-config", notaDaReserva: "porta-reserva-nota-config",
    linhaDoCompleto: "porta-reserva-convite-config", linhaDoNavegadorCompleto: "porta-reserva-navegador-config",
    completo: "porta-link-completo-config", copiarCompleto: "porta-copiar-completo-config",
    navegadorCompleto: "porta-link-navegador-completo-config", copiarNavegadorCompleto: "porta-copiar-navegador-completo-config",
  }),
]);

/** Um campo de link com o texto dado, e o botão dele de volta ao rótulo de sempre se o texto mudou. */
function escreverNoCampo(campo, botao, texto) {
  if (!campo) return;
  const mudou = campo.value !== texto;
  campo.value = texto;
  if (botao && mudou) {
    botao.dataset.rotulo ??= botao.textContent;
    botao.textContent = botao.dataset.rotulo;
  }
}

/**
 * **As linhas da porta, com os curtos primeiro** (ADR 0069, emenda de
 * 30/11/2026).
 *
 * - **Com link curto** (o convite curto e o link curto do navegador): a linha
 *   CONVITE mostra e copia `seele://CÓDIGO?convite=…`, a NAVEGADOR mostra e
 *   copia `https://<origem>/#CÓDIGO?convite=…`, o código sozinho vem logo
 *   abaixo, para ditar, e os completos ficam à vista em «se o curto não abrir»,
 *   copiáveis.
 * - **Sem link curto**: as linhas mostram os completos, como antes do link
 *   curto, a reserva some, e só o `ForaDoPontoPadrao` deixa uma linha
 *   discreta. Os outros motivos são de um convite que já saiu da tela, e vão
 *   ao console.
 */
function pintarOsLinksDaPorta() {
  const { convite, curto } = linksDaPorta;
  const comCurto = typeof curto?.curto === "string" && typeof curto?.convite_curto === "string";
  // O link completo do navegador chega por outro pedido (`link_do_navegador`),
  // e a resposta do curto já o traz (`completo`): o que chegar primeiro serve,
  // e a reserva nunca mostra uma linha vazia.
  const navegador = linksDaPorta.navegador ?? (typeof curto?.completo === "string" ? curto.completo : null);
  const codigo = comCurto && curto.codigo ? LINK_CURTO.codigo(curto.codigo) : "";
  const nota = !comCurto && curto?.sem_curto === "ForaDoPontoPadrao" ? LINK_CURTO.ForaDoPontoPadrao : "";
  for (const lugar of LUGARES_DA_PORTA) {
    escreverNoCampo($(lugar.convite), $(lugar.copiarConvite), comCurto ? curto.convite_curto : (convite ?? ""));
    const doNavegador = comCurto ? curto.curto : (navegador ?? "");
    escreverNoCampo($(lugar.campoDoNavegador), $(lugar.copiarNavegador), doNavegador);
    if ($(lugar.navegador)) $(lugar.navegador).hidden = doNavegador === "";
    if ($(lugar.codigo)) {
      $(lugar.codigo).textContent = lugar.campoDoCodigo && codigo ? LINK_CURTO.ondeDigitar : codigo;
      $(lugar.codigo).hidden = codigo === "";
    }
    if (lugar.linhaDoCodigo && $(lugar.linhaDoCodigo)) {
      escreverNoCampo($(lugar.campoDoCodigo), $(lugar.copiarCodigo), codigo ? String(curto.codigo) : "");
      $(lugar.linhaDoCodigo).hidden = codigo === "";
    }
    if ($(lugar.nota)) {
      $(lugar.nota).textContent = nota;
      $(lugar.nota).hidden = nota === "";
    }
    if ($(lugar.reserva)) {
      const completo = comCurto ? (convite ?? "") : "";
      const navegadorCompleto = comCurto ? (navegador ?? "") : "";
      // Cada linha da reserva só com o que copiar: nenhum botão copia vazio.
      $(lugar.reserva).hidden = completo === "" && navegadorCompleto === "";
      $(lugar.notaDaReserva).textContent = comCurto ? LINK_CURTO.reserva : "";
      escreverNoCampo($(lugar.completo), $(lugar.copiarCompleto), completo);
      $(lugar.linhaDoCompleto).hidden = completo === "";
      escreverNoCampo($(lugar.navegadorCompleto), $(lugar.copiarNavegadorCompleto), navegadorCompleto);
      $(lugar.linhaDoNavegadorCompleto).hidden = navegadorCompleto === "";
    }
  }
}

/** Qual pedido do link curto vale: um convite mais novo invalida os de antes. */
let vezDoLinkCurto = 0;

/**
 * **O link curto e o convite curto do convite que a porta mostra** (ADR 0069),
 * pelo `link_curto_do_convite`. O curto do convite anterior sai **antes** da
 * espera: nenhum botão copia um curto que não é mais o da porta. Quem não
 * hospeda (a página) recebe a recusa da ponte, e a porta fica com os completos.
 */
async function escreverOLinkCurto(convite) {
  const vez = ++vezDoLinkCurto;
  linksDaPorta.curto = null;
  pintarOsLinksDaPorta();
  let resposta = null;
  if (convite) {
    try {
      resposta = await invoke("link_curto_do_convite", { convite });
    } catch (motivo) {
      console.warn("link curto:", motivo);
    }
  }
  if (vez !== vezDoLinkCurto) return;
  if (!resposta?.curto && resposta?.sem_curto && resposta.sem_curto !== "ForaDoPontoPadrao") {
    console.warn("link curto: sem link curto para este convite:", resposta.sem_curto);
  }
  linksDaPorta.curto = resposta ?? null;
  pintarOsLinksDaPorta();
}

/** Qual pedido do link do navegador vale: um convite mais novo invalida os de antes. */
let vezDoLinkDoNavegador = 0;
/** O pedido do link seguinte, marcado para quando um novo durar mais. */
let renovacaoDoLinkDoNavegador = null;

/**
 * O teto de um `setTimeout`: além dele, o navegador dispara na hora. O link
 * renova a cada seis dias, abaixo disso; o teto é para um relógio torto não
 * virar um laço.
 */
const TETO_DA_ESPERA_MS = 2 ** 31 - 1;

/** `dd/mm` e `hh:mm` de um instante Unix, no relógio desta máquina. */
function diaEHora(segundos) {
  const quando = new Date(segundos * 1000);
  const dois = (n) => String(n).padStart(2, "0");
  return [
    `${dois(quando.getDate())}/${dois(quando.getMonth() + 1)}`,
    `${dois(quando.getHours())}:${dois(quando.getMinutes())}`,
  ];
}

/**
 * **O link do navegador do convite que a porta mostra** (D-web-6).
 *
 * O link é do `link_do_navegador`, que o monta do mesmo convite — com o mesmo
 * token de uso único, quando há um —, e a bancada da sessão no navegador o
 * pede pelo mesmo caminho. Aqui se escreve, e se marca a renovação: os
 * certificados que o link nomeia vencem, e a cada janela nova (seis dias) um
 * link feito de novo dura mais. O campo troca sozinho, e quem copiar depois
 * leva o que dura mais.
 *
 * Sem convite (`null`), esconde e esquece. Sem link, esconde também, e diz
 * por quê quando o motivo é de quem hospeda resolver (`SemJanelas`); os outros
 * são de um convite que já saiu da tela, e vão ao console.
 */
async function escreverOLinkDoNavegador(convite) {
  const vez = ++vezDoLinkDoNavegador;
  clearTimeout(renovacaoDoLinkDoNavegador);
  renovacaoDoLinkDoNavegador = null;
  let link = null;
  let falha = null;
  if (convite) {
    try {
      link = await invoke("link_do_navegador", { convite });
    } catch (motivo) {
      falha = motivo;
      console.warn("link do navegador:", motivo);
    }
  }
  if (vez !== vezDoLinkDoNavegador) return;

  // O aviso de quem entra pelo navegador (D-web-7, saída C) vem com o link,
  // do mesmo servidor e no mesmo instante: um link que não serve a quem está
  // fora não sai calado, e também não some, porque quem está na mesma rede
  // ainda entra por ele.
  // **A validade só com uma data de verdade** (achado do Codex no app nativo:
  // «Vale até NaN/NaN, às NaN:NaN»). Na 0.17 o link não vence, e o Rust não
  // manda `ate`; uma data que não é número não vira frase.
  const temValidade = Boolean(link) && Number.isFinite(link.ate) && link.ate > 0;
  const [data, hora] = temValidade ? diaEHora(link.ate) : [];
  const { aviso, nota } = link
    ? fraseDoLinkDoNavegador(link, data, hora, typeof alcanceDoConvite === "undefined" ? null : alcanceDoConvite)
    : { aviso: "", nota: falha === "SemJanelas" ? LINK_DO_NAVEGADOR.SemJanelas : "" };
  const alcancaDeFora = link?.alcance === "Alcanca";
  // O link completo vai ao estado da porta, e quem decide se ele fica na linha
  // NAVEGADOR ou na reserva (com o link curto na linha) é
  // `pintarOsLinksDaPorta`.
  linksDaPorta.navegador = link ? link.link : null;
  pintarOsLinksDaPorta();
  for (const lugar of LUGARES_DO_LINK_DO_NAVEGADOR) {
    const linha = $(lugar.linha);
    if (!linha) continue;
    const oAviso = $(lugar.aviso);
    oAviso.textContent = aviso;
    oAviso.hidden = aviso === "";
    oAviso.classList.toggle("convite-alcance-curto", !alcancaDeFora);
    oAviso.classList.toggle("convite-alcance-longe", alcancaDeFora);
    $(lugar.nota).textContent = nota;
    $(lugar.nota).hidden = nota === "";
  }

  // Renovar só o que vence: sem `renova`, a conta dava NaN e o `setTimeout`
  // de NaN roda na hora, pedindo o link de novo sem parar.
  if (link && Number.isFinite(link.renova) && link.renova > 0) {
    const espera = Math.min(Math.max(link.renova * 1000 - Date.now(), 0) + 1000, TETO_DA_ESPERA_MS);
    renovacaoDoLinkDoNavegador = setTimeout(() => escreverOLinkDoNavegador(convite), espera);
  }
}

/**
 * Esquece o link da porta. Toda saída passa por aqui.
 *
 * O `disconnect` também derruba o servidor que esta máquina hospedava, e um
 * link para ele deixa de levar a lugar nenhum no mesmo instante. Enquanto ele
 * morava numa faixa sobre a sessão, sumir era a faixa se esconder; agora ele
 * mora na configuração, que continua aberta a qualquer momento — então a
 * entrada `A PORTA` volta a se esconder, os campos voltam a ficar vazios, e o
 * alcance junto com eles.
 *
 * Sem isto, quem hospedasse, saísse e abrisse a configuração encontraria o link
 * do servidor que acabou de derrubar, com a impressão digital de um certificado
 * que pode não existir mais — e copiá-lo é a única coisa que se faz com ele.
 */
function esquecerOLinkDaPorta() {
  linksDaPorta.convite = null;
  linksDaPorta.navegador = null;
  linksDaPorta.curto = null;
  pintarOsLinksDaPorta();
  const alcance = $("convite-alcance");
  alcance.textContent = "";
  alcance.hidden = true;
  $("secao-porta-item").hidden = true;
  escreverOLinkDoNavegador(null);
  escreverOLinkCurto(null);
  // O aviso da senha é do link que saiu: o do próximo servidor vem com o link dele.
  mostrarOAvisoDaSenha(false);
}

/** Para onde o teclado volta quando o diálogo da porta fecha. */
let focoAntesDaPorta = null;

/**
 * Mostra o link, uma vez, para quem acabou de hospedar.
 *
 * O link já está nos campos: quem o põe lá é `guardarOLinkDaPorta`, e chamá-lo
 * antes é o que faz este diálogo cumprir a promessa que ele escreve — que o
 * link continua na configuração depois de fechado.
 *
 * @param {string} [alcance] a frase do alcance, quando `hospedar` já a disse
 */
function abrirPorta(alcance) {
  focoAntesDaPorta = document.activeElement;
  const onde = $("porta-alcance");
  if (alcance) {
    onde.textContent = alcance;
    onde.hidden = false;
  } else {
    onde.hidden = true;
  }
  $("porta").hidden = false;
  // O link selecionado de saída: o gesto seguinte é copiar, e quem não confia
  // no botão — ou a quem a área de transferência for negada — já tem a seleção
  // feita para o atalho do teclado.
  $("porta-link").focus();
  $("porta-link").select();
  anunciar("Convite e entrada do servidor. Esc fecha.");
}

/** Fecha, devolvendo o teclado a quem estava com ele. */
function fecharPorta() {
  $("porta").hidden = true;
  if (focavel(focoAntesDaPorta)) focoAntesDaPorta.focus();
  focoAntesDaPorta = null;
}

/**
 * Copia um campo de link e diz que copiou, no próprio botão.
 *
 * `select()` antes de tudo: se a área de transferência for negada, a pessoa
 * ainda fica com o link selecionado e copia pelo teclado. Aqui e não repetida
 * porque são dois campos com o mesmo link: o do diálogo que aparece uma vez ao
 * hospedar, e o da configuração, onde ele mora depois disso.
 */
async function copiarLink(campo, botao) {
  // Um campo vazio não tem o que copiar, e o botão não diz «copiado».
  if (!campo.value) return;
  campo.select();

  // **Três caminhos, e o segundo existe porque o primeiro não vale em toda
  // janela.**
  //
  // `navigator.clipboard` exige contexto seguro e, no WKWebView que o Tauri usa
  // no macOS, ela é negada — ou nem existe. O botão então caía direto na frase
  // de desistência, que é como ele «parou de funcionar»: relato de campo, «o
  // botão de copiar a url não funciona mais no Mac».
  //
  // `document.execCommand("copy")` é obsoleta e é justamente por isso que
  // funciona aqui: ela não pede permissão nenhuma, copia o que está
  // selecionado, e o `select()` acima já deixou o link selecionado. Um recurso
  // obsoleto que funciona vale mais que um moderno que é recusado.
  if (navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(campo.value);
      botao.textContent = "copiado";
      return;
    } catch (falha) {
      console.warn("copiar o link pela área de transferência:", falha);
    }
  }

  try {
    if (document.execCommand("copy")) {
      botao.textContent = "copiado";
      return;
    }
  } catch (falha) {
    console.warn("copiar o link pelo comando antigo:", falha);
  }

  // E a tecla é a do sistema em que a pessoa está. Dizer «Ctrl+C» a quem usa
  // Mac é mandá-la apertar uma tecla que não copia nada.
  //
  // Escrito «Cmd» e não com o símbolo da tecla: a face de dados desta casca não
  // tem glifo para U+2318, e um guarda de `frontend.rs` reprova por isso — o
  // caractere cairia na monoespaçada do sistema no meio da frase.
  const mac = navigator.platform.toUpperCase().includes("MAC");
  botao.textContent = mac ? "copie com Cmd+C" : "copie com Ctrl+C";
}

$("porta-fechar").addEventListener("click", fecharPorta);
$("porta-entendi").addEventListener("click", fecharPorta);
fecharAoClicarFora("porta", fecharPorta);

$("porta-copiar").addEventListener("click", () => {
  copiarLink($("porta-link"), $("porta-copiar"));
});

$("porta-configuracoes").addEventListener("click", async () => {
  fecharPorta();
  const origem = $("tela-sessao").hidden ? "tela-boot" : "tela-sessao";
  if (CASCA.modaisDoServidor) {
    const abriu = abrirServer(origem, "servidor");
    abrirSecao("secao-porta");
    return abriu;
  }
  await abrirServer(origem);
  abrirSecao("secao-porta");
});

$("porta-copiar-codigo-config").addEventListener("click", () => {
  copiarLink($("porta-codigo-config"), $("porta-copiar-codigo-config"));
});
$("porta-copiar-config").addEventListener("click", () => {
  copiarLink($("porta-link-config"), $("porta-copiar-config"));
});

for (const lugar of LUGARES_DO_LINK_DO_NAVEGADOR) {
  $(lugar.botao).addEventListener("click", () => {
    copiarLink($(lugar.campo), $(lugar.botao));
  });
}

// Os completos da reserva (ADR 0069, emenda de 30/11/2026), copiáveis como os
// de cima.
for (const lugar of LUGARES_DA_PORTA) {
  $(lugar.copiarCompleto).addEventListener("click", () => copiarLink($(lugar.completo), $(lugar.copiarCompleto)));
  $(lugar.copiarNavegadorCompleto).addEventListener("click", () =>
    copiarLink($(lugar.navegadorCompleto), $(lugar.copiarNavegadorCompleto)));
}

// `Escape` fecha, em fase de captura: com ele aberto, é a coisa mais de cima.
window.addEventListener(
  "keydown",
  (evento) => {
    if (evento.key !== "Escape" || $("porta").hidden) return;
    evento.preventDefault();
    evento.stopPropagation();
    fecharPorta();
  },
  true,
);
