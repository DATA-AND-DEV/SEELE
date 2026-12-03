// SEELE — o importador, na casca (API 9, poder `importar`; plano do
// importador do Discord, §4).
//
// # O que este arquivo desenha
//
// Duas janelas **do produto**, fora de toda superfície de mod:
//
//  1. a **tela do aceite** (`#importar-aceite`): antes de um mod importar um
//     servidor do Discord para cá, o SEELE diz quem pede, o que ele vai ler (e
//     por quais endereços), o que ele vai criar neste servidor e que as
//     mensagens antigas não avisam ninguém; ACEITAR grava o aceite pelo Rust
//     (`importar_aceite { decisao }`);
//  2. a **janela do código de acesso do robô** (`#importar-chave`): um campo de
//     senha cujo valor vai do campo direto a `importar_chave_guardar`. **O mod
//     nunca o vê**: ele recebe `{ guardada: true }` ou `null`, e nada daqui
//     escreve o valor em evento, em resposta, em `seele.log` ou em `console`.
//
// # Por que fora das superfícies de mod
//
// Um mod que desenhasse o próprio campo de senha leria o que se digita nele, e
// o código do robô iria parar no JS do mod — em log, em erro, em `console`. A
// janela é do SEELE, e o que o mod escolhe (o título e a explicação dela) entra
// por `textContent`, abaixo da garantia que o SEELE escreve.
//
// # O que as janelas garantem
//
// - Uma por vez: com uma aberta, o pedido seguinte é `ocupado` (`base.js`).
// - Esc é a saída que não muda nada (AGORA NÃO, CANCELAR). O aceite não fecha
//   por fora: um clique perdido no véu não é resposta. A janela da chave fecha
//   apertando fora, como CANCELAR, que não guarda nada.
// - O que o Rust recusa aparece na janela, em frase, e o que a lista de frases
//   não conhece vai ao `seele.log` pelo código, e nunca com o valor digitado.

"use strict";

/**
 * A janela aberta: `{ tipo: "aceite" | "chave", alvo, resolver, enviando,
 * pedido? }`, ou `null`. `resolver(boolean)` acaba a promessa de quem abriu.
 */
let importadorNaTela = null;

/** Onde estava o foco antes da janela, para devolvê-lo ao fechar. */
let focoAntesDoImportador = null;

/** Devolve a janela à pilha de camadas (`acordarDaPilha`), como a da máquina. */
let readormecerOImportador = null;

/** Os tetos do que o mod escolhe para a janela da chave, em caracteres. */
const TETO_DO_TITULO_DA_CHAVE = 80;
const TETO_DA_EXPLICACAO_DA_CHAVE = 600;

/** O código de uma falha do Rust (`{ Recusado: { motivo } }`), ou o texto cru. */
function codigoDaFalhaDoImportador(falha) {
  if (typeof falha === "string") return falha;
  if (typeof falha?.Recusado?.motivo === "string") return falha.Recusado.motivo;
  if (typeof falha?.recusa === "string") return falha.recusa;
  return "falhou";
}

/** A frase de uma falha, ou o código com a promessa de que o registro o tem. */
function fraseDaFalhaDoImportador(falha) {
  const F = FRASES_DO_IMPORTADOR;
  const codigo = codigoDaFalhaDoImportador(falha);
  const frase = F.erros[codigo];
  if (typeof frase === "string") return F.falhou(frase);
  registrarNoAnfitriao("importar", `a janela não tem frase para a falha «${codigo}»`, "aviso");
  return F.falhouSemFrase(codigo);
}

/** Há uma janela do importador aberta? */
function importadorOcupado() {
  return importadorNaTela !== null;
}

function abrirAJanelaDoImportador(raiz) {
  focoAntesDoImportador = document.activeElement;
  readormecerOImportador?.();
  readormecerOImportador = typeof acordarDaPilha === "function" ? acordarDaPilha(raiz) : null;
  raiz.hidden = false;
}

