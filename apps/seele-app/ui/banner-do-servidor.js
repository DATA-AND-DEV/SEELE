// SEELE — o banner do servidor (protocolo 18, SEELE 2.0.2).
//
// A faixa 3:1 atrás do nome e da imagem do servidor, no alto da lista de
// canais, e o bloco «Banner» das Configurações do servidor, ao lado da imagem.
//
// # O acordo com o Rust
//
// O retrato traz só a referência (`snapshot.banner_do_servidor`: o hash em
// hexadecimal, o tipo e o tamanho), e os bytes vêm por `banner_do_servidor`
// quando o hash muda: o retrato atravessa a ponte duas vezes por segundo, e um
// banner pode ter centenas de quilobytes. É o acordo do ícone
// (`icon_revision`), com o hash no lugar da revisão: o mesmo hash é a mesma
// imagem, sempre.
//
// Escolher passa pela camada de recorte do perfil (`camada-recorte.js`) com a
// moldura 3:1 (`Banner`), e quem recorta e reduz é o Rust
// (`reducao::banner_do_servidor_recortado`). A permissão é do servidor
// (`AdministerServer`): o bloco só aparece com `may_customise_server`, e quem
// pede sem poder ouve «sem permissão» do lado de lá.
//
// # O servidor 17
//
// Num servidor que só fala até o 17, `fala_o_banner` responde `false`: o bloco
// não aparece e o cabeçalho é o de sempre, porque o retrato nunca traz banner.
//
// As frases são `FRASES_DO_BANNER` (`frases.js`); as recusas da imagem, as do
// perfil (`fraseDaImagemDoPerfil`), porque o caminho e o teto são os da capa.

"use strict";

/**
 * O banner desenhado: a sessão (`chaveDoIcone`, de `tela-server.js`), o hash
 * que o produziu e o `data:`. `hash: null` é «sem banner»; `chave: null`,
 * «nada desenhado ainda».
 */
const bannerDesenhado = { chave: null, hash: null, uri: null };

/**
 * Os `data:` já buscados, pelo hash, para trocar de sessão sem buscar de novo.
 * Poucos: um por servidor aberto basta, e cada um pode ter centenas de KiB.
 */
const urisDosBanners = new Map();
const TETO_DOS_BANNERS_GUARDADOS = 6;

/** Cada busca leva um número; a resposta de uma busca vencida é descartada. */
let pedidoDoBanner = 0;

/** O que `fala_o_banner` respondeu, por sessão. */
const falaOBannerPorSessao = new Map();

/** Pinta o cabeçalho e a moldura das configurações a partir do que já se tem. */
function pintarBanner() {
  const uri = bannerDesenhado.uri;
  const faixa = $("canais-servidor-banner");
  const imagem = $("canais-servidor-banner-imagem");
  if (faixa && imagem) {
    // Um banner GIF anima, e para no 1º quadro com o movimento reduzido
    // (`porImagemQueSeMexe`, em `base.js`).
    porImagemQueSeMexe(imagem, uri);
    // Quem vê pode desligar os banners (2.0.6, CONFIGURAÇÕES › APARÊNCIA);
    // a prévia das configurações, embaixo, continua.
    const mostra = Boolean(uri) && (typeof efeitoDosOutrosLigado !== "function" || efeitoDosOutrosLigado("banner"));
    faixa.hidden = !mostra;
    const cabeca = faixa.parentElement;
    if (cabeca) {
      if (mostra) cabeca.dataset.banner = "";
      else delete cabeca.dataset.banner;
    }
  }
  const previa = $("server-banner-previa");
  if (previa) {
    porImagemQueSeMexe(previa, uri);
    previa.hidden = !uri;
  }
  const vazio = $("server-banner-vazio");
  if (vazio) {
    vazio.textContent = FRASES_DO_BANNER.vazio;
    vazio.hidden = Boolean(uri);
  }
  const tirar = $("server-banner-tirar");
  if (tirar) tirar.disabled = !bannerDesenhado.hash || bannerNoAr;
}

/** Guarda um `data:` buscado, soltando o mais antigo passado o teto. */
function guardarOBanner(hash, uri) {
  urisDosBanners.delete(hash);
  urisDosBanners.set(hash, uri);
  while (urisDosBanners.size > TETO_DOS_BANNERS_GUARDADOS) {
    urisDosBanners.delete(urisDosBanners.keys().next().value);
  }
}

/**
 * **Segue o retrato.** Busca os bytes só quando o hash mudou; sem banner (ou
 * sem retrato), o cabeçalho volta a ser o de sempre na hora.
 */
