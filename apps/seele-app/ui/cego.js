// **O servidor cego na tela** (ADR 0076): o selo no cabeçalho do servidor, o
// painel do que ele vê e não vê, a mensagem trancada, o aviso ao dono na
// primeira chave e o convite com a chave.
//
// Quem tranca e abre é o Rust (o chaveiro no `Room`, o `seele-core` no fio):
// aqui só se desenha o que o retrato diz (`snapshot.cego`, `mensagem.cego`).
// A página usa este mesmo arquivo; a canalização dela é `cego-web.js`.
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
}

/**
 * **O gancho do cabeçalho**: chamado por `desenharCabecaDoServidor` a cada
 * retrato. Num servidor comum (`snapshot.cego` ausente) nada aparece.
 */
function desenharServidorCego(snapshot) {
  const cego = snapshot?.cego ?? null;
  retratoCego = cego;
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
