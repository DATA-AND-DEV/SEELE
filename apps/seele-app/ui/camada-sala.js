// SEELE — a sala pessoal na tela: a linha da sala, o SEU CÓDIGO, «receber
// ligações» e a agenda (tarefas 23 e 29 da F7; spec de 23/09, «"SEU CÓDIGO" e a
// agenda» e «Erros e frases», «Quem recebe»).
//
// **A linha da sala só fala quando há o que dizer.** A sala no ar e achável não
// escreve nada, e a entrada e a sessão continuam como eram. A frase de cada
// estado é do `frases.js` (`fraseDaSala`). Ela mora num elemento próprio na
// entrada (`#boot-sala-estado`) e no operador (`#sala-estado`), e não no meio de
// um texto compartilhado: as cascas do navegador escondem a peça inteira.
//
// **O PERFIL ganha o bloco da sala** quando o `meu_codigo` responde. Sem
// resposta (o navegador recusa, e o duble dos roteiros não sabe), o bloco fica
// escondido, e o perfil é o de sempre. As ações do bloco valem na hora, sem o
// SALVAR, que é do apelido: por isso ele mora depois do formulário.
//
// Na 0.17.4 o navegador usa identidade persistente e serviço pessoal. As peças
// `data-sala-pessoal` conservam os mesmos IDs e estados nas duas plataformas.

"use strict";

/** O último estado da sala que chegou, ou `null` antes do primeiro. */
let estadoDaSala = null;
// A sala física/QUIC e o atendimento direto conservam estados separados.
let estadoDaSalaDireta = null;
function estadoDoCodigoPessoal() {
  return estadoDaSalaDireta?.estado === "NoAr" && estadoDaSalaDireta.registro?.registro === "Registrado"
    ? estadoDaSalaDireta : estadoDaSala;
}
document.addEventListener("seele:estado-pessoal-direto", ({ detail }) => {
  estadoDaSalaDireta = detail;
  desenharEstadoDaSala();
});

/**
 * A regra nasceu por este botão: a frase de sucesso e o botão escondido valem
 * até a sala subir de novo. O estado da sala é reanunciado a cada mudança do
 * registro com a leitura do firewall de quando ela subiu, e sem isto um
 * reanúncio devolveria o botão e a frase de antes à regra que já existe.
 */
let regraDoFirewallCriada = false;

/** Escreve a frase da sala onde a pessoa está, ou esconde. */
function desenharEstadoDaSala() {
  const frase = fraseDaSala(estadoDaSala);
  const codigoEstado = estadoDoCodigoPessoal();
  const recebeDireto = codigoEstado === estadoDaSalaDireta && codigoEstado?.estado === "NoAr";
  // **Só onde a pessoa cuida das ligações** (pedido do dono, 31/10): o
  // perfil e o bloco SEU CÓDIGO dizem o estado da recepção; a barra do
  // operador e a linha da entrada não, porque ali o aviso parecia um erro do
  // servidor em que ela está. O motivo segue no seele.log.
  for (const id of ["boot-sala-estado", "sala-estado", "perfil-sala-estado"]) {
    const linha = $(id);
    const dizer = id !== "perfil-sala-estado" ? null
      : recebeDireto ? fraseDoCodigo(codigoEstado) : frase;
    linha.textContent = dizer ?? "";
    linha.hidden = !dizer;
  }
  // O bloco da entrada: diz a verdade da sala em todo estado.
  $("boot-codigo-estado").textContent = fraseDoCodigo(estadoDoCodigoPessoal());
  // No navegador, a recepção parada não é erro (2.0.7): o quadro fica no tom
  // neutro («espera»), sem o laranja, enquanto a página tenta de novo sozinha.
  const naPagina = typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI;
  $("boot-codigo").dataset.recebe =
    codigoEstado?.estado === "NoAr" && codigoEstado.registro?.registro === "Registrado"
      ? "sim"
      : naPagina && codigoEstado?.estado === "Falhou" ? "espera" : "nao";

  // «Receber ligações» está marcado em todo estado menos o desligado: a sala
  // subindo, no ar ou que falhou ao subir são todas «quero receber».
  $("perfil-receber").checked = estadoDaSala?.estado !== "Desligada";

  // O firewall do Windows (D-sala-1): o motivo que o Rust leu, a frase com o
  // que fazer, o que a 8385 é — e o botão que pede a regra ao Windows **só
  // quando ele resolve** (`abrir_resolve`): na cópia portátil e no bloqueio do
  // Windows ele não muda nada, e a frase diz o que fazer no lugar dele.
  const firewall = estadoDaSala?.estado === "NoAr" ? estadoDaSala.firewall : null;
  if (!regraDoFirewallCriada) {
    $("perfil-sala-firewall-frase").textContent = firewall
      ? `${firewall.frase} ${SALA_PESSOAL.firewall}`
      : "";
  }
  $("perfil-sala-firewall-abrir").hidden = regraDoFirewallCriada || firewall?.abrir_resolve !== true;
  $("perfil-sala-firewall").hidden = !firewall;
}

