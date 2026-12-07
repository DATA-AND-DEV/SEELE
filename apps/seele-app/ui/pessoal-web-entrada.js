// Integra a conversa por link sem criar uma sessão fictícia de servidor.
//
// **Só na página** (ADR 0068). A conversa direta é o caminho entre duas
// páginas, a dois: o celular da 1.0 é só a página, e duas pessoas sem o app
// precisam conversar. No app a conversa pessoal é a sala pessoal, com o motor
// nativo, e este arquivo não se instala nele: o app não registra caixa de
// chamada direta, não a disca e não a atende (o guarda
// `a_casca_nativa_nao_registra_caixa_de_chamada_direta`).
"use strict";

function instalarConversasPessoaisWeb() {
  const entrada = document.getElementById("boot-conversa-pessoal");
  if (!entrada) return;
  let servico = null, preparando = null, voz = null, preparandoVoz = null, tela = null, par = null;
  let geracao = 0, geracaoDaRecepcao = 0, geracaoDaMidia = 0, microfone = false, abrindoMicrofone = false;
  /** A captura pedida no gesto de chamar ou atender: o par a liga quando chega. */
  let capturaDoGesto = null;
  let apelidoDaConversa = "";
  // A mesma frase da sala (`frases.js`, carregado antes deste script).
  const FRASE_DO_MICROFONE_FECHADO = FRASE_DO_SO_OUVINDO;
  /** O texto técnico de uma falha, curto, para ir entre parênteses depois da frase para gente. */
  const tecnicoCurto = (erro) => String(erro?.message || erro || "erro").slice(0, 80);
  let diagnosticoDaConexao = null;
  let fase = "livre", linkDeEntrada = null, conviteNoServico = null, recebendoCodigo = true;
  let estadoDoCodigoDireto = { estado: "Subindo" }, criandoLink = false, preparoDoConvite = null;
  const viva = () => ["procurando", "tocando", "chamando", "conectando", "dentro"].includes(fase);
  const vista = criarVistaDaConversaPessoal({ acoes: {
    voltar() { terminar(); vista.fechar(); entrada.focus(); },
    async criar(apelido) {
      apelidoDaConversa = apelido;
      vista.limpar({ preservarOperacao: true }); linkDeEntrada = null; conviteNoServico = null; preparoDoConvite = null;
      criandoLink = true;
      try {
        const atual = await obterServico();
        const convite = await atual.criarConvite({ apelido });
        if (atual === servico) vista.convite(convite);
      } finally { criandoLink = false; }
    },
    async chamar(apelido) {
      apelidoDaConversa = apelido;
      abrirAudioNoGesto();
      const vez = geracao, preparo = preparoDoConvite;
      // O clique conserva o gesto para a saída, mas o convite só pode ser
      // usado depois da recepção inicial e da leitura do link terminarem.
      if (preparo) await preparo.pronto;
      if (vez !== geracao || preparo !== preparoDoConvite) return;
      const atual = await obterServico();
      if (vez !== geracao || preparo !== preparoDoConvite) return;
      if (atual !== conviteNoServico && linkDeEntrada && atual.ler().estado === "livre") {
        atual.abrirConvite(linkDeEntrada); conviteNoServico = atual;
      }
      if (atual !== servico) return;
      vista.limpar({ preservarOperacao: true });
      return atual.chamar({ apelido });
    },
    atender: () => { abrirAudioNoGesto(); return servico?.atender({ apelido: nomeLocal() }); },
    recusar: () => servico?.recusar(),
    encerrar: terminar,
    enviarTexto: texto => {
      if (!servico || fase !== "dentro") throw new Error("Conversa encerrada");
      return servico.enviarTexto(texto);
    },
    async copiar(link) {
      if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(link);
      else {
        const campo = vista.elemento.querySelector(".pessoal-web-link");
        campo.focus(); campo.select();
        vista.falha("Selecione e copie o link.");
      }
    },
    async microfone() {
      if (!voz || !par || fase !== "dentro") throw new Error("Áudio ainda está abrindo");
      if (microfone || abrindoMicrofone) { fecharMicrofone(); return; }
      const estaVoz = voz, estePar = par, vez = geracaoDaMidia;
      abrindoMicrofone = true;
      try {
        // A instância já está preparada; a captura nasce no gesto do botão.
        const captura = estaVoz.ligar();
        // As duas operações têm dono desde o início, inclusive se o IPC falhar
        // enquanto o seletor de microfone ainda estiver aberto.
        void captura.catch(() => {});
        await Promise.all([captura, invocarNaPonte("focar_voz", {})]);
        if (vez !== geracaoDaMidia || par !== estePar || voz !== estaVoz || fase !== "dentro") {
          if (voz !== estaVoz) await estaVoz.desligar();
          return;
        }
        // Falhas de captura/codificação invalidam a geração no callback;
        // ligar não depende de respostas do medidor do AudioWorklet.
        estaVoz.mudo(false); estaVoz.modo(2);
        estaVoz.entrar(estePar.enlace.transporteDaVoz, estePar.meta.papel === "quem-liga" ? 1 : 2);
        microfone = true; vista.microfone(true);
        void selecaoDaSaida.restaurar();
      } catch (erro) {
        // Invalida uma captura pendente sem desligar a reprodução do par nem
        // atingir uma tentativa mais nova que use a mesma instância de voz.
        if (voz === estaVoz && vez === geracaoDaMidia) fecharMicrofone();
        throw erro;
      } finally { if (voz === estaVoz && vez === geracaoDaMidia) abrindoMicrofone = false; }
    },
    compartilhar: () => {
      if (!tela || fase !== "dentro") throw new Error("Tela ainda está abrindo");
      // A câmera no ar não é a tela: COMPARTILHAR TELA a troca pela tela.
      return tela.noAr && !tela.camera ? tela.parar() : tela.compartilhar();
    },
    // A câmera, no lugar da tela. As recusas do sistema saem com a frase
    // delas (negada, sem câmera, ocupada), e não com a genérica.
    camera: async () => {
      if (!tela || fase !== "dentro") throw new Error("Tela ainda está abrindo");
      if (tela.noAr && tela.camera) return tela.parar();
      try { await tela.ligarCamera(); }
      catch (erro) {
        const dita = new Error((erro?.name && erro.name !== "Error" ? fraseDaFalhaDaCamera(erro) : erro.message).replace("\n", " "));
        dita.capacidadeAusente = true;
        throw dita;
      }
    },
    podeLigarCamera: () => typeof temCameraParaCodificar === "function" && temCameraParaCodificar(),
    trocarTela: () => {
      if (!tela || fase !== "dentro") throw new Error("Conversa encerrada");
      return tela.compartilhar();
    },
    saida: id => selecaoDaSaida.selecionar(id),
    podeCompartilhar: () => typeof temCapturaParaCodificar === "function" && temCapturaParaCodificar(),
  } });
  document.body.append(vista.elemento);
  const selecaoDaSaida = criarSelecaoDaSaidaPessoal({
    aplicar: id => {
      if (!voz || fase !== "dentro") throw new Error("Conversa encerrada");
      return voz.trocarSaida(id);
    },
    aoEstado: estado => vista.saida(estado),
  });
  const atualizarSaidas = () => void selecaoDaSaida.atualizar();
  navigator.mediaDevices?.addEventListener?.("devicechange", atualizarSaidas);
  atualizarSaidas();

  function fecharMicrofone() {
    const tinhaCaptura = microfone || abrindoMicrofone;
    ++geracaoDaMidia;
    microfone = false; abrindoMicrofone = false;
    vista.microfone(false);
    // desligar invalida imediatamente uma permissão/getUserMedia pendente.
    if (voz) { voz.mudo(true); if (tinhaCaptura) voz.calarMicrofone(); }
  }
  function soltarMidia(guardarVoz = false) {
    fecharMicrofone();
    if (!guardarVoz) { selecaoDaSaida.invalidar(); void voz?.desligar().catch(() => {}); voz = null; preparandoVoz = null; capturaDoGesto = null; }
    par = null;
    if (tela) tela.fechar();
    tela = null; vista.palco.replaceChildren(); vista.palco.hidden = true;
  }
  async function prepararVoz(atual) {
    if (voz) return voz;
    if (preparandoVoz) return preparandoVoz;
    const vez = geracaoDaMidia;
    const promessa = (async () => {
      const { bytes } = await carregarOWasmDaPagina();
      if (vez !== geracaoDaMidia || atual !== servico) return null;
    const criada = criarVozDoNavegador({ wasm: atual.wasm, bytesDoWasm: bytes, aoAcontecer(evento) {
      if (voz !== criada) return;
      if (evento.tipo === "audio-fechado") { microfone = false; vista.microfone(false); }
      if (evento.tipo === "falha" && ["codificador", "captura", "reprodução"].includes(evento.onde)) {
        fecharMicrofone(); vista.falha("O áudio parou. Tente ligar o microfone de novo.");
      }
    } });
    voz = criada;
      return criada;
    })().finally(() => { if (preparandoVoz === promessa) preparandoVoz = null; });
    preparandoVoz = promessa;
    return promessa;
  }
  /**
   * **Entrar na chamada pede o microfone** (0.19): no gesto de chamar ou
   * atender nascem a saída E a captura, e não no toque do botão do microfone,
   * que no celular ficava para depois e a pessoa entrava sem falar. A captura
   * fica muda até o par chegar (`receberPar`), que a liga. Um microfone que
   * não abre não fecha a escuta: a pessoa ouve, e a tela diz que não é ouvida.
   */
  function abrirAudioNoGesto() {
    // Com a voz pronta, a captura nasce dentro do gesto, que é o que o
    // navegador do celular exige. Sem ela (a página acabou de abrir, ou a
    // conversa anterior acabou de fechar), ESPERA por ela em vez de desistir:
    // até a 1.1.0 esta função voltava aqui com uma frase que a própria
    // abertura da tela apagava, e quem ligava conectava mudo sem saber.
    const aberta = voz ? voz.ligar() : abrirAVozQueAindaNasce();
    capturaDoGesto = aberta;
    void aberta.then(() => { if (fase === "dentro") return selecaoDaSaida.restaurar(); }).catch(erro => {
      if (capturaDoGesto === aberta) capturaDoGesto = null;
      // Trocada por outra tentativa ou pela saída: quem a trocou é que fala.
      if (erro?.vozTrocada) return;
      vista.falha(erro?.etapaDaVoz === "microfone" ? FRASE_DO_MICROFONE_FECHADO : `Não deu para ouvir a ligação. Recarregue a página e tente de novo. (Detalhe: ${tecnicoCurto(erro)}.)`);
    });
  }
  async function abrirAVozQueAindaNasce() {
    const pronta = voz ?? await prepararVoz(servico ?? await obterServico());
    if (!pronta || pronta !== voz) throw Object.assign(new Error("a voz foi trocada antes de abrir"), { vozTrocada: true });
    return pronta.ligar();
  }
  /** Liga o microfone do gesto quando o par chega, se ele abriu. */
  async function ligarMicrofoneDoGesto(estaVoz, enlace, meta, vez) {
    const captura = capturaDoGesto;
    capturaDoGesto = null;
    if (!captura) return;
    try { await captura; } catch { return; }
    if (vez !== geracaoDaMidia || voz !== estaVoz || par?.enlace !== enlace || microfone) return;
    estaVoz.mudo(false); estaVoz.modo(2);
    estaVoz.entrar(enlace.transporteDaVoz, meta.papel === "quem-liga" ? 1 : 2);
    microfone = true; vista.microfone(true);
  }
  async function receberPar(enlace, meta, minhaGeracao) {
    soltarMidia(true);
    if (!enlace || minhaGeracao !== geracao) return;
    const atual = servico, vez = geracaoDaMidia;
    par = { enlace, meta };
    // Aceitar a conversa cede a voz do servidor, sem fechar sua sessão/chat.
    await invocarNaPonte("focar_voz", {});
    if (minhaGeracao !== geracao || vez !== geracaoDaMidia || servico !== atual || par?.enlace !== enlace) return;
    const preparada = await prepararVoz(atual);
    if (!preparada || vez !== geracaoDaMidia || par?.enlace !== enlace) return;
    preparada.mudo(true);
    preparada.entrar(enlace.transporteDaVoz, meta.papel === "quem-liga" ? 1 : 2);
    void selecaoDaSaida.restaurar();
    void ligarMicrofoneDoGesto(preparada, enlace, meta, vez);
    tela = criarCompartilhamentoPessoalWeb({ servico: atual, transporte: enlace.tela,
      palco: vista.palco, enviarControle: controle => atual.enviarControle(controle),
      telaCheiaNativa: null,
      aoEstado: (estado, detalhe) => {
        if (estado === "transmitindo" || estado === "parada") {
          vista.compartilhando(estado === "transmitindo", { camera: Boolean(tela?.camera), midia: tela?.midia ?? null });
        }
        if (estado === "erro") vista.falha(detalhe || "Não foi possível abrir o compartilhamento.");
      } });
  }
  function terminar() {
    preparoDoConvite = null;
    soltarMidia();
    if (fase === "recebendo" && !recebendoCodigo) void servico?.revogarConvite().catch(() => {});
    else servico?.encerrar();
    // A caixa pessoal continua alcançável enquanto a página está aberta.
    if (recebendoCodigo && servico) {
      globalThis.alertasSonoros?.notarFase(fase, "encerrada");
      fase = "encerrada"; vista.estado({ estado: fase });
      // **O serviço fica, e a voz também.** `soltarMidia` acabou de soltá-la, e
      // o serviço só avisa «encerrada» (que a refaz) quando havia conversa:
      // fechar a tela depois que ela acabou deixava a página sem voz, e a
      // ligação seguinte saía com o microfone fechado (medido em 13/11/2026).
      void prepararVoz(servico).catch(() => {});
      return;
    }
    // Uma operação de criação ainda em voo não pode instalar um convite depois
    // de sair. Os callbacks da geração antiga deixam de alcançar esta tela.
    ++geracao;
    servico?.destruir(); servico = null; preparando = null;
    globalThis.alertasSonoros?.notarFase(fase, "encerrada");
    fase = "encerrada"; vista.estado({ estado: fase });
    entrada.textContent = "Conversar por link";
  }
  /**
   * A frase de uma conversa que o transporte encerrou. Quem já estava dentro
   * perdeu a conexão; quem ainda conectava não achou caminho, e a conta dos
   * candidatos de cada lado (o `diagnostico` do enlace, que chega antes do
   * estado) diz de que lado a rede fechou.
   */
  function porQueAConexaoAcabou(faseAnterior, apelidoDoPar) {
    const frases = FRASES_DA_CONVERSA_DIRETA;
    if (["dentro", "reconectando"].includes(faseAnterior)) return frases.caiu;
    const d = diagnosticoDaConexao;
    if (!d || !String(d.motivo || d.etapa || "").includes("ice")) return frases.semCombinar;
    const quantos = tipos => Object.values(tipos || {}).reduce((soma, n) => soma + n, 0);
    if (!quantos(d.candidatosLocais)) return frases.semCaminhoDaqui;
    if (!quantos(d.candidatosRemotos)) return frases.semCaminhoDeLa(String(apelidoDoPar || "").trim());
    return frases.semCaminho;
  }
  async function obterServico() {
    if (servico) return servico;
    if (preparando) return preparando;
    const vez = geracao;
    const promessa = (async () => {
      const faltam = [["conexão direta", typeof RTCPeerConnection === "function"], ["WebAssembly", typeof WebAssembly === "object"],
        ["envio de voz", typeof AudioEncoder === "function"], ["recebimento de voz", typeof AudioDecoder === "function"],
        ["saída de som", typeof AudioContext === "function" && typeof AudioWorkletNode === "function"],
        ["microfone", typeof navigator.mediaDevices?.getUserMedia === "function"]].filter(([, existe]) => !existe).map(([nome]) => nome);
      if (faltam.length) {
        const erro = new Error(`Este navegador não consegue fazer ligações de voz. Abra no Chrome, Edge, Firefox ou Safari atualizados (falta: ${faltam.join(", ")}).`);
        erro.capacidadeAusente = true; throw erro;
      }
      return criarServicoDeChamadasWeb({
      aoDiagnostico(diagnostico) {
        if (vez === geracao) diagnosticoDaConexao = JSON.parse(JSON.stringify(diagnostico));
      },
      lerPerfil: (codigo, publica) => typeof lerPerfilPessoalWeb === "function" ? lerPerfilPessoalWeb(codigo, publica) : null,
      async obterPerfil(apelido) {
        let retrato = null;
        try {
          const local = await invocarNaPonte("meu_retrato", {});
          if (typeof retratoParaChamadaPessoal === "function") retrato = await retratoParaChamadaPessoal(local);
        } catch { /* O retrato é opcional. */ }
        return { apelido, retrato };
      },
      async aoPerfil(perfil) {
        if (vez !== geracao) return;
        if (typeof guardarPerfilPessoalWeb === "function") await guardarPerfilPessoalWeb(perfil);
      },
      aoRecepcao(estado) {
        if (vez !== geracao) return;
        if (estado.estado === "registrada") anunciarSala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: null });
        else if (estado.estado === "indisponivel") anunciarSala({ estado: "Falhou", motivo: "NaoSubiu" });
        else if (estado.estado === "desligada") anunciarSala({ estado: "Desligada" });
        else anunciarSala({ estado: "Subindo" });
      },
      aoEstado(estado) {
        if (vez !== geracao || (estado.estado === "recebendo" && !criandoLink)) return;
        if (fase === "encerrada" && ["tocando", "chamando"].includes(estado.estado)) vista.limpar();
        globalThis.alertasSonoros?.notarFase(fase, estado.estado);
        // A notificação do sistema da ligação que chega: o único ponto da conversa por link que a chama.
        globalThis.notificacaoDoSistema?.notarFase(fase, estado);
        const faseAnterior = fase;
        fase = estado.estado; vista.estado(estado);
        // Acabou sem ninguém desligar: a tela diz por quê (`FRASES_DA_CONVERSA_DIRETA`).
        if (fase === "encerrada" && estado.motivo === "conexao") vista.falha(porQueAConexaoAcabou(faseAnterior, estado.apelido));
        if (fase === "tocando") vista.abrir({ apelido: nomeLocal() });
        entrada.textContent = viva() ? "Voltar à conversa" : "Conversar por link";
        if (fase === "encerrada") { soltarMidia(); if (servico) void prepararVoz(servico).catch(() => {}); }
        if (fase === "tocando" && servico) void prepararVoz(servico).catch(() => {});
      },
      aoTexto(texto) {
        if (vez !== geracao) return;
        vista.texto(texto);
        // Com a aba escondida a mensagem do par não tem outro jeito de chamar.
        if (texto?.de === "par" && document.hidden) globalThis.alertasSonoros?.tocar("mensagem");
      },
      aoPar(enlace, meta) {
        if (vez !== geracao) { enlace?.abortar(); return; }
        void receberPar(enlace, meta, vez).catch(() => {
          if (vez === geracao) { soltarMidia(); vista.falha("Não foi possível preparar o áudio ou a tela."); }
        });
      },
      aoControle(controle) { if (vez === geracao) tela?.receberControle(controle); },
    });
    })().then(async criado => {
      if (vez !== geracao) { criado.destruir(); throw new DOMException("Cancelada", "AbortError"); }
      servico = criado;
      await prepararVoz(criado);
      return criado;
    }).finally(() => { if (preparando === promessa) preparando = null; });
    preparando = promessa;
    return promessa;
  }
  async function abrir(link = null) {
    if (viva()) { vista.abrir(); if (link) vista.falha("Encerre a conversa atual antes de abrir outro convite."); return; }
    if (servico && !recebendoCodigo) terminar();
    vista.limpar(); fase = "livre";
    linkDeEntrada = link; conviteNoServico = null; preparoDoConvite = null;
    vista.abrir({ porConvite: Boolean(link), apelido: apelidoDaConversa || document.getElementById("boot-perfil-nome")?.textContent?.replace(/^—$/, "") || "" });
    if (link) {
      const vez = geracao, preparo = { pronto: null };
      preparoDoConvite = preparo;
      preparo.pronto = (async () => {
        const atual = await obterServico();
        await preferenciaInicial;
        if (recebendoCodigo) await atual.receberPorCodigo({ apelido: nomeLocal() });
        if (vez !== geracao || preparo !== preparoDoConvite || atual !== servico) return;
        atual.abrirConvite(link); conviteNoServico = atual;
      })();
      try { await preparo.pronto; }
      catch (erro) { if (vez === geracao && preparo === preparoDoConvite) { if (!viva()) vista.estado({ estado: "encerrada" }); vista.falha((erro?.capacidadeAusente || erro?.origemDoConviteInvalida) ? erro.message : viva() ? "Encerre a ligação atual antes de abrir outro convite." : "Este convite é inválido ou expirou. Peça um novo link."); } }
    }
  }
  function tomarFragmento() {
    const { hash, href } = location;
    if (!hash.startsWith("#chamada/")) return;
    history.replaceState(history.state, "", href.slice(0, -hash.length));
    void abrir(hash);
  }
  const nomeLocal = () => apelidoDaConversa || String(document.getElementById("boot-perfil-nome")?.textContent || "").replace(/^—$/, "").trim() || "Pessoa";
  // **Tenta de novo sozinha** (2.0.7, pedido do coordenador): parada a
  // recepção pelo código (o ponto de encontro fora do alcance, ou as três
  // tentativas de `chamada-web.js` gastas), a página volta a tentar de 60 em
  // 60 s, e na hora em que a rede volta ou a aba volta a ficar visível, para
  // ninguém precisar do «Tentar receber de novo». É o mesmo caminho do botão.
  const ESPERA_PARA_RECEBER_DE_NOVO_MS = 60000;
  let receberDeNovo = null;
  function tentarReceberDeNovoSozinha() {
    clearTimeout(receberDeNovo);
    receberDeNovo = null;
    if (!recebendoCodigo || estadoDoCodigoDireto?.estado !== "Falhou") return;
    void window.seelePessoalWeb.receber(true).catch(() => { /* Já anunciou Falhou, e reagendou. */ });
  }
  window.addEventListener("online", tentarReceberDeNovoSozinha);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") tentarReceberDeNovoSozinha();
  });
  function anunciarSala(estado) {
    clearTimeout(receberDeNovo);
    receberDeNovo = estado?.estado === "Falhou" && recebendoCodigo
      ? setTimeout(tentarReceberDeNovoSozinha, ESPERA_PARA_RECEBER_DE_NOVO_MS)
      : null;
    estadoDoCodigoDireto = estado;
    document.dispatchEvent(new CustomEvent("seele:estado-pessoal-direto", { detail: estado }));
    estadoPessoalDaPonte = estado;
    emitirNaPonte("seele://sala", estado);
  }
  window.seelePessoalWeb = Object.freeze({
    diagnostico: () => diagnosticoDaConexao && JSON.parse(JSON.stringify(diagnosticoDaConexao)),
    get estadoDaSala() { return estadoDoCodigoDireto; },
    async chamarCodigo({ codigo, apelido } = {}) {
      if (apelido) apelidoDaConversa = apelido;
      abrirAudioNoGesto();
      vista.abrir({ apelido: apelido || nomeLocal() }); vista.limpar();
      try { return await (await obterServico()).chamarCodigo({ codigo, apelido: apelido || nomeLocal() }); }
      catch (erro) {
        // **Ninguém atende por este código** (a caixa não existe no ponto):
        // quem chamou decide o que dizer. É o recuo de um código sem sala
        // (`recuarParaAConversaDireta`), e a frase que orienta é a da sala.
        if (erro.status === 404 || String(erro.message).endsWith("SemRegistro")) {
          vista.fechar(); return { ausente: true };
        }
        vista.falha(`Não foi possível ligar. Tente de novo daqui a pouco (${tecnicoCurto(erro)}).`); throw erro;
      }
    },
    atender: () => { abrirAudioNoGesto(); return servico?.atender({ apelido: nomeLocal() }); }, recusar: () => servico?.recusar(), encerrar: terminar,
    async receber(receber) {
      const vez = ++geracaoDaRecepcao;
      recebendoCodigo = Boolean(receber);
      // Desliga já, mesmo enquanto a preferência durável ainda é gravada.
      const revogacao = receber ? null : servico?.revogarConvite();
      void revogacao?.catch(() => {});
      anunciarSala({ estado: receber ? "Subindo" : "Desligada" });
      try {
        await preferenciaDeReceberPessoalWeb(receber);
        if (vez !== geracaoDaRecepcao) return;
        if (!receber) {
          await revogacao;
          if (vez === geracaoDaRecepcao) anunciarSala({ estado: "Desligada" });
          return;
        }
        const atual = await obterServico();
        if (vez !== geracaoDaRecepcao) return;
        await atual.receberPorCodigo({ apelido: nomeLocal() });
        if (vez === geracaoDaRecepcao) anunciarSala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: null });
      } catch (erro) {
        if (vez !== geracaoDaRecepcao) return;
        if (receber) anunciarSala({ estado: "Falhou", motivo: "NaoSubiu" });
        throw erro;
      }
    },
  });
  const preferenciaInicial = preferenciaDeReceberPessoalWeb();
  void preferenciaInicial.then(receber => window.seelePessoalWeb.receber(receber))
    .catch(erro => { anunciarSala({ estado: "Falhou", motivo: "NaoSubiu" }); entrada.title = String(erro.message || erro); console.warn("receber pelo código:", erro); });
  const cederAudio = () => { fecharMicrofone(); void voz?.desligar().catch(() => {}); };
  document.addEventListener("seele:foco-servidor", cederAudio);
  entrada.hidden = false;
  entrada.addEventListener("click", () => void abrir());
  if (typeof CELULAR === "object" && CELULAR) CELULAR.registrar("conversaPessoal", { abrir });
  window.addEventListener("hashchange", tomarFragmento);
  window.addEventListener("pagehide", () => { ++geracaoDaRecepcao; recebendoCodigo = false; terminar(); });
  document.addEventListener("freeze", () => { ++geracaoDaRecepcao; recebendoCodigo = false; terminar(); });
  const retomarRecepcao = () => {
    if (servico || preparando) return;
    void preferenciaDeReceberPessoalWeb()
      .then(receber => window.seelePessoalWeb.receber(receber)).catch(erro => vista.falha(`Você parou de receber ligações. Recarregue a página. (Detalhe: ${tecnicoCurto(erro)}.)`));
  };
  window.addEventListener("pageshow", retomarRecepcao);
  document.addEventListener("resume", retomarRecepcao);
  tomarFragmento();
}

// Só onde a ponte está no lugar do Tauri: a página. Ver o cabeçalho.
if (typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI) {
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", instalarConversasPessoaisWeb, { once: true });
  else instalarConversasPessoaisWeb();
}
