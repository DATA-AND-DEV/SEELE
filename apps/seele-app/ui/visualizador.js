// ------------------------------------------------- o visualizador de imagens
//
// **Clicar numa imagem da conversa abre ela inteira** (2.0.5, relato do dono no
// Windows: «não dá para clicar numa imagem e ver em tela cheia»). Uma camada
// por cima da janela inteira, com fundo escuro, a imagem ajustada à tela, zoom
// (roda, pinça, duplo clique, botões), arrastar quando ampliada, setas para as
// outras imagens do canal, SALVAR e COPIAR. Esc, o X ou um clique fora da
// imagem fecham.
//
// # O que ela mostra, e o que ela não busca
//
// Só imagens **já baixadas** — as prévias que a pessoa pediu com VER IMAGEM e
// que moram no `previas` de `tela-sessao.js`. O ADR 0027 decide que ver é
// baixar e que a busca acontece ao apertar o botão do cartão e em nenhum outro
// momento; uma seta que baixasse a imagem seguinte seria um segundo lugar de
// onde a banda de quem hospeda sai, e os guardas de `frontend.rs` cobram que
// `prever_anexo` tenha um caminho só. As setas andam entre as abertas.
//
// A figura é o mesmo `data:` que o cartão desenha, montado no Rust a partir
// dos bytes: nada novo é pedido, a CSP (`img-src 'self' data:`) não muda, e um
// GIF anima aqui como anima no cartão.
//
// # Por que uma camada da página, e não a tela cheia do sistema
//
// A tela cheia de verdade é da janela (`tela_cheia`, o cinema da chamada em
// `palco-imagem.js`), e trocar a janela inteira para ver uma foto mexeria na
// chamada que estiver no palco. A camada cobre a janela, funciona igual no
// WebKit do Mac, no WebView2 do Windows e no navegador, e o Esc dela não
// alcança o da chamada: ela é `role="dialog"`, e o Esc de `tela-chamada.js` só
// age sem diálogo à vista.

/** O estado da camada aberta, ou `null`. */
let visualizador = null;

/** Os limites do zoom, em vezes o tamanho ajustado à tela. */
const ZOOM_MINIMO = 1;
const ZOOM_MAXIMO = 8;

/** Quanto o duplo clique amplia, a partir do ajustado. */
const ZOOM_DO_DUPLO_CLIQUE = 2.5;

/**
 * As imagens do canal aberto que já têm figura, na ordem da conversa:
 * `{ anexo, nome, bytes, imagem }`. Lida na hora, e não guardada: a conversa
 * muda por baixo da camada (uma imagem nova, uma prévia que saiu do bolso).
 */
function imagensDoCanal() {
  const lista = [];
  for (const mensagem of typeof mensagens !== "undefined" ? mensagens : []) {
    const anexo = mensagem?.attachment;
    if (!anexo || anexo.expired) continue;
    const previa = typeof previas !== "undefined" ? previas.get(anexo.id) : null;
    if (!previa?.image) continue;
    lista.push({ anexo: anexo.id, nome: anexo.file_name, bytes: anexo.byte_size, imagem: previa.image });
  }
  return lista;
}