/** A direção da última ligação, numa palavra que a agenda mostra. */
const DIRECOES_DA_AGENDA = Object.freeze({
  liguei: "Você ligou",
  recebi: "atendida",
  perdida: "perdida",
});

/** Uma pessoa da agenda: o nome que eu dei, o apelido dela e o código. */
function linhaDaAgenda(contato) {
  const linha = document.createElement("li");
  linha.className = "perfil-agenda-linha";

  const nome = document.createElement("input");
  nome.className = "perfil-agenda-nome";
  nome.value = contato.nome ?? "";
  nome.maxLength = 48;
  nome.spellcheck = false;
  nome.placeholder = "Dar um nome";
  nome.setAttribute("aria-label", `Nome para ${contato.codigo}`);
  nome.addEventListener("change", () => {
    invoke("dar_nome_na_agenda", { codigo: contato.codigo, nome: nome.value.trim() })
      .then(() => Promise.all([desenharAgenda(), desenharAmigos()]))
      .catch((falha) => mostrarErroDaAgenda(falha));
  });

  const quem = document.createElement("span");
  quem.className = "perfil-agenda-quem";
  const partes = [];
  // O apelido entre aspas: é o que **ela** diz, e só o código é prova.
  if (contato.apelido) partes.push(`«${contato.apelido}»`);
  partes.push(contato.codigo);
  if (contato.direcao) partes.push(DIRECOES_DA_AGENDA[contato.direcao] ?? contato.direcao);
  quem.textContent = partes.join(" · ");

  const bloquear = document.createElement("button");
  bloquear.type = "button";
  bloquear.className = "botao-fantasma";
  bloquear.textContent = contato.bloqueado ? "Desbloquear" : "Bloquear";
  bloquear.addEventListener("click", () => {
    invoke("bloquear", { codigo: contato.codigo, bloqueado: !contato.bloqueado })
      .then(() => Promise.all([desenharAgenda(), desenharAmigos()]))
      .catch((falha) => mostrarErroDaAgenda(falha));
  });

  // **Só o clique faz amigo.** Perdida, desconhecida, ou de volta: nenhuma
  // ligação adiciona sozinha.
  let amigo;
  if (contato.amigo) {
    amigo = document.createElement("span");
    amigo.className = "perfil-agenda-amigo";
    amigo.textContent = SALA_PESSOAL.amigos.jaAmigo;
  } else {
    amigo = document.createElement("button");
    amigo.type = "button";
    amigo.className = "botao-fantasma";
    amigo.textContent = SALA_PESSOAL.amigos.adicionarAosAmigos;
    amigo.addEventListener("click", () => {
      invoke("adicionar_amigo", { codigo: contato.codigo, nome: contato.nome ?? null })
        .then(() => Promise.all([desenharAgenda(), desenharAmigos()]))
        .catch((falha) => mostrarErroDaAgenda(falha));
    });
  }

  linha.append(nome, quem, amigo, bloquear);
  return linha;
}

function mostrarErroDaAgenda(falha) {
  const erro = $("perfil-agenda-erro");
  erro.textContent = SALA_PESSOAL.naAgenda[falha] ?? SALA_PESSOAL.naAgenda.NaoGravou;
  erro.hidden = false;
}