/** Fecha a janela aberta e devolve `resultado` a quem a abriu. */
function fecharAJanelaDoImportador(resultado) {
  const atual = importadorNaTela;
  if (!atual) return;
  importadorNaTela = null;
  $("importar-aceite").hidden = true;
  $("importar-chave").hidden = true;
  // O valor sai do campo em toda saída: guardado, cancelado, ou o mod saiu.
  $("importar-chave-valor").value = "";
  readormecerOImportador?.();
  readormecerOImportador = null;
  const volta = focoAntesDoImportador;
  focoAntesDoImportador = null;
  if (volta && document.contains(volta) && !volta.disabled && typeof volta.focus === "function") volta.focus();
  atual.resolver(resultado);
}

/**
 * O mod saiu (desligado, sessão nova, saída) com uma janela dele aberta: ela
 * fecha, e a promessa de quem a abriu acaba como recusa — não há a quem
 * entregar um «sim».
 */
function fecharOImportadorDoMod(modId) {
  if (importadorNaTela?.alvo.modId === modId) fecharAJanelaDoImportador(false);
}

// ------------------------------------------------------------------ o aceite

/**
 * Abre a tela do aceite. Resolve `true` depois que o Rust gravou o aceite, e
 * `false` em AGORA NÃO, Esc, ou se o mod sair antes. `alvo`: `{ modId,
 * geracao, carimbo, origens }` — o id e as origens vêm do manifesto conferido
 * (`mods_instalados`), e não da mensagem do mod.
 */
function abrirOAceiteDoImportador(alvo) {
  const F = FRASES_DO_IMPORTADOR;
  return new Promise((resolver) => {
    const origens = Array.isArray(alvo.origens) ? alvo.origens.map(String).slice(0, 8) : [];
    $("importar-rotulo").textContent = F.rotulo;
    $("importar-titulo").textContent = F.titulo(alvo.modId);
    $("importar-aviso").textContent = F.aviso;
    const corpo = $("importar-corpo");
    corpo.replaceChildren(...[F.ler(origens), F.chaveSoAqui, F.soDono, F.desligar].map((texto) => {
      const item = document.createElement("li");
      item.className = "importar-item";
      item.textContent = texto;
      return item;
    }));
    $("importar-erro").hidden = true;
    $("importar-erro").textContent = "";
    $("importar-aceitar").textContent = F.aceitar;
    $("importar-agora-nao").textContent = F.agoraNao;
    $("importar-aceitar").disabled = false;
    $("importar-agora-nao").disabled = false;
    importadorNaTela = { tipo: "aceite", alvo, resolver, enviando: false };
    abrirAJanelaDoImportador($("importar-aceite"));
    corpo.scrollTop = 0;
    // O foco nasce na saída que não muda nada.
    $("importar-agora-nao").focus();
  });
}

/** ACEITAR ou AGORA NÃO: o Rust grava a decisão, e só então a tela fecha. */
async function responderAoImportador(aceitou) {
  const atual = importadorNaTela;
  if (!atual || atual.tipo !== "aceite" || atual.enviando) return;
  atual.enviando = true;
  $("importar-erro").hidden = true;
  $("importar-aceitar").disabled = true;
  $("importar-agora-nao").disabled = true;
  try {
    await invoke("importar_aceite", {
      geracao: atual.alvo.geracao,
      id: atual.alvo.modId,
      ...(atual.alvo.carimbo ? { carimbo: atual.alvo.carimbo } : {}),
      decisao: aceitou ? "aceito" : "recusado",
    });
  } catch (falha) {
    if (importadorNaTela !== atual) return;
    if (!aceitou) {
      // Recusar não precisa do disco para valer: o mod recebe `recusado` de
      // qualquer jeito. A falha de gravar a recusa vai ao registro.
      registrarNoAnfitriao(
        "importar",
        `${atual.alvo.modId}: não consegui gravar a recusa — ${codigoDaFalhaDoImportador(falha)}`,
        "aviso",
        atual.alvo.modId,
      );
      fecharAJanelaDoImportador(false);
      return;
    }
    atual.enviando = false;
    $("importar-aceitar").disabled = false;
    $("importar-agora-nao").disabled = false;
    $("importar-erro").textContent = fraseDaFalhaDoImportador(falha);
    $("importar-erro").hidden = false;
    $("importar-agora-nao").focus();
    return;
  }
  if (importadorNaTela !== atual) return;
  fecharAJanelaDoImportador(aceitou);
}