/** Monta a camada uma vez; as aberturas seguintes só a mostram. */
function camadaDoVisualizador() {
  let raiz = document.getElementById("visualizador");
  if (raiz) return raiz;
  const F = FRASES_DO_VISUALIZADOR;
  raiz = elemento("div", "visualizador");
  raiz.id = "visualizador";
  raiz.hidden = true;
  raiz.setAttribute("role", "dialog");
  raiz.setAttribute("aria-modal", "true");
  raiz.setAttribute("aria-label", F.titulo);
  // Focável sem entrar no Tab: um clique no fundo ou na figura não manda o
  // foco para o `body`, e o teclado continua falando com a camada.
  raiz.tabIndex = -1;

  const barra = elemento("div", "visualizador-barra");
  const identidade = elemento("div", "visualizador-identidade");
  identidade.append(elemento("span", "visualizador-nome"), elemento("span", "visualizador-detalhe"));
  const acoes = elemento("div", "visualizador-acoes");
  const botao = (classe, texto, rotulo, acao) => {
    const b = elemento("button", `visualizador-botao ${classe}`, texto);
    b.type = "button";
    b.dataset.acao = acao;
    if (rotulo) {
      b.setAttribute("aria-label", rotulo);
      b.title = rotulo;
    }
    return b;
  };
  const menos = botao("visualizador-menos", "−", F.diminuir, "menos");
  const escala = botao("visualizador-escala", "100%", F.ajustar, "ajustar");
  const mais = botao("visualizador-mais", "+", F.aumentar, "mais");
  const copiar = botao("visualizador-copiar", F.copiar, F.copiarRotulo, "copiar");
  const salvar = botao("visualizador-salvar", F.salvar, F.salvarRotulo, "salvar");
  const fechar = botao("visualizador-fechar", "", F.fechar, "fechar");
  fechar.append(glifo("xis", ""));
  const zoom = elemento("div", "visualizador-zoom");
  zoom.append(menos, escala, mais);
  acoes.append(zoom, copiar, salvar, fechar);
  barra.append(identidade, acoes);

  const palco = elemento("div", "visualizador-palco");
  const imagem = document.createElement("img");
  imagem.className = "visualizador-imagem";
  imagem.draggable = false;
  imagem.alt = "";
  palco.append(imagem);

  const anterior = botao("visualizador-seta visualizador-anterior", "", F.anterior, "anterior");
  anterior.append(glifo("recuar", ""));
  const proxima = botao("visualizador-seta visualizador-proxima", "", F.proxima, "proxima");
  proxima.append(glifo("avancar", ""));

  const aviso = elemento("p", "visualizador-aviso");
  aviso.setAttribute("aria-live", "polite");

  raiz.append(barra, palco, anterior, proxima, aviso);
  document.body.append(raiz);
  ligarOVisualizador(raiz);
  return raiz;
}

/**
 * Abre a camada na imagem do anexo `anexo`. Sem figura baixada para ele, não
 * abre: quem chama é o clique na própria figura, então isso só acontece se ela
 * saiu do bolso entre o desenho e o clique.
 */
function abrirVisualizador(anexo) {
  const lista = imagensDoCanal();
  const indice = lista.findIndex((item) => String(item.anexo) === String(anexo));
  if (indice < 0) return;
  const raiz = camadaDoVisualizador();
  visualizador = {
    raiz,
    anexo: lista[indice].anexo,
    escala: 1,
    x: 0,
    y: 0,
    ponteiros: new Map(),
    pinca: null,
    arrasto: null,
    focoAntes: document.activeElement,
    desceuNaFigura: false,
    arrastou: false,
  };
  raiz.hidden = false;
  document.documentElement.classList.add("com-visualizador");
  mostrarNoVisualizador(lista[indice]);
  raiz.querySelector(".visualizador-fechar").focus();
}

/** Fecha a camada e devolve o foco a quem a abriu. */
function fecharVisualizador() {
  if (!visualizador) return;
  const { raiz, focoAntes, anexo } = visualizador;
  visualizador = null;
  raiz.hidden = true;
  document.documentElement.classList.remove("com-visualizador");
  const imagem = raiz.querySelector(".visualizador-imagem");
  imagem.removeAttribute("src");
  raiz.querySelector(".visualizador-aviso").textContent = "";
  // O foco volta à figura da imagem que estava à vista — a que abriu, ou a
  // que as setas trouxeram —, e não ao que tinha o foco antes: no WebKit um
  // clique não foca o botão, e o «antes» é o `body`. Sem a figura (o cartão
  // saiu da conversa), quem tinha o foco antes, se ainda existir.
  const figura = document.querySelector(`[data-anexo-ampliar="${anexo}"]`);
  if (figura) figura.focus();
  else if (focoAntes?.isConnected) focoAntes.focus();
}