/** Os contatos locais, inclusive os que ainda não são amigos. */
async function desenharAgenda() {
  $("perfil-agenda-erro").hidden = true;
  let contatos = [];
  try {
    contatos = (await invoke("contatos_da_agenda")) ?? [];
  } catch (falha) {
    mostrarErroDaAgenda(falha);
  }
  $("perfil-agenda").replaceChildren(...contatos.map(linhaDaAgenda));
  $("perfil-agenda-vazia").hidden = contatos.length > 0;
}

// ------------------------------------------------------------------ amigos

function mostrarErroDosAmigos(falha) {
  const erro = $("boot-amigos-erro");
  erro.textContent = SALA_PESSOAL.naAgenda[falha] ?? SALA_PESSOAL.naAgenda.NaoGravou;
  erro.hidden = false;
}

/** As iniciais de quem, para o ladrilho do cartão (nome ou código). */
function iniciaisDe(quem) {
  const letras = String(quem).match(/[\p{L}\p{N}]/gu) ?? ["?"];
  return letras.slice(0, 2).join("").toUpperCase();
}

/**
 * Um cartão da lista de amigos: o nome em destaque (e renomeável), o código
 * menor, o LIGAR como ação principal, e o TIRAR DOS AMIGOS discreto.
 */
function linhaDoAmigo(contato) {
  const quem = contato.nome || contato.apelido || contato.codigo;
  const linha = document.createElement("li");
  linha.className = "amigo-cartao";

  const avatar = document.createElement("span");
  avatar.className = "amigo-avatar";
  avatar.setAttribute("aria-hidden", "true");
  avatar.textContent = iniciaisDe(quem);
  let imagens = avatar;
  if ($("tela-sessao")?.dataset?.moldura === "ramal") {
    imagens = document.createElement("span");
    imagens.className = "amigo-imagens";
    imagens.setAttribute("aria-hidden", "true");
    imagens.append(avatar);
  } else if (!contato.bloqueado && typeof lerPerfilPessoalWeb === "function") {
    const retrato = PONTE_NO_LUGAR_DO_TAURI
      ? invoke("imagens_do_amigo", { codigo: contato.codigo }).then(imagens => imagens?.foto)
      : lerPerfilPessoalWeb(contato.codigo).then(perfil => perfil?.retrato);
    void retrato.then(foto => {
      if (typeof foto !== "string" || foto.length > 11000 || !/^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(foto) || !avatar.isConnected) return;
      const imagem = document.createElement("img"); imagem.src = foto; imagem.alt = "";
      imagem.style.width = "100%"; imagem.style.height = "100%"; imagem.style.objectFit = "cover";
      avatar.replaceChildren(imagem);
    }).catch(() => {});
  }

  const nome = document.createElement("input");
  nome.className = "amigo-nome";
  nome.value = contato.nome ?? contato.apelido ?? "";
  nome.maxLength = 48;
  nome.spellcheck = false;
  nome.placeholder = "Dar um nome";
  nome.title = "clique para renomear";
  nome.setAttribute("aria-label", `Nome para ${contato.codigo}`);
  nome.addEventListener("change", () => {
    invoke("dar_nome_na_agenda", { codigo: contato.codigo, nome: nome.value.trim() })
      .then(() => desenharAmigos())
      .catch((falha) => mostrarErroDosAmigos(falha));
  });

  const detalhe = document.createElement("div");
  detalhe.className = "amigo-detalhe";
  const codigo = document.createElement("span");
  codigo.className = "amigo-codigo";
  codigo.textContent = contato.codigo;
  detalhe.append(codigo);
  if (contato.bloqueado) {
    const aviso = document.createElement("span");
    aviso.className = "amigo-aviso";
    aviso.textContent = SALA_PESSOAL.amigos.bloqueado;
    detalhe.append(aviso);
  }

  const texto = document.createElement("div");
  texto.className = "amigo-texto";
  texto.append(nome, detalhe);

  // LIGAR é o caminho do código colado, sem o campo: abre MAIS UMA sessão e
  // não derruba as outras nem o servidor hospedado. O `alvo` vem montado do Rust.
  const ligar = document.createElement("button");
  ligar.type = "button";
  ligar.className = "amigo-ligar";
  ligar.textContent = SALA_PESSOAL.amigos.ligar;
  ligar.disabled = contato.bloqueado === true;
  ligar.setAttribute("aria-label", SALA_PESSOAL.amigos.ligarA(quem));
  ligar.addEventListener("click", () => {
    irParaOServidor(contato.alvo, null, null, quem, null, true);
  });

  const tirar = document.createElement("button");
  tirar.type = "button";
  tirar.className = "amigo-tirar";
  tirar.textContent = SALA_PESSOAL.amigos.tirar;
  tirar.title = SALA_PESSOAL.amigos.tirarDe(quem);
  tirar.setAttribute("aria-label", SALA_PESSOAL.amigos.tirarDe(quem));
  tirar.addEventListener("click", async () => {
    if (typeof CASCA !== "undefined" && CASCA.confirmarRemocao &&
        !await CASCA.confirmarRemocao(tirar, "amigo", quem)) return;
    invoke("tirar_dos_amigos", { codigo: contato.codigo })
      .then(() => Promise.all([desenharAmigos(), desenharAgenda()]))
      .catch((falha) => mostrarErroDosAmigos(falha));
  });

  const acoes = document.createElement("div");
  acoes.className = "amigo-acoes";
  acoes.append(ligar, tirar);
  linha.append(imagens, texto, acoes);
  return linha;
}