$("importar-aceitar").addEventListener("click", () => {
  responderAoImportador(true).catch((falha) => registrarNoAnfitriao("importar", `aceitar falhou — ${codigoDaFalhaDoImportador(falha)}`, "aviso"));
});
$("importar-agora-nao").addEventListener("click", () => {
  responderAoImportador(false).catch((falha) => registrarNoAnfitriao("importar", `recusar falhou — ${codigoDaFalhaDoImportador(falha)}`, "aviso"));
});

// ------------------------------------------------------- o código do robô

/** O valor que se colou serve como código de acesso? A frase do erro, ou `null`. */
function erroDoCodigoDeAcesso(valor) {
  const F = FRASES_DO_IMPORTADOR;
  if (valor.length === 0) return F.chaveVazia;
  if (valor.length > 512) return F.chaveLonga;
  // Os códigos de robô são ASCII visível, sem espaço: um espaço ou um acento é
  // quase sempre uma cópia com sobra, e o Discord a recusaria sem dizer por quê.
  if (!/^[\x21-\x7e]+$/.test(valor)) return F.chaveForma;
  return null;
}

/**
 * Abre a janela do código de acesso. Resolve `true` depois que o Rust o
 * guardou, e `false` em CANCELAR, Esc, ou se o mod sair antes. `pedido`:
 * `{ nome, titulo, explicacao }`, já conferido por `base.js` (o `nome`).
 */
function abrirAJanelaDaChave(alvo, pedido) {
  const F = FRASES_DO_IMPORTADOR;
  return new Promise((resolver) => {
    const titulo = String(pedido?.titulo ?? "").trim().slice(0, TETO_DO_TITULO_DA_CHAVE);
    const explicacao = String(pedido?.explicacao ?? "").trim().slice(0, TETO_DA_EXPLICACAO_DA_CHAVE);
    $("importar-chave-rotulo").textContent = F.chaveRotulo(alvo.modId);
    $("importar-chave-titulo").textContent = titulo || F.chaveTitulo;
    $("importar-chave-garantia").textContent = F.chaveGarantia;
    $("importar-chave-explicacao").textContent = explicacao;
    $("importar-chave-explicacao").hidden = explicacao.length === 0;
    $("importar-chave-campo-nome").textContent = F.chaveCampo;
    $("importar-chave-valor").value = "";
    $("importar-chave-valor").disabled = false;
    $("importar-chave-erro").hidden = true;
    $("importar-chave-erro").textContent = "";
    $("importar-chave-guardar").textContent = F.guardar;
    $("importar-chave-cancelar").textContent = F.cancelar;
    $("importar-chave-guardar").disabled = false;
    $("importar-chave-cancelar").disabled = false;
    importadorNaTela = { tipo: "chave", alvo, resolver, enviando: false, nome: String(pedido.nome) };
    abrirAJanelaDoImportador($("importar-chave"));
    $("importar-chave-valor").focus();
  });
}

function mostrarOErroDaChave(frase) {
  $("importar-chave-erro").textContent = frase;
  $("importar-chave-erro").hidden = false;
}