async function sincronizarBanner(snapshot) {
  const chave = typeof chaveDoIcone === "function" ? chaveDoIcone() : "legado";
  const hash = snapshot?.banner_do_servidor?.hash ?? null;
  if (bannerDesenhado.chave === chave && bannerDesenhado.hash === hash) return;
  const pedido = ++pedidoDoBanner;
  bannerDesenhado.chave = chave;
  bannerDesenhado.hash = hash;
  if (!hash) {
    bannerDesenhado.uri = null;
    pintarBanner();
    return;
  }
  const guardado = urisDosBanners.get(hash);
  if (guardado) {
    bannerDesenhado.uri = guardado;
    pintarBanner();
    return;
  }
  // Enquanto os bytes não chegam, o banner da sessão anterior não fica: o
  // cabeçalho fica o de sempre por um instante, e não com a faixa de outro
  // servidor.
  bannerDesenhado.uri = null;
  pintarBanner();
  try {
    const uri = await invoke("banner_do_servidor", { hash });
    if (pedido !== pedidoDoBanner) return;
    guardarOBanner(hash, uri);
    bannerDesenhado.uri = uri;
  } catch (falha) {
    if (pedido !== pedidoDoBanner) return;
    // `Mudou`: o retrato trocou o banner no meio; o próximo quadro pede o novo.
    if (falha !== "NotConnected" && falha !== "Mudou" && !falha?.ForaDaVista) {
      console.warn("banner_do_servidor:", falha);
    }
    // Sem a imagem, o próximo retrato tenta de novo.
    bannerDesenhado.hash = null;
    bannerDesenhado.uri = null;
  }
  pintarBanner();
}

// ------------------------------------------- as Configurações do servidor

/** Um envio ou uma remoção em andamento: os dois botões esperam. */
let bannerNoAr = false;

function dizerNoBlocoDoBanner(frase, erro = false) {
  const estado = $("server-banner-estado");
  const recusa = $("server-banner-erro");
  if (!estado || !recusa) return;
  // Revelado antes de escrito: `role="alert"` não anuncia o que já estava na
  // página enquanto ela estava escondida.
  recusa.hidden = !erro || !frase;
  recusa.textContent = erro ? frase : "";
  estado.hidden = erro || !frase;
  estado.textContent = erro ? "" : frase;
}

function fraseDaRecusaDoBanner(falha) {
  if (falha && typeof falha === "object" && falha.ServidorAntigo) return FRASES_DO_BANNER.servidorAntigo;
  return fraseDaImagemDoPerfil(falha);
}

function travarBotoesDoBanner(travar) {
  bannerNoAr = travar;
  const escolher = $("server-banner-escolher");
  if (escolher) escolher.disabled = travar;
  pintarBanner();
}

/**
 * **ESCOLHER BANNER**: o seletor, o recorte 3:1 e a subida, na hora, como a
 * imagem do servidor (esta tela não tem SALVAR). Desistir em qualquer passo
 * não muda nada e solta a imagem que esperava.
 */
async function escolherBannerDoServidor() {
  if (bannerNoAr) return;
  travarBotoesDoBanner(true);
  dizerNoBlocoDoBanner(FRASES_DO_BANNER.abrindo);
  try {
    const escolhida = await invoke("escolher_banner_para_recortar");
    if (!escolhida?.escolheu) {
      dizerNoBlocoDoBanner("");
      return;
    }
    const recorte = await recortarAImagem({ lado: "Banner", ...escolhida });
    if (!recorte) {
      invoke("esquecer_imagem_a_recortar", { alca: escolhida.alca })
        .catch((falha) => console.warn("esquecer_imagem_a_recortar:", falha));
      dizerNoBlocoDoBanner("");
      return;
    }
    dizerNoBlocoDoBanner(FRASES_DO_BANNER.enviando);
    await invoke("enviar_banner_do_servidor", { alca: escolhida.alca, recorte });
    dizerNoBlocoDoBanner(FRASES_DO_BANNER.enviado);
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("banner do servidor:", falha);
    dizerNoBlocoDoBanner(fraseDaRecusaDoBanner(falha), true);
  } finally {
    travarBotoesDoBanner(false);
    $("server-banner-escolher")?.focus({ preventScroll: true });
  }
}

/** **REMOVER BANNER**: o cabeçalho volta a ser o de sempre quando o anúncio chega. */
async function removerBannerDoServidor() {
  if (bannerNoAr) return;
  travarBotoesDoBanner(true);
  try {
    await invoke("tirar_banner_do_servidor");
    dizerNoBlocoDoBanner(FRASES_DO_BANNER.removido);
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("tirar_banner_do_servidor:", falha);
    dizerNoBlocoDoBanner(fraseDaRecusaDoBanner(falha), true);
  } finally {
    travarBotoesDoBanner(false);
  }
}