// A lista também é montada na inicialização. Só o modal aberto precisa de
// imagens. Cada resposta pinta a sua própria linha, sem recriar os campos.
let vezDosAmigos = 0;
let vezDasImagensDosAmigos = 0;
let atualizarFotosDosAmigos = null;
let esperaDasFotosDosAmigos;

function fotosDosAmigosAoEvento({ payload }) {
  if (!atualizarFotosDosAmigos || !$("ramal-agenda")?.open) return;
  const evento = payload?.evento ?? payload;
  if (evento !== "ServerChanged" && !evento?.PerfisChanged && !evento?.Ended) return;
  // O vínculo pode ter mudado. Agregar os avisos de uma mesma atualização
  // sem perder o foco nem apagar o apelido que está sendo editado.
  ++vezDasImagensDosAmigos;
  clearTimeout(esperaDasFotosDosAmigos);
  esperaDasFotosDosAmigos = setTimeout(() => atualizarFotosDosAmigos?.(), 150);
}
listen("seele://event", fotosDosAmigosAoEvento);

async function vestirAmigos(amigos, linhas, vez) {
  const agenda = $("ramal-agenda");
  if (!agenda?.open || !amigos.length) return;
  const lote = ++vezDasImagensDosAmigos;
  const meuCodigo = $("boot-codigo-valor").value || await invoke("meu_codigo").catch(() => null);
  const atual = () => agenda.open && vez === vezDosAmigos && lote === vezDasImagensDosAmigos;
  let proximo = 0;
  async function carregar() {
    while (atual() && proximo < amigos.length) {
      const i = proximo++;
      const { codigo, bloqueado } = amigos[i];
      const caixa = linhas[i].querySelector(".amigo-imagens");
      if (!codigo || bloqueado || !caixa) continue;
      let imagens;
      try {
        if (codigo === meuCodigo) {
          // Uma agenda antiga pode conter o próprio aparelho.
          const padrao = perfilPadraoAtual() ?? await invoke("perfil_padrao");
          imagens = { foto: padrao?.foto?.url || await invoke("meu_retrato"), capa: padrao?.capa?.url };
        } else {
          imagens = await invoke("imagens_do_amigo", { codigo });
        }
      } catch {
        imagens = null;
      }
      if (!atual() || !caixa.isConnected) continue;
      const avatar = caixa.querySelector(".amigo-avatar");
      pintarImagemDaEntrada(caixa, "amigo-capa", imagens?.capa, true);
      pintarImagemDaEntrada(avatar, "amigo-foto", imagens?.foto);
      const foto = avatar.querySelector(".amigo-foto");
      if (foto) foto.onerror = () => foto.remove();
    }
  }
  // Limita downloads e decodificações, inclusive com uma agenda grande.
  await Promise.all([carregar(), carregar()]);
}