/** GUARDAR: o valor vai do campo ao Rust, e de lugar nenhum mais. */
async function guardarOCodigoDoRobo() {
  const atual = importadorNaTela;
  if (!atual || atual.tipo !== "chave" || atual.enviando) return;
  const campo = $("importar-chave-valor");
  const valor = campo.value.trim();
  const erro = erroDoCodigoDeAcesso(valor);
  if (erro) {
    mostrarOErroDaChave(erro);
    campo.focus();
    return;
  }
  atual.enviando = true;
  $("importar-chave-erro").hidden = true;
  $("importar-chave-guardar").disabled = true;
  $("importar-chave-cancelar").disabled = true;
  campo.disabled = true;
  try {
    await invoke("importar_chave_guardar", {
      geracao: atual.alvo.geracao,
      id: atual.alvo.modId,
      ...(atual.alvo.carimbo ? { carimbo: atual.alvo.carimbo } : {}),
      nome: atual.nome,
      valor,
    });
  } catch (falha) {
    if (importadorNaTela !== atual) return;
    atual.enviando = false;
    $("importar-chave-guardar").disabled = false;
    $("importar-chave-cancelar").disabled = false;
    campo.disabled = false;
    // Pelo código, e nunca com o valor: a frase do registro não leva o que se colou.
    mostrarOErroDaChave(fraseDaFalhaDoImportador(falha));
    campo.focus();
    return;
  }
  if (importadorNaTela !== atual) return;
  fecharAJanelaDoImportador(true);
}

$("importar-chave-form").addEventListener("submit", (evento) => {
  evento.preventDefault();
  guardarOCodigoDoRobo().catch((falha) => registrarNoAnfitriao("importar", `guardar o código falhou — ${codigoDaFalhaDoImportador(falha)}`, "aviso"));
});
$("importar-chave-cancelar").addEventListener("click", () => {
  if (importadorNaTela?.tipo === "chave" && !importadorNaTela.enviando) fecharAJanelaDoImportador(false);
});

// ------------------------------------------------- o teclado e o véu (as duas)

/** A saída que não muda nada, da janela aberta. */
function sairSemMudarNada() {
  const atual = importadorNaTela;
  if (!atual || atual.enviando) return;
  if (atual.tipo === "aceite") {
    responderAoImportador(false).catch((falha) => registrarNoAnfitriao("importar", `recusar falhou — ${codigoDaFalhaDoImportador(falha)}`, "aviso"));
  } else {
    fecharAJanelaDoImportador(false);
  }
}

function raizDoImportador() {
  return importadorNaTela?.tipo === "chave" ? $("importar-chave") : $("importar-aceite");
}

// Esc é a saída que não muda nada, em qualquer ponto da janela, e nenhuma
// camada de baixo vê a tecla. O Tab não sai da caixa (`aria-modal`).
document.addEventListener("keydown", (evento) => {
  if (!importadorNaTela) return;
  if (evento.key === "Escape") {
    evento.preventDefault();
    evento.stopPropagation();
    sairSemMudarNada();
    return;
  }
  if (evento.key === "Tab") {
    const raiz = raizDoImportador();
    const alcancaveis = [...raiz.querySelectorAll("button:not(:disabled), input:not(:disabled)")];
    if (alcancaveis.length === 0) return;
    const [primeiro, ultimo] = [alcancaveis[0], alcancaveis.at(-1)];
    const dentro = raiz.contains(document.activeElement);
    if (!dentro || (evento.shiftKey && document.activeElement === primeiro)) {
      evento.preventDefault();
      (evento.shiftKey ? ultimo : primeiro).focus();
    } else if (!evento.shiftKey && document.activeElement === ultimo) {
      evento.preventDefault();
      primeiro.focus();
    }
  }
}, true);

// No aceite, clicar no véu não é resposta: o foco volta à caixa, e nada é
// enviado — um clique perdido não pode ser um «não» gravado nem um «sim».
$("importar-aceite").addEventListener("mousedown", (evento) => {
  if (evento.target !== $("importar-aceite")) return;
  evento.preventDefault();
  $("importar-agora-nao").focus();
});

// Na janela da chave, apertar fora é CANCELAR, como em toda camada de diálogo
// (`toda_camada_fecha_apertando_fora_dela`): o lado seguro, que não guarda
// nada e esvazia o campo. Com o pedido em voo, espera a resposta do Rust.
fecharAoClicarFora("importar-chave", () => {
  if (importadorNaTela?.tipo === "chave" && !importadorNaTela.enviando) fecharAJanelaDoImportador(false);
});
