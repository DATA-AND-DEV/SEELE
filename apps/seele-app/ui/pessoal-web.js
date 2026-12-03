// Vista da conversa pessoal. As ações vêm do serviço autenticado; esta tela
// não cria identidades, não interpreta SDP e não imita um Snapshot de servidor.
"use strict";

// Guarda somente a preferência desta aba; nunca pede microfone para listar saídas.
function criarSelecaoDaSaidaPessoal({ aplicar, aoEstado, midia = navigator.mediaDevices,
  suportada = typeof HTMLMediaElement !== "undefined" && typeof HTMLMediaElement.prototype.setSinkId === "function",
  armazenamento = (() => { try { return sessionStorage; } catch { return null; } })() }) {
  const chave = "seele.pessoal.saida";
  let preferida = "", atual = "", aparelhos = [], geracao = 0, revisao = 0, indisponivel = false;
  try { preferida = armazenamento?.getItem(chave) || ""; } catch {}
  const nativa = suportada && typeof midia?.selectAudioOutput === "function";
  const guardar = id => { preferida = id; try { if (id) armazenamento?.setItem(chave, id); else armazenamento?.removeItem(chave); } catch {} };
  const anunciar = () => aoEstado({ disponivel: suportada && (nativa || aparelhos.length > 0), nativa,
    aparelhos: aparelhos.map(a => ({ ...a })), id: atual, indisponivel,
    nome: indisponivel ? "Saída indisponível" : aparelhos.find(a => a.id === atual)?.nome || (atual ? "Dispositivo escolhido" : "Sistema") });
  async function atualizar() {
    const vez = ++revisao;
    let lista = [];
    try { if (suportada) lista = await midia?.enumerateDevices?.() || []; } catch {}
    if (vez !== revisao) return;
    aparelhos = lista.filter(a => a.kind === "audiooutput" && a.deviceId && !["default", "communications"].includes(a.deviceId))
      .filter((a, i, todos) => todos.findIndex(b => b.deviceId === a.deviceId) === i)
      .map((a, i) => ({ id: a.deviceId, nome: a.label || `Saída ${i + 1}` }));
    if (atual && !aparelhos.some(a => a.id === atual)) {
      // O dispositivo removido não recebe mais áudio; devolve à rota do sistema.
      const vez = ++geracao;
      try { await aplicar(""); indisponivel = false; } catch { indisponivel = true; }
      if (vez !== geracao) return;
      atual = ""; guardar("");
    }
    if (preferida && !aparelhos.some(a => a.id === preferida)) guardar("");
    anunciar();
  }
  async function selecionar(id) {
    if (!suportada) return;
    const vez = ++geracao;
    let escolhido = id;
    // Chamada somente pelo clique explícito; nunca por restauração/devicechange.
    if (id === undefined) {
      if (!nativa) return;
      let dispositivo;
      try { dispositivo = await midia.selectAudioOutput({ deviceId: preferida }); }
      catch (erro) { if (["NotAllowedError", "AbortError"].includes(erro.name)) return; throw erro; }
      escolhido = dispositivo.deviceId;
      if (typeof escolhido !== "string" || !escolhido) throw new Error("Saída não disponível");
      if (escolhido === "default") escolhido = "";
      if (vez !== geracao) return;
      if (escolhido && !aparelhos.some(a => a.id === escolhido)) {
        aparelhos.push({ id: escolhido, nome: dispositivo.label || "Dispositivo escolhido" });
      }
    } else if (id !== "" && !aparelhos.some(a => a.id === id)) throw new Error("Saída não disponível");
    if (vez !== geracao) return;
    try { await aplicar(escolhido); }
    catch (erro) { if (vez === geracao) anunciar(); throw erro; }
    if (vez !== geracao) return;
    atual = escolhido; indisponivel = false; guardar(escolhido); anunciar();
  }
  async function restaurar() {
    const vez = geracao;
    await atualizar();
    if (vez !== geracao) return;
    if (preferida) {
      try { await selecionar(preferida); }
      catch { /* Sem permissão atual, conserva apenas a preferência para outro gesto. */ }
    }
  }
  function invalidar() { ++geracao; ++revisao; atual = ""; indisponivel = false; anunciar(); }
  return { atualizar, selecionar, restaurar, invalidar };
}