/** A lista de AMIGOS da entrada; escondida onde a agenda não existe. */
async function desenharAmigos() {
  const vez = ++vezDosAmigos;
  clearTimeout(esperaDasFotosDosAmigos);
  atualizarFotosDosAmigos = null;
  $("boot-amigos-erro").hidden = true;
  $("boot-amigos-tentar").hidden = true;
  let amigos;
  let falhou = null;
  try {
    amigos = await invoke("amigos");
  } catch (falha) {
    amigos = null;
    falhou = falha;
  }
  if (vez !== vezDosAmigos) return;
  const bloco = $("boot-amigos");
  // **Só a recusa esperada do navegador esconde o bloco**: ali a agenda não
  // existe. Uma falha do desktop (NaoGravou, ou outra) aparece, com a frase e o
  // TENTAR DE NOVO: o recurso existe, e sumir com ele seria calar o defeito.
  if (!Array.isArray(amigos) && falhou?.RecusaDaPonte) {
    bloco.hidden = true;
    return;
  }
  if (!Array.isArray(amigos)) {
    $("boot-amigos-lista").replaceChildren();
    $("boot-amigos-vazia").hidden = true;
    $("boot-amigos-nota").hidden = true;
    mostrarErroDosAmigos(falhou);
    $("boot-amigos-tentar").hidden = false;
    bloco.hidden = false;
    return;
  }
  const linhas = amigos.map(linhaDoAmigo);
  $("boot-amigos-lista").replaceChildren(...linhas);
  if ($("ramal-agenda")?.open) {
    atualizarFotosDosAmigos = () => vestirAmigos(amigos, linhas, vez);
    void atualizarFotosDosAmigos();
  }
  $("boot-amigos-vazia").textContent = SALA_PESSOAL.amigos.vazia;
  $("boot-amigos-vazia").hidden = amigos.length > 0;
  $("boot-amigos-nota").textContent = amigos.length > 0 ? SALA_PESSOAL.amigos.tirarDiz : "";
  $("boot-amigos-detalhe").hidden = amigos.length === 0 || !SALA_PESSOAL.amigos.tirarDiz;
  $("boot-amigos-nota").hidden = !SALA_PESSOAL.amigos.tirarDiz;
  bloco.hidden = false;
}

$("boot-amigos-form").addEventListener("submit", (evento) => {
  evento.preventDefault();
  const codigo = $("boot-amigo-codigo").value.trim();
  const nome = $("boot-amigo-nome").value.trim();
  if (!codigo) return;
  invoke("adicionar_amigo", { codigo, nome: nome || null })
    .then(() => {
      $("boot-amigo-codigo").value = "";
      $("boot-amigo-nome").value = "";
      if ($("perfil-agenda").closest("details[open]")) desenharAgenda();
      return desenharAmigos();
    })
    .catch((falha) => mostrarErroDosAmigos(falha));
});

$("boot-amigos-tentar").addEventListener("click", () => {
  desenharAmigos().catch((falha) => console.warn("amigos:", falha));
});

new MutationObserver(() => {
  if (!$("tela-boot").hidden) desenharAmigos().catch((falha) => console.warn("amigos:", falha));
}).observe($("tela-boot"), { attributes: true, attributeFilter: ["hidden"] });
desenharAmigos().catch((falha) => console.warn("amigos:", falha));
// **Logou, traz os amigos** (pedido do dono de 05/12): a rodada da conta põe na
// agenda os amigos dos outros aparelhos, e a tela inicial está atrás das
// CONFIGURAÇÕES (ou a conta é a da página): sem isto, eles só apareciam quando
// a `#tela-boot` trocava de `hidden`. No app, o aviso do Rust ao fim de cada
// rodada (`conta::EVENTO_DOS_SERVIDORES_DA_CONTA`) e o da CONTA; na página, o
// da conta dela.
const desenharOsAmigosDaConta = () => desenharAmigos().catch((falha) => console.warn("amigos:", falha));
listen("seele://servidores-da-conta", desenharOsAmigosDaConta);
document.addEventListener("seele:servidores-da-conta", desenharOsAmigosDaConta);
document.addEventListener("seele:conta-web", desenharOsAmigosDaConta);