/** Põe um item da lista na camada, com o zoom ajustado. */
function mostrarNoVisualizador(item) {
  const v = visualizador;
  if (!v) return;
  const F = FRASES_DO_VISUALIZADOR;
  v.anexo = item.anexo;
  v.escala = 1;
  v.x = 0;
  v.y = 0;
  const imagem = v.raiz.querySelector(".visualizador-imagem");
  imagem.src = item.imagem;
  imagem.alt = item.nome;
  v.raiz.querySelector(".visualizador-nome").textContent = item.nome;
  v.raiz.querySelector(".visualizador-aviso").textContent = "";
  const lista = imagensDoCanal();
  const indice = lista.findIndex((outro) => String(outro.anexo) === String(item.anexo));
  const detalhe = [emBytes(item.bytes)];
  if (lista.length > 1) detalhe.push(F.posicao(indice + 1, lista.length));
  v.raiz.querySelector(".visualizador-detalhe").textContent = detalhe.join(" · ");
  v.raiz.querySelector(".visualizador-anterior").hidden = indice <= 0;
  v.raiz.querySelector(".visualizador-proxima").hidden = indice < 0 || indice >= lista.length - 1;
  aplicarOZoom();
}

/** Anda `passo` imagens (−1 ou +1) entre as abertas do canal. */
function andarNoVisualizador(passo) {
  if (!visualizador) return;
  const lista = imagensDoCanal();
  const indice = lista.findIndex((item) => String(item.anexo) === String(visualizador.anexo));
  const destino = lista[indice + passo];
  if (indice < 0 || !destino) return;
  mostrarNoVisualizador(destino);
}

/**
 * O deslocamento possível na escala atual, para a imagem ampliada não sair
 * inteira da tela: metade do que sobra de cada lado, nunca negativo.
 */
function limitesDoArrasto() {
  const v = visualizador;
  const imagem = v.raiz.querySelector(".visualizador-imagem");
  const palco = v.raiz.querySelector(".visualizador-palco");
  const largura = imagem.offsetWidth * v.escala;
  const altura = imagem.offsetHeight * v.escala;
  return {
    x: Math.max(0, (largura - palco.clientWidth) / 2),
    y: Math.max(0, (altura - palco.clientHeight) / 2),
  };
}

/** Escreve a escala e o deslocamento na imagem e nos botões. */
function aplicarOZoom() {
  const v = visualizador;
  if (!v) return;
  const limite = limitesDoArrasto();
  v.x = Math.min(limite.x, Math.max(-limite.x, v.x));
  v.y = Math.min(limite.y, Math.max(-limite.y, v.y));
  const imagem = v.raiz.querySelector(".visualizador-imagem");
  imagem.style.transform = `translate(${v.x}px, ${v.y}px) scale(${v.escala})`;
  v.raiz.dataset.ampliada = v.escala > 1.001 ? "sim" : "nao";
  v.raiz.querySelector(".visualizador-escala").textContent = `${Math.round(v.escala * 100)}%`;
  v.raiz.querySelector(".visualizador-menos").disabled = v.escala <= ZOOM_MINIMO + 0.001;
  v.raiz.querySelector(".visualizador-mais").disabled = v.escala >= ZOOM_MAXIMO - 0.001;
}

/**
 * Muda a escala para `nova`, mantendo parado o ponto da tela `(cx, cy)` — o
 * cursor, o meio da pinça, o duplo clique. Sem ponto, o meio do palco.
 */