/**
 * **O bloco «Banner»**, chamado por `desenharServidor` (`tela-server.js`): de
 * pé só para quem pode personalizar o servidor **e** num servidor que fala o
 * 18. A pergunta ao Rust é uma por sessão.
 */
async function desenharBannerNasConfiguracoes(snapshot) {
  desenharAparenciaPublica(snapshot);
  const bloco = $("server-banner-bloco");
  if (!bloco) return;
  if (snapshot?.may_customise_server !== true) {
    bloco.hidden = true;
    return;
  }
  const chave = typeof chaveDoIcone === "function" ? chaveDoIcone() : "legado";
  let fala = falaOBannerPorSessao.get(chave);
  if (fala === undefined) {
    try {
      fala = (await invoke("fala_o_banner")) === true;
      falaOBannerPorSessao.set(chave, fala);
    } catch (falha) {
      if (falha !== "NotConnected" && !falha?.ForaDaVista) console.warn("fala_o_banner:", falha);
      fala = false;
    }
  }
  bloco.hidden = !fala;
  if (!fala) return;
  sincronizarBanner(snapshot).catch((falha) => console.warn("banner do servidor:", falha));
  pintarBanner();
}

// ------------------------------------------- a aparência pública (ADR 0080)

/** Uma troca em andamento: o interruptor espera o retrato confirmar. */
let aparenciaNoAr = false;

/**
 * **O bloco «Aparência pública»**: de pé só para quem administra num servidor
 * 20, que é quando o retrato traz `aparencia_publica` (um booleano). O
 * interruptor segue o retrato, menos enquanto uma troca está no ar. A página
 * não oferece a troca (`ponte-web.js`): o bloco fica escondido nela.
 */
function desenharAparenciaPublica(snapshot) {
  const bloco = $("server-aparencia-bloco");
  const chave = $("server-aparencia-publica");
  if (!bloco || !chave) return;
  const publica = snapshot?.aparencia_publica;
  const mostra =
    typeof publica === "boolean" &&
    snapshot?.may_customise_server === true &&
    !(typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI);
  bloco.hidden = !mostra;
  if (!mostra || aparenciaNoAr) return;
  chave.checked = publica;
  chave.disabled = false;
  $("server-aparencia-estado").textContent = publica
    ? FRASES_DA_APARENCIA_PUBLICA.mostrando
    : FRASES_DA_APARENCIA_PUBLICA.escondida;
}

async function trocarAparenciaPublica() {
  const chave = $("server-aparencia-publica");
  const estado = $("server-aparencia-estado");
  if (!chave || aparenciaNoAr) return;
  const publica = chave.checked;
  aparenciaNoAr = true;
  chave.disabled = true;
  estado.textContent = FRASES_DA_APARENCIA_PUBLICA.trocando;
  try {
    await invoke("definir_aparencia_publica", { publica });
    // A confirmação é o retrato seguinte (`AparenciaPublicaDefinida`).
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("definir_aparencia_publica:", falha);
    chave.checked = !publica;
    estado.textContent =
      falha && typeof falha === "object" && falha.ServidorAntigo
        ? FRASES_DA_APARENCIA_PUBLICA.servidorAntigo
        : FRASES_DA_APARENCIA_PUBLICA.recusada;
  } finally {
    aparenciaNoAr = false;
    chave.disabled = false;
  }
}

/** Os textos e os botões, uma vez. */
function prepararBlocoDoBanner() {
  const escolher = $("server-banner-escolher");
  const tirar = $("server-banner-tirar");
  if (!escolher || !tirar) return;
  $("server-banner-regra").textContent = FRASES_DO_BANNER.regra;
  escolher.textContent = FRASES_DO_BANNER.escolher;
  tirar.textContent = FRASES_DO_BANNER.remover;
  escolher.addEventListener("click", () => { escolherBannerDoServidor(); });
  tirar.addEventListener("click", () => { removerBannerDoServidor(); });
  pintarBanner();
  const aparencia = $("server-aparencia-publica");
  if (aparencia) {
    $("server-aparencia-titulo").textContent = FRASES_DA_APARENCIA_PUBLICA.titulo;
    $("server-aparencia-explicacao").textContent = FRASES_DA_APARENCIA_PUBLICA.explicacao;
    $("server-aparencia-rotulo").textContent = FRASES_DA_APARENCIA_PUBLICA.rotulo;
    aparencia.addEventListener("change", () => { trocarAparenciaPublica(); });
  }
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", prepararBlocoDoBanner, { once: true });
} else {
  prepararBlocoDoBanner();
}

// Quem vê mudou os efeitos dos outros: o banner do cabeçalho de novo.
document.addEventListener("seele:efeitos-dos-outros", () => pintarBanner());