/** O bloco da sala no PERFIL, quando o PERFIL abre. */
async function desenharSalaNoPerfil() {
  const bloco = $("perfil-sala");
  let codigo = null;
  try {
    codigo = await invoke("meu_codigo");
  } catch {
    codigo = null;
  }
  if (!codigo) {
    bloco.hidden = true;
    return;
  }
  $("perfil-codigo").value = codigo;
  $("perfil-copiar-codigo").textContent = "Copiar";
  desenharEstadoDaSala();
  await desenharAgenda();
  bloco.hidden = false;
}

// O PERFIL abre por mais de um caminho (a entrada, o operador, a pergunta do
// nome), e quem o abre é o `camada-nomear.js`. O bloco da sala se redesenha
// quando o diálogo aparece, sem que aquele arquivo precise saber dele.
new MutationObserver(() => {
  if (!$("perfil").hidden && $("perfil").contains($("perfil-sala"))) {
    desenharSalaNoPerfil().catch((falha) => console.warn("a sala no perfil:", falha));
  }
}).observe($("perfil"), { attributes: true, attributeFilter: ["hidden"] });

$("perfil-copiar-codigo").addEventListener("click", () => {
  copiarLink($("perfil-codigo"), $("perfil-copiar-codigo")).catch((falha) =>
    console.warn("copiar o código:", falha),
  );
});

$("perfil-receber").addEventListener("change", () => {
  const receber = $("perfil-receber").checked;
  invoke("receber_ligacoes", { receber }).catch((falha) =>
    console.warn("receber_ligacoes:", falha),
  );
});

/** O SEU CÓDIGO na entrada: independente de sessão, escondido sem resposta. */
async function desenharCodigoNaEntrada() {
  let codigo = null;
  try {
    codigo = await invoke("meu_codigo");
  } catch {
    codigo = null;
  }
  $("boot-codigo-valor").value = codigo ?? "";
  $("boot-codigo").hidden = !codigo;
  if (codigo) $("boot-codigo-estado").textContent = fraseDoCodigo(estadoDoCodigoPessoal());
}

$("boot-copiar-codigo").addEventListener("click", () => {
  copiarLink($("boot-codigo-valor"), $("boot-copiar-codigo")).catch((falha) =>
    console.warn("copiar o código:", falha),
  );
});

$("perfil-sala-firewall-abrir").addEventListener("click", async () => {
  const abrir = $("perfil-sala-firewall-abrir");
  abrir.disabled = true;
  try {
    await invoke("abrir_a_porta_no_firewall");
    $("perfil-sala-firewall-frase").textContent =
      "Pronto. Agora quem está fora da sua rede consegue ligar para você pelo seu código.";
    regraDoFirewallCriada = true;
    abrir.hidden = true;
  } catch (falha) {
    $("perfil-sala-firewall-frase").textContent = fraseDeErro(falha);
  } finally {
    abrir.disabled = false;
  }
});

listen("seele://sala", ({ payload }) => {
  estadoDaSala = payload;
  // A sala que desce e sobe de novo traz uma leitura nova do firewall.
  if (payload?.estado !== "NoAr") regraDoFirewallCriada = false;
  desenharEstadoDaSala();
}).catch((falha) => console.warn("seele://sala:", falha));

// A tela que abre depois do primeiro anúncio. Um anúncio que chegue antes da
// resposta vale mais que ela, por ser mais novo.
invoke("estado_da_sala")
  .then((estado) => {
    estadoDaSala ??= estado;
    desenharEstadoDaSala();
  })
  .catch(() => {})
  .finally(() => desenharCodigoNaEntrada());

// Atualiza o retrato autenticado da última conversa sem buscar imagem remota.
document.addEventListener("seele:perfil-pessoal", () => {
  if (!$("tela-boot").hidden) desenharAmigos().catch(falha => console.warn("amigos:", falha));
});