function zoomEm(nova, cx = null, cy = null) {
  const v = visualizador;
  if (!v) return;
  const escala = Math.min(ZOOM_MAXIMO, Math.max(ZOOM_MINIMO, nova));
  const palco = v.raiz.querySelector(".visualizador-palco").getBoundingClientRect();
  const meioX = palco.left + palco.width / 2;
  const meioY = palco.top + palco.height / 2;
  const px = (cx ?? meioX) - meioX;
  const py = (cy ?? meioY) - meioY;
  const razao = escala / v.escala;
  v.x = px - (px - v.x) * razao;
  v.y = py - (py - v.y) * razao;
  v.escala = escala;
  if (escala <= ZOOM_MINIMO + 0.001) {
    v.x = 0;
    v.y = 0;
  }
  aplicarOZoom();
}

/**
 * Copia a imagem para a área de transferência, no formato padrão do canvas.
 *
 * Pelo canvas: a figura já está decodificada na camada, e um `data:` não
 * contamina o canvas. Um GIF vai como o quadro que estiver à vista — a área de
 * transferência dos sistemas não carrega animação. Onde `clipboard.write` não
 * existe ou é negado (o WKWebView do Tauri, como `camada-portaria.js` conta
 * para o texto), o caminho antigo: selecionar a figura e `execCommand`. Se os
 * dois falharem, a frase diz isso e aponta o SALVAR, em vez de fingir.
 */
async function copiarDoVisualizador() {
  const v = visualizador;
  if (!v) return;
  const F = FRASES_DO_VISUALIZADOR;
  const imagem = v.raiz.querySelector(".visualizador-imagem");
  const aviso = v.raiz.querySelector(".visualizador-aviso");
  const dizer = (frase) => {
    aviso.textContent = frase;
    anunciar(frase);
  };
  if (navigator.clipboard?.write && typeof ClipboardItem === "function") {
    try {
      // Tudo no mesmo tique do gesto (o Safari recusa a escrita depois de uma
      // espera): `toDataURL` é síncrono, e sem argumento o canvas escreve no
      // formato padrão dele. O tipo do item é o que o canvas disse que
      // escreveu, e não uma lista de tipos desta página — essa lista mora em
      // `seele-core::preview` (o guarda de `frontend.rs`).
      const canvas = document.createElement("canvas");
      canvas.width = imagem.naturalWidth;
      canvas.height = imagem.naturalHeight;
      canvas.getContext("2d").drawImage(imagem, 0, 0);
      const url = canvas.toDataURL();
      const tipo = url.slice(5, url.indexOf(";"));
      const binario = atob(url.slice(url.indexOf(",") + 1));
      const bytes = new Uint8Array(binario.length);
      for (let i = 0; i < binario.length; i += 1) bytes[i] = binario.charCodeAt(i);
      const blob = new Blob([bytes], { type: tipo });
      await navigator.clipboard.write([new ClipboardItem({ [tipo]: blob })]);
      dizer(F.copiada);
      return;
    } catch (falha) {
      console.warn("copiar a imagem pela área de transferência:", falha);
    }
  }
  try {
    const selecao = getSelection();
    const faixa = document.createRange();
    faixa.selectNode(imagem);
    selecao.removeAllRanges();
    selecao.addRange(faixa);
    const copiou = document.execCommand("copy");
    selecao.removeAllRanges();
    if (copiou) {
      dizer(F.copiada);
      return;
    }
  } catch (falha) {
    console.warn("copiar a imagem pelo comando antigo:", falha);
  }
  dizer(F.naoCopiou);
}