function criarVistaDaConversaPessoal({ acoes, documento = document }) {
  const no = (tag, classe, texto = "") => {
    const el = documento.createElement(tag);
    el.className = classe;
    el.textContent = texto;
    return el;
  };
  const desenhos = { "Saída de áudio": "fone", VOLTAR: "recuar", "Entrar na conversa": "avancar", "Criar conversa": "avancar", "Copiar link": "anexo", ATENDER: "fone", RECUSAR: "sair", ENVIAR: "avancar", "Ligar microfone": "microfone", "Desligar microfone": "microfone", "Compartilhar tela": "tela", "Parar compartilhamento": "tela", "Trocar tela": "trocar", "Sair da conversa": "xis", CANCELAR: "sair", "Encerrar convite": "sair",
    // A câmera tem o desenho dela: sem esta linha o botão caía no `avancar`, a seta de «entrar».
    [FRASES_DA_CAMERA.pessoalLigar]: "camera", [FRASES_DA_CAMERA.pessoalDesligar]: "camera" };
  const rotular = (el, texto) => {
    if (el.getAttribute("aria-label") === texto && el.querySelector(".glifo")) return;
    el.setAttribute("aria-label", texto);
    const icone = texto === "Ligar microfone" ? glifoComEstado("microfone", true) : glifo(desenhos[texto] || "avancar");
    const curto = { "Ligar microfone": "Microfone", "Desligar microfone": "Microfone", "Compartilhar tela": "Tela", "Parar compartilhamento": "Parar tela", "Sair da conversa": "Sair",
      // No celular a palavra sob o círculo é o nome da coisa, como no microfone: o estado
      // quem diz é o `aria-pressed` (o anel laranja), e o rótulo inteiro segue no `aria-label`.
      [FRASES_DA_CAMERA.pessoalLigar]: FRASES_DA_CAMERA.rotulos.camera, [FRASES_DA_CAMERA.pessoalDesligar]: FRASES_DA_CAMERA.rotulos.camera,
      "Trocar tela": "Trocar", "Saída de áudio": "Saída" };
    // Em janela larga o botão diz o rótulo inteiro (o canvas); em janela estreita, o curto.
    el.replaceChildren(icone, no("span", "pessoal-web-botao-texto", curto[texto] || texto), no("span", "pessoal-web-botao-longo", texto));
  };
  const botao = (texto, acao, principal = false, local = false) => {
    const el = no("button", principal ? "botao" : "botao-fantasma", texto);
    el.type = "button";
    rotular(el, texto);
    el.addEventListener("click", () => local ? acao() : executar(acao));
    return el;
  };
  const raiz = no("section", "pessoal-web");
  raiz.id = "conversa-pessoal-web";
  raiz.hidden = true;
  raiz.tabIndex = -1;
  raiz.setAttribute("aria-label", "Conversa pessoal");
  const topo = no("header", "pessoal-web-topo");
  const titulo = no("h1", "pessoal-web-titulo", "Conversa pessoal");
  const voltar = botao("Voltar", () => acoes.voltar());
  const assinatura = no("div", "pessoal-web-assinatura");
  const marca = no("img", "pessoal-web-marca");
  marca.src = "marca-simbolo.svg"; marca.alt = "SEELE";
  // A pastilha de «conversa conectada» e o tempo de conversa ficam ao lado do
  // título; as duas são desenho (aria-hidden): quem anuncia é o `estado`.
  const estadoNoTopo = no("span", "pessoal-web-estado-topo"); estadoNoTopo.setAttribute("aria-hidden", "true");
  const tempo = no("span", "pessoal-web-tempo"); tempo.setAttribute("aria-hidden", "true");
  assinatura.append(marca, titulo, estadoNoTopo, tempo);
  topo.append(assinatura, voltar);
  const corpo = no("div", "pessoal-web-corpo");
  const palco = no("div", "pessoal-web-palco");
  const centro = no("div", "pessoal-web-centro");
  const estado = no("p", "pessoal-web-estado", "Converse por um link.");
  estado.setAttribute("role", "status");
  const nomeRotulo = no("label", "pessoal-web-nome", "Seu nome");
  const nome = no("input", "");
  nome.autocomplete = "nickname";
  nome.required = true;
  nomeRotulo.append(nome);
  const entrar = botao("Entrar na conversa", () => {
    if (!nome.reportValidity()) return;
    return acoes.chamar(nome.value.trim());
  }, true);
  const criar = botao("Criar conversa", () => {
    if (!nome.reportValidity()) return;
    return acoes.criar(nome.value.trim());
  }, true);
  const convite = no("div", "pessoal-web-convite");
  const link = no("input", "pessoal-web-link");
  link.readOnly = true;
  link.setAttribute("aria-label", "Link da conversa");
  const copiar = botao("Copiar link", () => acoes.copiar(link.value), true);
  convite.append(link, copiar);
  const atender = botao("Atender", () => acoes.atender(), true);
  const recusar = botao("Recusar", () => acoes.recusar());
  const conviteAcoes = no("div", "pessoal-web-acoes");
  conviteAcoes.append(criar, entrar, atender, recusar);
  const participantes = no("div", "pessoal-web-participantes");
  participantes.setAttribute("aria-label", "Participantes");
  function cartao() {
    const el = no("div", "pessoal-web-participante");
    const inicial = no("span", "pessoal-web-inicial"); inicial.setAttribute("aria-hidden", "true");
    const nome = no("strong", "pessoal-web-participante-nome");
    const papel = no("span", "pessoal-web-participante-papel");
    el.append(inicial, nome, papel); participantes.append(el);
    return { el, inicial, nome, papel };
  }
  const meuCartao = cartao(), outroCartao = cartao();
  const entradaTitulo = no("h2", "pessoal-web-entrada-titulo", "Conversa pessoal");
  const secaoRotulo = no("span", "pessoal-web-secao-rotulo", "Criar uma conversa");
  secaoRotulo.setAttribute("aria-hidden", "true");
  centro.append(entradaTitulo, secaoRotulo, estado, participantes, nomeRotulo, convite, conviteAcoes);
  const tela = no("div", "pessoal-web-tela");
  tela.setAttribute("aria-label", "Tela compartilhada");
  tela.hidden = true;
  palco.append(centro, tela);
  const chat = no("section", "pessoal-web-chat");
  chat.setAttribute("aria-label", "Chat da conversa");
  const mensagens = no("ol", "pessoal-web-mensagens");
  mensagens.setAttribute("role", "log");
  mensagens.setAttribute("aria-label", "Mensagens");
  mensagens.setAttribute("aria-relevant", "additions");
  const form = no("form", "pessoal-web-escrever");
  const texto = no("textarea", "pessoal-web-texto");
  texto.rows = 2;
  texto.maxLength = 2000;
  texto.placeholder = "Escreva uma mensagem";
  texto.setAttribute("aria-label", "Mensagem");
  const enviar = no("button", "botao", "Enviar");
  enviar.type = "submit";
  rotular(enviar, "Enviar");
  form.append(texto, enviar);
  form.addEventListener("submit", event => {
    event.preventDefault();
    if (!texto.value.trim() || enviar.disabled) return;
    const rascunho = texto.value;
    const conversa = geracaoDaConversa;
    executar(async () => {
      await acoes.enviarTexto(rascunho);
      if (conversa === geracaoDaConversa && texto.value === rascunho) texto.value = "";
    });
  });
  texto.addEventListener("keydown", event => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      form.requestSubmit();
    }
  });
  const chatTitulo = no("h2", "pessoal-web-chat-titulo", "Chat da conversa");
  chat.append(chatTitulo, mensagens, form);
  corpo.append(palco, chat);
  const rodape = no("footer", "pessoal-web-rodape");
  const mic = botao("Ligar microfone", () => acoes.microfone());
  mic.setAttribute("aria-pressed", "false");
  let telaNoAr = false;
  const compartilhar = botao("Compartilhar tela", () => acoes.compartilhar());
  // A câmera, no lugar da tela: uma imagem por vez também aqui. As frases são
  // de `frases.js` (`FRASES_DA_CAMERA`), e a prévia vem da própria mídia.
  let cameraNoAr = false;
  const camera = botao(FRASES_DA_CAMERA.pessoalLigar, () => acoes.camera());
  camera.setAttribute("aria-pressed", "false");
  const previa = documento.createElement("video");
  previa.className = "pessoal-web-previa";
  previa.muted = true; previa.playsInline = true; previa.hidden = true;
  previa.setAttribute("aria-label", FRASES_DA_CAMERA.previa);
  const trocarTela = botao("Trocar tela", () => acoes.trocarTela());
  const saida = botao("Saída de áudio", () => {
    painelDaSaida.hidden = !painelDaSaida.hidden;
    saida.setAttribute("aria-expanded", String(!painelDaSaida.hidden));
    if (!painelDaSaida.hidden) listaDaSaida.focus();
  }, false, true);
  saida.classList.add("pessoal-web-saida");
  const nomeDaSaida = no("span", "pessoal-web-saida-nome");
  saida.append(nomeDaSaida);
  saida.setAttribute("aria-expanded", "false");
  const painelDaSaida = no("div", "pessoal-web-painel-saida");
  painelDaSaida.hidden = true;
  painelDaSaida.id = "pessoal-web-saidas";
  saida.setAttribute("aria-controls", painelDaSaida.id);
  const rotuloDaSaida = no("label", "", "Saída de áudio");
  const listaDaSaida = no("select", "");
  listaDaSaida.setAttribute("aria-label", "Saída de áudio");
  rotuloDaSaida.append(listaDaSaida);
  listaDaSaida.addEventListener("change", () => executar(() => acoes.saida(listaDaSaida.value)));
  const escolherSaida = botao("Escolher dispositivo", () => acoes.saida());
  painelDaSaida.append(rotuloDaSaida, escolherSaida);
  painelDaSaida.addEventListener("keydown", evento => {
    if (evento.key === "Escape") { painelDaSaida.hidden = true; saida.setAttribute("aria-expanded", "false"); saida.focus(); }
  });
  let estadoDaSaida = { disponivel: false };
  const desligar = botao("Sair da conversa", () => acoes.encerrar());
  const erro = no("p", "pessoal-web-erro");
  erro.setAttribute("role", "alert");
  erro.hidden = true;
  rodape.append(mic, compartilhar, camera, trocarTela, saida, desligar);
  raiz.append(topo, corpo, previa, erro, rodape, painelDaSaida);
  // Em janela larga a barra de ações mora no painel do palco, no pé dele (o
  // canvas); na estreita ela segue sob os painéis, como a mão alcança.
  const janelaLarga = (documento.defaultView ?? window).matchMedia("(min-width: 701px) and (min-height: 501px)");
  const acomodarARodape = () => { if (janelaLarga.matches) palco.append(rodape); else raiz.insertBefore(rodape, painelDaSaida); };
  janelaLarga.addEventListener?.("change", acomodarARodape);
  acomodarARodape();
  let retrato = { estado: "livre" };
  let recebido = false;
  let nomeDoPar = "";
  let ocupado = false;
  let operacao = 0;
  let geracaoDaConversa = 0;
  const ids = new Set();
  function limparHistorico() {
    ++geracaoDaConversa;
    nomeDoPar = ""; ids.clear(); mensagens.replaceChildren(); texto.value = "";
  }
  const frases = {
    livre: "Nova conversa.", recebendo: "Aguardando chamada.",
    procurando: "Procurando pelo código…", chamando: "Chamando…", tocando: "Quer entrar na conversa.",
    conectando: "Conectando…", reconectando: "Reconectando…",
    dentro: "Conversa conectada", encerrada: "Conversa encerrada",
  };
  // O tempo de conversa: conta desde que a fase virou «dentro», só enquanto ela dura.
  let inicioDaConversa = 0, relogio = 0;
  const duracao = (ms, comHoras) => {
    const total = Math.max(0, Math.floor(ms / 1000));
    const dois = n => String(n).padStart(2, "0");
    const m = `${dois(Math.floor(total / 60) % 60)}:${dois(total % 60)}`;
    return comHoras ? `${dois(Math.floor(total / 3600))}:${m}` : m;
  };
  function tiqueTaque() { tempo.textContent = inicioDaConversa ? duracao(Date.now() - inicioDaConversa, true) : ""; }
  function marcarOTempo(dentro) {
    if (dentro && !inicioDaConversa) { inicioDaConversa = Date.now(); relogio = setInterval(tiqueTaque, 1000); tiqueTaque(); }
    if (!dentro && inicioDaConversa) { inicioDaConversa = 0; clearInterval(relogio); relogio = 0; tiqueTaque(); }
  }
  function desenhar() {
    const fase = retrato.estado;
    const dentro = fase === "dentro";
    marcarOTempo(dentro);
    estadoNoTopo.textContent = dentro ? frases.dentro : "";
    entradaTitulo.hidden = !["livre", "encerrada", "recebendo"].includes(fase);
    secaoRotulo.hidden = !["livre", "encerrada"].includes(fase);
    raiz.dataset.fase = fase;
    const iniciais = texto => texto.trim().split(/\s+/u).filter(Boolean).slice(0, 2).map(p => Array.from(p)[0]).join("").toUpperCase();
    meuCartao.nome.textContent = nome.value.trim() || "Você";
    meuCartao.inicial.textContent = iniciais(nome.value) || "—";
    meuCartao.papel.textContent = "Você";
    outroCartao.nome.textContent = nomeDoPar;
    outroCartao.inicial.textContent = iniciais(nomeDoPar);
    outroCartao.papel.textContent = dentro ? "Na conversa" : fase === "tocando" ? "Quer entrar" : "Conectando…";
    outroCartao.el.hidden = !nomeDoPar;
    participantes.hidden = !["dentro", "conectando", "reconectando", "tocando"].includes(fase);
    estado.textContent = fase === "tocando" && retrato.apelido
      ? `${retrato.apelido} está chamando.` : frases[fase] ?? "Aguardando…";
    const podeEntrar = fase === "livre" || fase === "encerrada";
    nomeRotulo.hidden = !podeEntrar;
    criar.hidden = !podeEntrar || recebido;
    entrar.hidden = !podeEntrar || !recebido;
    convite.hidden = fase !== "recebendo" || !link.value;
    atender.hidden = recusar.hidden = fase !== "tocando";
    mic.hidden = compartilhar.hidden = camera.hidden = !dentro;
    camera.disabled = ocupado || (!cameraNoAr && !acoes.podeLigarCamera());
    camera.title = cameraNoAr ? FRASES_DA_CAMERA.dicaDeDesligar
      : acoes.podeLigarCamera() ? FRASES_DA_CAMERA.pessoalDica
      : FRASES_DA_CAMERA.semCodificador.split("\n")[0];
    saida.hidden = !dentro || !estadoDaSaida.disponivel;
    saida.disabled = listaDaSaida.disabled = escolherSaida.disabled = ocupado;
    if (saida.hidden) { painelDaSaida.hidden = true; saida.setAttribute("aria-expanded", "false"); }
    trocarTela.hidden = !dentro || !telaNoAr;
    trocarTela.disabled = ocupado;
    compartilhar.disabled = ocupado || (!telaNoAr && !acoes.podeCompartilhar());
    compartilhar.title = telaNoAr ? "Parar de compartilhar a tela" : acoes.podeCompartilhar() ? "Compartilhar tela sem som do sistema" : "Captura de tela indisponível";
    desligar.hidden = ["livre", "encerrada"].includes(fase);
    rotular(desligar, fase === "recebendo" ? "Encerrar convite"
      : dentro ? "Sair da conversa" : "Cancelar");
    enviar.disabled = texto.disabled = !dentro || ocupado;
    for (const item of [criar, entrar, atender, recusar, copiar, mic]) item.disabled = ocupado;
    // Sair e voltar continuam disponíveis durante operações demoradas.
    chat.hidden = !dentro;
  }
  async function executar(acao) {
    const minha = ++operacao;
    ocupado = true;
    erro.hidden = true;
    desenhar();
    try { await acao(); }
    catch (erro) { if (minha === operacao) falha((erro?.capacidadeAusente === true || erro?.origemDoConviteInvalida === true) ? erro.message : "Não foi possível concluir. Tente novamente."); }
    finally { if (minha === operacao) { ocupado = false; desenhar(); } }
  }
  function falha(frase) {
    erro.textContent = frase;
    erro.hidden = false;
  }
  desenhar();
  return Object.freeze({
    elemento: raiz,
    palco: tela,
    abrir({ porConvite = false, apelido = "" } = {}) {
      recebido = porConvite;
      if (apelido.trim()) nome.value = apelido;
      raiz.hidden = false;
      desenhar();
      (retrato.estado === "livre" ? nome : raiz).focus();
    },
    estado(novo) {
      if (novo.estado === "encerrada") {
        ++operacao; ocupado = false;
        limparHistorico();
      }
      retrato = novo;
      if (typeof novo.apelido === "string") nomeDoPar = novo.apelido;
      desenhar();
    },
    convite({ link: valor }) { link.value = valor; desenhar(); },
    texto({ id, de, texto: conteudo }) {
      if (retrato.estado !== "dentro") return;
      const chave = `${de}:${id}`;
      if (ids.has(chave)) return;
      ids.add(chave);
      const item = no("li", "pessoal-web-mensagem");
      if (de === "eu") item.dataset.eu = "sim";
      item.append(no("span", "pessoal-web-hora", duracao(inicioDaConversa ? Date.now() - inicioDaConversa : 0, false)),
        no("span", "pessoal-web-autor", de === "eu" ? "Você" : retrato.apelido || "Outra pessoa"),
        no("p", "pessoal-web-conteudo", conteudo));
      mensagens.append(item);
      // A conversa não grava histórico ilimitado na memória da aba.
      if (mensagens.childElementCount > 200) { mensagens.firstElementChild.remove(); ids.delete(ids.values().next().value); }
      mensagens.scrollTop = mensagens.scrollHeight;
      desenhar();
    },
    saida(novo) {
      estadoDaSaida = novo;
      listaDaSaida.replaceChildren();
      for (const aparelho of [{ id: "", nome: "Sistema" }, ...(novo.aparelhos || [])]) {
        const opcao = no("option", "", aparelho.nome); opcao.value = aparelho.id; listaDaSaida.append(opcao);
      }
      listaDaSaida.value = novo.id || "";
      if (novo.indisponivel) listaDaSaida.selectedIndex = -1;
      escolherSaida.hidden = !novo.nativa;
      saida.title = `Saída de áudio: ${novo.nome || "Sistema"}`;
      nomeDaSaida.textContent = novo.nome || "Sistema";
      saida.setAttribute("aria-label", saida.title);
      desenhar();
    },
    microfone(ligado) {
      rotular(mic, ligado ? "Desligar microfone" : "Ligar microfone");
      mic.setAttribute("aria-pressed", String(ligado));
    },
    /**
     * O que esta ponta está mostrando: a tela, a câmera (com a mídia dela,
     * para a prévia), ou nada. Uma das duas por vez.
     */
    compartilhando(ligado, { camera: eCamera = false, midia = null } = {}) {
      telaNoAr = ligado && !eCamera; cameraNoAr = ligado && eCamera; desenhar();
      rotular(compartilhar, telaNoAr ? "Parar compartilhamento" : "Compartilhar tela"); compartilhar.setAttribute("aria-pressed", String(telaNoAr));
      rotular(camera, cameraNoAr ? FRASES_DA_CAMERA.pessoalDesligar : FRASES_DA_CAMERA.pessoalLigar); camera.setAttribute("aria-pressed", String(cameraNoAr));
      if (cameraNoAr && midia) { previa.srcObject = midia; previa.hidden = false; previa.play().catch(() => {}); }
      else { previa.pause(); previa.srcObject = null; previa.hidden = true; }
    },
    falha,
    limpar({ preservarOperacao = false } = {}) {
      // Criar/entrar limpam a conversa dentro da ação já em andamento.
      // Preservar seu dono mantém o botão bloqueado e a falha visível.
      if (!preservarOperacao) { ++operacao; ocupado = false; }
      telaNoAr = false; cameraNoAr = false;
      previa.pause(); previa.srcObject = null; previa.hidden = true;
      rotular(camera, FRASES_DA_CAMERA.pessoalLigar); camera.setAttribute("aria-pressed", "false");
      retrato = { estado: "livre" };
      limparHistorico(); link.value = "";
      tela.replaceChildren(); tela.hidden = true; erro.hidden = true;
      rotular(mic, "Ligar microfone"); mic.setAttribute("aria-pressed", "false");
      rotular(compartilhar, "Compartilhar tela"); compartilhar.setAttribute("aria-pressed", "false");
      desenhar();
    },
    fechar() { ++operacao; ocupado = false; raiz.hidden = true; link.value = ""; marcarOTempo(false); },
  });
}