/** Os ouvintes da camada, ligados uma vez. */
function ligarOVisualizador(raiz) {
  const palco = raiz.querySelector(".visualizador-palco");
  const imagem = raiz.querySelector(".visualizador-imagem");

  raiz.addEventListener("click", (evento) => {
    const v = visualizador;
    if (!v) return;
    const botao = evento.target.closest("button[data-acao]");
    if (botao) {
      const acao = botao.dataset.acao;
      if (acao === "fechar") fecharVisualizador();
      else if (acao === "anterior") andarNoVisualizador(-1);
      else if (acao === "proxima") andarNoVisualizador(1);
      else if (acao === "mais") zoomEm(v.escala * 1.5);
      else if (acao === "menos") zoomEm(v.escala / 1.5);
      else if (acao === "ajustar") zoomEm(1);
      else if (acao === "copiar") copiarDoVisualizador();
      else if (acao === "salvar" && typeof salvarAnexo === "function") salvarAnexo(Number(v.anexo));
      return;
    }
    // **Clique fora da imagem fecha** — no fundo, e não na figura, na barra
    // nem depois de um arrasto. Quem decide é onde o ponteiro **desceu**, e
    // não o alvo do `click`: com a captura do ponteiro no palco, o `click` de
    // um toque na figura chega com o palco como alvo, e fechava a camada.
    const desceuNaFigura = v.desceuNaFigura;
    v.desceuNaFigura = false;
    const arrastou = v.arrastou;
    v.arrastou = false;
    if (desceuNaFigura || arrastou || evento.target === imagem) return;
    if (evento.target === palco || evento.target === raiz) fecharVisualizador();
  });

  // No palco, e não na figura: com a captura do ponteiro, o `dblclick` chega
  // com o palco como alvo. Vale o duplo clique **sobre** a imagem.
  palco.addEventListener("dblclick", (evento) => {
    if (!visualizador) return;
    const r = imagem.getBoundingClientRect();
    const naFigura = evento.clientX >= r.left && evento.clientX <= r.right
      && evento.clientY >= r.top && evento.clientY <= r.bottom;
    if (!naFigura) return;
    evento.preventDefault();
    if (visualizador.escala > 1.001) zoomEm(1);
    else zoomEm(ZOOM_DO_DUPLO_CLIQUE, evento.clientX, evento.clientY);
  });

  // A roda amplia em volta do cursor; a pinça do trackpad chega como roda com
  // `ctrlKey` (Chromium, WebView2 e o WebKit dos dois), com passos menores.
  palco.addEventListener("wheel", (evento) => {
    if (!visualizador) return;
    evento.preventDefault();
    const fator = Math.exp(-evento.deltaY * (evento.ctrlKey ? 0.01 : 0.0025));
    zoomEm(visualizador.escala * fator, evento.clientX, evento.clientY);
  }, { passive: false });

  // O gesto de pinça do Safari (`gesturechange`), que não vira roda no WebKit
  // de toque; só existe ali.
  let escalaNoGesto = 1;
  palco.addEventListener("gesturestart", (evento) => {
    evento.preventDefault();
    escalaNoGesto = visualizador?.escala ?? 1;
  });
  palco.addEventListener("gesturechange", (evento) => {
    evento.preventDefault();
    if (visualizador) zoomEm(escalaNoGesto * evento.scale, evento.clientX, evento.clientY);
  });

  // Arrastar (um ponteiro, com a imagem ampliada) e pinçar (dois, no toque).
  palco.addEventListener("pointerdown", (evento) => {
    const v = visualizador;
    if (!v || evento.button > 0) return;
    // Um gesto novo começa limpo: uma pinça ou um arrasto que acabou sem
    // `click` (o toque solta fora) não pode engolir o clique seguinte.
    if (v.ponteiros.size === 0) {
      v.desceuNaFigura = evento.target === imagem;
      v.arrastou = false;
    }
    v.ponteiros.set(evento.pointerId, { x: evento.clientX, y: evento.clientY });
    try {
      palco.setPointerCapture(evento.pointerId);
    } catch {
      // Um ponteiro que o navegador não acompanha (sintético) não captura; o
      // arrasto segue pelos eventos do palco.
    }
    if (v.ponteiros.size === 2) {
      const [a, b] = [...v.ponteiros.values()];
      v.pinca = { distancia: Math.hypot(a.x - b.x, a.y - b.y), escala: v.escala };
      v.arrasto = null;
    } else if (v.ponteiros.size === 1 && v.escala > 1.001) {
      v.arrasto = { x: evento.clientX, y: evento.clientY, ox: v.x, oy: v.y };
    }
  });
  palco.addEventListener("pointermove", (evento) => {
    const v = visualizador;
    if (!v || !v.ponteiros.has(evento.pointerId)) return;
    v.ponteiros.set(evento.pointerId, { x: evento.clientX, y: evento.clientY });
    if (v.pinca && v.ponteiros.size === 2) {
      const [a, b] = [...v.ponteiros.values()];
      const distancia = Math.hypot(a.x - b.x, a.y - b.y);
      if (v.pinca.distancia > 0) zoomEm(v.pinca.escala * (distancia / v.pinca.distancia), (a.x + b.x) / 2, (a.y + b.y) / 2);
      v.arrastou = true;
      return;
    }
    if (v.arrasto) {
      const dx = evento.clientX - v.arrasto.x;
      const dy = evento.clientY - v.arrasto.y;
      if (Math.abs(dx) + Math.abs(dy) > 3) v.arrastou = true;
      v.x = v.arrasto.ox + dx;
      v.y = v.arrasto.oy + dy;
      aplicarOZoom();
    }
  });
  const soltar = (evento) => {
    const v = visualizador;
    if (!v) return;
    v.ponteiros.delete(evento.pointerId);
    if (v.ponteiros.size < 2) v.pinca = null;
    if (v.ponteiros.size === 0) v.arrasto = null;
  };
  palco.addEventListener("pointerup", soltar);
  palco.addEventListener("pointercancel", soltar);

  // O teclado: Esc fecha, as setas andam, + e − ampliam, 0 ajusta, e o Tab
  // fica dentro da camada (`aria-modal`).
  // No documento, e na captura: o foco pode estar no `body` depois de um
  // clique, e o Esc tem de chegar aqui antes de qualquer outro ouvinte.
  document.addEventListener("keydown", (evento) => {
    const v = visualizador;
    if (!v) return;
    // A confirmação do SALVAR (`#moderar`) abre por cima desta camada e tem o
    // Esc dela.
    if (document.querySelector("#moderar:not([hidden])")) return;
    if (evento.key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      fecharVisualizador();
    } else if (evento.key === "ArrowLeft") {
      evento.preventDefault();
      andarNoVisualizador(-1);
    } else if (evento.key === "ArrowRight") {
      evento.preventDefault();
      andarNoVisualizador(1);
    } else if (evento.key === "+" || evento.key === "=") {
      evento.preventDefault();
      zoomEm(v.escala * 1.5);
    } else if (evento.key === "-") {
      evento.preventDefault();
      zoomEm(v.escala / 1.5);
    } else if (evento.key === "0") {
      evento.preventDefault();
      zoomEm(1);
    } else if (evento.key === "Tab") {
      const alvos = [...raiz.querySelectorAll("button:not([hidden]):not([disabled])")];
      if (alvos.length === 0) return;
      const primeiro = alvos[0];
      const ultimo = alvos[alvos.length - 1];
      if (evento.shiftKey && document.activeElement === primeiro) {
        evento.preventDefault();
        ultimo.focus();
      } else if (!evento.shiftKey && document.activeElement === ultimo) {
        evento.preventDefault();
        primeiro.focus();
      } else if (!raiz.contains(document.activeElement)) {
        evento.preventDefault();
        primeiro.focus();
      }
    }
  }, true);

  // A janela mudou de tamanho: o ajustado é outro, e o deslocamento é refeito.
  addEventListener("resize", () => {
    if (visualizador) aplicarOZoom();
  });
}

/**
 * **A camada não sobrevive à conversa que a abriu**: sair da sessão, trocar de
 * canal ou de servidor fecha. Chamado a cada desenho da conversa; barato
 * quando fechada.
 */
function conferirOVisualizador() {
  if (!visualizador) return;
  const ainda = imagensDoCanal().some((item) => String(item.anexo) === String(visualizador.anexo));
  if (!ainda) fecharVisualizador();
}
