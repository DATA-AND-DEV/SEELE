// SEELE — a entrada do celular (F8, Tarefa 10).
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §2.1.
//
// A tela de início, a «ENTRAR EM <endereço>?» e a de conectar moram numa seção
// própria dentro de `#tela-boot`, no lugar da caixa do desktop: quando a sessão
// abre, o desktop esconde `#tela-boot` como sempre, e esta seção vai junto.
//
// **O comportamento é da F4** (`identidade-web.js`, a 3.4): a tela lê o objeto
// de `ler()` e chama as ações dela. Ela não vê o token, não toca na chave e não
// conecta: o ENTRAR é o `entrar(apelido)` da identidade, e quem conecta é o
// `conectar` que a criou. A tela recebe a identidade pronta (`usar`), e nada
// aqui a cria.
//
// O aceite de MODs é o do desktop (`abrirAceiteDeMods`, de camada-mods.js), com
// a mesma lista e as mesmas frases; só o ACEITAR é desviado para o
// `aceitarOsMods` da identidade, que entra de novo com o mesmo token.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  // As frases são do `frases.js` (P10): o `tests/celular.rs` confere que este
  // arquivo não escreve nenhuma.
  const PALAVRAS = FRASES_DO_CELULAR.entrada;
  const boot = document.getElementById("tela-boot");

  const corpo = h("div", { class: "cel-entrada-corpo" });
  const pe = h("div", { class: "cel-entrada-pe" });
  // Decorativa, como a marca da entrada do desktop: o título diz que tela é
  // esta. Na «Entrar em» ela é a barra de cima do protótipo, com o VOLTAR à
  // direita (`entrarEm`).
  const marca = h("div", { class: "cel-entrada-marca" }, h("img", { src: "marca-assinatura.svg", alt: "" }));
  const tela = h("section", { class: "cel-entrada", "aria-labelledby": "cel-entrada-titulo" },
    marca,
    corpo,
    pe);
  boot.append(tela);

  /**
   * **A folha da porta** (2.0.7; pedido do dono: «quando ele pede senha, ele
   * mostra como um erro … mesma coisa quando é por permissão»). A senha do
   * servidor e a espera da aprovação eram a caixa vermelha e a tela inteira da
   * «ENTRAR EM»; agora são um diálogo por cima dela, com as palavras do diálogo
   * do desktop (`#entrada-senha` e `#tela-auth`). Mora fora do `corpo`, que a
   * batida da espera troca pelo «Conectando…»: assim ela não pisca a cada
   * batida, nem perde o foco. Ver `pedirASenhaNaFolha` e `esperarNaFolha`.
   */
  const folha = h("div", {
    id: "cel-entrada-folha", class: "camada-nomear cel-entrada-folha", role: "dialog",
    "aria-modal": "true", "aria-labelledby": "cel-entrada-folha-titulo", tabindex: "-1",
  });
  folha.hidden = true;
  tela.append(folha);

  /**
   * A identidade da página (F4), e de onde vêm os servidores deste aparelho: o
   * `conhecidos()` e o `entrarNoConhecido(impressao, apelido)` dela, ordenados
   * pelo `visto`, cada um com o `podeEntrar` (os hashes guardados vencem).
   */
  let identidade = null;
  let fontes = { conhecidos: async () => [], entrarNoConhecido: null };
  let desenho = 0;
  let telasAntesDoLink = null;

  /** Troca o que a tela mostra; o título leva o foco, e o teclado não sobe sozinho. */
  function mostrar(conteudo, acoes) {
    delete tela.dataset.inicio;
    delete tela.dataset.tipo;
    delete tela.dataset.desfecho;
    desenho += 1;
    marca.querySelector(".cel-entrada-voltar")?.remove();
    corpo.replaceChildren(...conteudo.flat(Infinity).filter(Boolean));
    pe.replaceChildren(...acoes.filter(Boolean));
    pe.hidden = acoes.filter(Boolean).length === 0;
    corpo.scrollTop = 0;
    const titulo = corpo.querySelector("#cel-entrada-titulo");
    // Com a folha aberta, o foco é dela: o que muda atrás (o «Conectando…» de
    // uma batida da espera) não o leva para baixo do véu.
    if (titulo && boot.contains(document.activeElement) && folha.hidden) titulo.focus({ preventScroll: true });
  }

  const titulo = (...filhos) => h("h1", { id: "cel-entrada-titulo", class: "cel-entrada-titulo", tabindex: "-1" }, ...filhos);
  const rotulo = (texto) => h("span", { class: "rotulo", text: texto });
  const botao = (texto, onclick, classe = "botao") => h("button", { class: `${classe} cel-entrada-acao`, type: "button", onclick }, texto);

  /** Um aviso no corpo: o estado da tentativa, ou o desfecho do ENTRAR. */
  function aviso([cabeca, texto], { erro = false, extra = null } = {}) {
    return h("div", { class: "cel-entrada-aviso", role: erro ? "alert" : "status", "data-tipo": erro ? "erro" : null },
      h("p", { class: "cel-entrada-aviso-titulo", text: cabeca }),
      h("p", { class: "cel-entrada-nota", text: texto }),
      extra);
  }

  /** A data do link, em DD/MM, no relógio deste aparelho. */
  function dia(segundos) {
    const d = new Date(segundos * 1000);
    return `${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")}`;
  }

  /**
   * A impressão inteira, em dezesseis grupos de quatro, quatro por fileira: é o
   * que se compara a olho com a que quem hospeda lê no SEELE dele. Quem escuta
   * a tela ouve os grupos em ordem, e não 64 letras corridas.
   */
  function impressaoEmGrupos(impressao) {
    const grupos = String(impressao).toUpperCase().match(/.{1,4}/g) ?? [];
    return h("span", { class: "cel-entrada-impressao", role: "text", "aria-label": grupos.join(" ") },
      grupos.map((g) => h("span", { "aria-hidden": "true", text: g })));
  }

  /** O apelido deste aparelho, o mesmo que a entrada do desktop mostra. */
  function apelidoDoAparelho() {
    const nome = document.getElementById("boot-perfil-nome")?.textContent.trim() ?? "";
    return nome === "—" ? "" : nome;
  }

  // O BAIXAR O APP DO SEELE é o mesmo da lista de O QUE O CELULAR NÃO FAZ.
  const PALAVRAS_DO_APP = FRASES_DO_CELULAR.ajustes.baixar;

  // -------------------------------------------------------- a tela de início

  /**
   * SERVIDORES DESTE APARELHO, cada um com ENTRAR (o ato explícito: daqui se
   * entra sem a «ENTRAR EM»), e COLAR UM LINK. O teclado só sobe com o toque
   * no COLAR.
   */
  async function inicio(desfecho = null) {
    const minha = desenho;
    const f = PALAVRAS.inicio;
    let lista = [];
    try {
      lista = await fontes.conhecidos();
    } catch (falha) {
      console.warn("celular-entrada, conhecidos:", falha);
    }
    if (minha !== desenho) return;
    const linhas = lista.length
      ? h("ul", { class: "cel-entrada-servidores" }, lista.map((s) => h("li", {},
        h("button", {
          class: "cel-entrada-servidor", type: "button",
          onclick: () => entrarNoConhecido(s),
          disabled: fontes.entrarNoConhecido ? null : true,
        },
        h("span", { class: "cel-entrada-servidor-texto" },
          // Sem nome ainda (ele chega no primeiro retrato), o endereço é o
          // título, e não se repete embaixo.
          h("span", { class: "cel-entrada-servidor-nome", text: s.nome || s.endereco }),
          h("span", { class: "cel-entrada-nota", text: [s.nome && s.endereco, s.versaoDoServidor && f.servidor(s.versaoDoServidor), s.visto && dia(s.visto / 1000)].filter(Boolean).join(" · ") })),
        // Com os hashes guardados vencidos, o toque diz por que não entra.
        h("span", { class: "rotulo", text: s.podeEntrar === false ? f.linkVencido : f.entrar })))))
      : h("p", { class: "cel-entrada-nota", text: f.vazio });
    mostrar([
      titulo(f.titulo),
      desfecho?.erro && aviso(fraseDoDesfecho(desfecho), { erro: true, extra: testeDeConexaoPara(desfecho) }),
      avisoDaOrigemNova(),
      linhas,
      h("p", { class: "cel-entrada-fora" }, rotulo(f.hospedarRotulo), f.hospedar,
        h("a", { class: "cel-baixar", href: PAGINA_DO_APP, target: "_blank", rel: "noopener", text: PALAVRAS_DO_APP })),
    // `() => colar()`: o `onclick` entrega o EVENTO, e `colar(recusa)` o tomaria
    // pela frase de recusa (`aviso(evento)` lançava, e o toque não fazia nada).
    ], [botao(f.conversar, () => CELULAR.ajudante("conversaPessoal")?.abrir()),
      botao(f.colar, () => colar(), "botao-fantasma")]);
    tela.dataset.inicio = "";
  }

  /**
   * O aviso do endereço novo: dito uma vez, até a pessoa dispensar (a escolha fica guardada na origem; sem armazenamento, ele volta, que é a
   * verdade). Está no corpo da tela, e não sobre ela: não cobre COLAR UM LINK nem os servidores.
   */
  const ORIGEM_NOVA_DITA = "seele.origem-nova-dita";
  function avisoDaOrigemNova() {
    try {
      if (localStorage.getItem(ORIGEM_NOVA_DITA)) return null;
    } catch {
      // Sem o armazenamento, o aviso aparece de novo a cada abertura.
    }
    const f = PALAVRAS.novaOrigem;
    return h("details", { class: "cel-entrada-identidade" },
      h("summary", { text: f.titulo }),
      h("p", { class: "cel-entrada-nota", text: PALAVRAS.inicio.identidade }),
      f.linhas.map((linha) => h("p", { class: "cel-entrada-nota", text: linha })),
      h("button", {
        class: "botao-fantasma", type: "button",
        onclick: () => {
          try {
            localStorage.setItem(ORIGEM_NOVA_DITA, "1");
          } catch {
            // Sem o armazenamento, ele só some desta tela.
          }
          inicio();
        },
      }, PALAVRAS.dispensar));
  }

  async function entrarNoConhecido(servidor) {
    if (!fontes.entrarNoConhecido) return;
    // O apelido que a identidade guardou com o servidor vem primeiro: o deste aparelho
    // (o perfil do desktop) é o travessão na web, e vazio apagaria o nome da conta.
    await conectando(servidor.endereco, () => fontes.entrarNoConhecido(servidor.impressao, servidor.apelido || apelidoDoAparelho()), null, servidor);
  }

  // ------------------------------------------------------- COLAR UM LINK

  function colar(recusa = null) {
    const f = PALAVRAS.inicio;
    const campo = h("input", {
      type: "url", id: "cel-entrada-link", class: "cel-entrada-campo-texto",
      autocomplete: "off", autocapitalize: "none", spellcheck: "false", inputmode: "url",
    });
    const continuar = () => abrirOLink(campo.value.trim());
    campo.addEventListener("keydown", (evento) => {
      if (evento.key === "Enter") continuar();
    });
    mostrar([
      titulo(f.colar),
      h("label", { class: "cel-entrada-campo", for: "cel-entrada-link" }, rotulo(f.campoDoLink)),
      campo,
      recusa && aviso(recusa, { erro: true }),
    ], [botao(f.continuar, continuar), botao(PALAVRAS.entrarEm.agoraNao, () => inicio(), "botao-fantasma")]);
    // Este é o toque que pede o teclado.
    campo.focus();
  }

  /**
   * O que foi colado: um link do navegador vai à «ENTRAR EM»; um endereço
   * sozinho e um `seele://` não abrem conexão no navegador, e a tela diz por
   * quê antes de abrir a tentativa.
   */
  async function abrirOLink(texto) {
    try {
      const pessoal = new URL(texto);
      if (pessoal.hash.startsWith("#chamada/") && CELULAR.ajudante("conversaPessoal")) {
        return CELULAR.ajudante("conversaPessoal").abrir(texto);
      }
    } catch { /* o analisador de convite explica a entrada inválida abaixo */ }
    if (!texto) return;
    if (!identidade) return colar(PALAVRAS.desfechos["sem-identidade"]);
    // O código de um servidor (ADR 0069), colado solto ou no convite curto
    // `seele://CÓDIGO`, abre a entrada como um link: ele entra pelo navegador.
    // Um `seele://` de um convite comum e um endereço sozinho, não.
    const doCodigo = identidade.pareceCodigoDoServidor?.(texto) ?? false;
    if (!doCodigo && /^seele:/i.test(texto)) return colar(PALAVRAS.colado.doApp);
    if (!doCodigo && !texto.includes("://") && !texto.includes("#")) return colar(PALAVRAS.colado.soEndereco);
    entrarEm(await identidade.abrir(texto));
  }

  // ---------------------------------------------------------- ENTRAR EM

  const BLOQUEIAM = ["vencido", "servidor-0.15", "incompleto", "outra-origem"];

  /**
   * A «ENTRAR EM <endereço>?». Sem nome de servidor: antes de conectar, o nome
   * seria só o que o link diz. Mostra o que se confere — o endereço, a
   * impressão inteira, a versão e até quando o link vale —, o apelido, e o
   * desfecho do último ENTRAR, quando houve um.
   */
  function entrarEm(lido, desfecho = null) {
    if (!lido) return inicio();
    const f = PALAVRAS.entrarEm;
    const estado = lido.estado;
    // O código do servidor que não abre (ADR 0069) diz a frase do motivo dele,
    // e não só «incompleto».
    const doCodigo = lido.motivo?.CodigoDoServidor;
    const doEstado = doCodigo
      ? { titulo: PALAVRAS.codigoDoServidor.titulo, corpo: fraseDoCodigoDoServidor(doCodigo) }
      : PALAVRAS.estados[estado];
    const bloqueia = BLOQUEIAM.includes(estado);
    // Um desfecho que encerrou a tentativa (o convite gasto ou vencido, a
    // recusa) não deixa ENTRAR de novo: o mesmo link não serve mais. Uma
    // recusa que passa (lotado, manutenção: `passa`, da identidade) deixa.
    const encerrou = desfecho && !["apelido-tomado", "sem-rede", "espera-de-admissao", "pede-apelido", "preparacao-expirada", "armazenamento-indisponivel", "segredo-recusado"].includes(desfecho.erro) && !desfecho.passa;

    // **A aba do navegador** (design-celular, D4): o aviso deixa de ser uma
    // caixa no meio do primeiro contato e vira uma nota depois do nome, com o
    // COPIAR O LINK e os passos de instalar dentro dela (eles saíram do pé,
    // que fica com ENTRAR e AGORA NÃO).
    const naAba = estado === "numa-aba";
    const copiarOLink = naAba && h("button", { class: "botao-fantasma cel-entrada-copiar", type: "button", onclick: async () => {
      const e = PALAVRAS.estados["numa-aba"];
      let copiou = false;
      try {
        copiou = await identidade.copiarLink();
      } catch {
        copiou = false;
      }
      const nota = corpo.querySelector(".cel-entrada-copiado") ?? h("p", { class: "cel-entrada-copiado", role: "status" });
      nota.textContent = copiou ? e.copiado : e.naoCopiou;
      copiarOLink.after(nota);
    } }, PALAVRAS.estados["numa-aba"].copiar);
    const avisoDoEstado = doEstado && aviso(
      [typeof doEstado.titulo === "function" ? doEstado.titulo(dia(lido.valeAte)) : doEstado.titulo, doEstado.corpo],
      {
        erro: bloqueia,
        extra: doEstado.passos && h("details", {},
          h("summary", { text: doEstado.comoInstalar }),
          h("ol", { class: "cel-entrada-passos" }, doEstado.passos.map((p) => h("li", { text: p }))),
          copiarOLink,
          lido.podeInstalar && botao(PALAVRAS.estados["numa-aba"].instalar, () => identidade.instalar(), "botao-fantasma")),
      });
    if (naAba && avisoDoEstado) avisoDoEstado.classList.add("cel-entrada-aviso-da-aba");

    const podeEntrar = !bloqueia && !encerrou && ["pronto", "ja-conhecido", "numa-aba"].includes(estado);
    // A ordem do protótipo: o que se lê de relance (endereço, versão, validade)
    // primeiro, e a impressão, que se confere, num cartão com a nota dentro.
    const ficha = lido.endereco && h("dl", { class: "cel-entrada-ficha" },
      h("dt", {}, rotulo(f.endereco)), h("dd", { text: lido.endereco }),
      lido.versaoDoServidor && [h("dt", {}, rotulo(f.versao)), h("dd", { text: PALAVRAS.inicio.servidor(lido.versaoDoServidor) })],
      lido.valeAte && [h("dt", {}, rotulo(f.vale)), h("dd", { text: dia(lido.valeAte) })],
      lido.impressao && [h("dt", {}, rotulo(f.impressao)), h("dd", {}, impressaoEmGrupos(lido.impressao),
        podeEntrar && h("p", { class: "cel-entrada-nota", text: f.impressaoNota }))]);
    const campo = podeEntrar && h("input", {
      type: "text", id: "cel-entrada-apelido", class: "cel-entrada-campo-texto",
      autocomplete: "nickname", autocapitalize: "none", spellcheck: "false", enterkeyhint: "go",
      "aria-invalid": desfecho?.erro === "apelido-tomado" ? "true" : null,
    });
    // O apelido tomado devolve o campo vazio e marcado; o resto, com o apelido
    // de antes, ou o deste aparelho.
    if (campo) campo.value = desfecho?.erro === "apelido-tomado" ? "" : (desfecho?.apelido ?? apelidoDoAparelho());
    let entradaIniciada = false;
    const iniciar = () => {
      if (entradaIniciada || !campo?.isConnected) return;
      entradaIniciada = true;
      entrar(lido, campo.value.trim());
    };
    // **A senha do servidor, depois de uma credencial recusada** (1.1.1; na
    // folha desde a 2.0.7). O cartão fica o de sempre, sem a caixa vermelha, e
    // a folha pede a senha por cima dele (`pedirASenhaNaFolha`).
    const pedeASenha = podeEntrar && desfecho?.erro === "segredo-recusado";
    if (campo) campo.addEventListener("keydown", (evento) => {
      if (evento.key !== "Enter" || evento.isComposing || evento.repeat) return;
      evento.preventDefault();
      iniciar();
    });

    // **Uma batida na portaria não é erro** (0.19): o pedido está na porta do
    // servidor, e esperar é o caminho de toda pessoa nova. O aviso é o laranja
    // do que se lê, e não o vermelho da falha — e sair dele pergunta antes,
    // dizendo que o pedido continua (`camada-sair-da-espera.js`).
    const naPortaria = desfecho?.erro === "espera-de-admissao";
    const sair = naPortaria ? () => perguntarAntesDeSairDaEspera("aparelho", agoraNao) : agoraNao;
    // A cabeça da espera (decisão do dono, 31/10) mora na folha desde a 2.0.7
    // (`esperarNaFolha`); o cartão atrás dela só diz aonde se está entrando.
    const avisoDoDesfecho = !naPortaria && !pedeASenha && desfecho && desfecho.erro && aviso(fraseDoDesfecho(desfecho), {
      erro: !naPortaria,
      // O motivo do servidor, quando ele tem frase; o que não tem não vai cru
      // para o corpo (design-celular, D5: aparecia `{"SemCaminho":true}`), e
      // fica em «Detalhes técnicos», fechado, para quem for ajudar.
      extra: (desfecho.erro === "recusado" && desfecho.razao !== AINDA_NAO_NO_NAVEGADOR && desfecho.razao
        && ((MOTIVOS[desfecho.razao] ?? FRASES[desfecho.razao])
          ? h("p", { class: "cel-entrada-razao", text: MOTIVOS[desfecho.razao] ?? FRASES[desfecho.razao] })
          : h("details", { class: "cel-entrada-detalhes" }, h("summary", { text: f.detalhes }),
            h("p", { class: "cel-entrada-razao", text: String(desfecho.razao) }))))
        || testeDeConexaoPara(desfecho),
    });

    // Na espera, a folha bate de novo sozinha, com o mesmo nome: o campo saiu.
    const apelidoDaEspera = desfecho?.apelido ?? apelidoDoAparelho();

    const acoes = [];
    let botaoEntrar = null;
    if (naPortaria && podeEntrar) {
      // As ações da espera são da folha; atrás dela, o cartão não tem botões.
    } else if (estado === "armazenamento-indisponivel") {
      const repetir = botao(doEstado.tentar, async () => {
        repetir.disabled = true;
        const minha = desenho;
        const relido = await identidade.reler();
        if (minha === desenho) entrarEm(relido);
      });
      acoes.push(repetir, botao(f.agoraNao, agoraNao, "botao-fantasma"));
    } else if (estado === "numa-aba" && !encerrou) {
      acoes.push(botaoEntrar = botao(f.entrar, iniciar));
      acoes.push(botao(f.agoraNao, sair, "botao-fantasma"));
    } else if (podeEntrar) {
      acoes.push(botaoEntrar = botao(f.entrar, iniciar));
      acoes.push(botao(f.agoraNao, sair, "botao-fantasma"));
    } else {
      acoes.push(botao(f.servidores, sair, "botao-fantasma"));
    }

    // **O convite do protótipo aprovado**: um cartão com a linha de cima, o
    // título e a frase de onde o servidor mora; a ficha técnica (endereço,
    // versão, validade e a identificação em dezesseis grupos) em «Detalhes
    // técnicos», fechada (decisão do agente: DESIGN-APP põe o jargão lá; a
    // identificação continua conferida pelo app, que recusa quem atender com
    // outra); a pergunta do nome e a caixa do navegador.
    const ajudaDoApelido = campo && h("p", { class: "cel-entrada-nota", id: "cel-entrada-apelido-ajuda", text: f.apelidoAjuda });
    if (ajudaDoApelido) campo.setAttribute("aria-describedby", "cel-entrada-apelido-ajuda");
    mostrar([
      h("div", { class: "cel-entrada-cartao" },
        !naPortaria && h("p", { class: "cel-entrada-sobre", text: f.sobre }),
        // O nome do servidor quando o link o traz (um servidor já visto); sem
        // ele, «Entrar no servidor»: o endereço é detalhe técnico (D-titulo).
        encerrou ? titulo(f.naoEntrou) : titulo(f.tituloDe(lido.nome)),
        // **Na espera, o formulário sai** (t6f): o nome já foi, e o que acontece
        // quando o dono aprovar é dito na folha.
        !encerrou && h("p", { class: "cel-entrada-onde", text: f.ondeMora }),
        avisoDoDesfecho,
        !naAba && avisoDoEstado,
        campo && !naPortaria && [
          h("h2", { class: "cel-entrada-pergunta", text: f.pergunta }),
          h("label", { class: "cel-entrada-campo", for: "cel-entrada-apelido" }, rotulo(f.apelido)),
          ajudaDoApelido,
          campo,
        ],
        podeEntrar && !naPortaria && (estado === "pronto" || estado === "numa-aba") && h("p", { class: "cel-entrada-nota", text: f.primeiraEntrada }),
        // Quem tem conta entra nela daqui, e a conta traz o resto (D1). Só
        // para quem está fora dela: com a conta aberta, ou ainda sendo lida,
        // a pergunta não aparece (`linhaDaContaAVista`).
        podeEntrar && !naPortaria && h("p", { class: "cel-entrada-conta", hidden: !linhaDaContaAVista() }, f.temConta, " ",
          h("button", { class: "cel-entrada-link", type: "button", onclick: () => CELULAR.ajudante("abrirConta")?.() }, f.entrarNaConta)),
        naAba && !naPortaria && avisoDoEstado,
        ficha && h("details", { class: "cel-entrada-detalhes" }, h("summary", { text: f.detalhes }), ficha),
        lido.persistencia && h("p", { class: "cel-entrada-nota", text: PALAVRAS.persistencia[lido.persistencia] })),
    ], acoes);
    marca.append(h("button", { class: "cel-entrada-voltar", type: "button", onclick: sair }, h("span", { "aria-hidden": "true", text: "‹ " }), h("span", { text: FRASES_DAS_SESSOES.voltar })));
    tela.dataset.tipo = "entrar-em";
    if (naPortaria || encerrou) tela.dataset.desfecho = naPortaria ? "espera" : "recusa";
    if (desfecho?.erro === "apelido-tomado") campo?.focus();
    // **A folha segue o desfecho** (2.0.7): a senha pedida, a espera, a recusa
    // que chega com a espera aberta, ou nada, e ela fecha.
    if (pedeASenha) {
      pedirASenhaNaFolha(lido, campo.value.trim(), desfecho);
      abridorDaFolha = botaoEntrar;
    } else if (naPortaria && podeEntrar) esperarNaFolha(lido, apelidoDaEspera, sair);
    else if (porta?.modo === "espera" && desfecho?.erro === "admissao-recusada") recusarNaFolha();
    else if (porta?.modo === "espera" && desfecho?.erro === "sem-rede") esperarNaFolha(lido, porta.apelido, porta.sair, desfecho);
    else fecharAFolha();
  }

  /**
   * **«Já tem conta no SEELE? Entrar na conta»** só para quem está fora da
   * conta: o estado é o que o alto do início leu (`estadoDaConta`, de
   * `celular-ajustes.js`), e a linha acompanha quando ele muda com o convite
   * aberto. Sem quem leia (fora da casca), a linha fica, como antes.
   */
  function linhaDaContaAVista() {
    const lido = CELULAR.ajudante("estadoDaConta")?.();
    return lido === undefined || lido === "fora";
  }
  document.addEventListener("seele:celular-conta-lida", () => {
    for (const linha of document.querySelectorAll(".cel-entrada-conta")) linha.hidden = !linhaDaContaAVista();
  });

  /**
   * A recusa da ponte enquanto a sessão pelo navegador (a 2.6 da F4) não
   * existe: o `entrar` resolve `recusado` com ela, e a tela diz que a entrada
   * pelo navegador ainda não está pronta, e não um motivo cru.
   */
  const AINDA_NAO_NO_NAVEGADOR = "AindaNaoNoNavegador";

  /**
   * O caminho de quem não entrou por causa de rede: a oferta do teste de
   * conexão (`ofertaDoTesteDeConexao`, de `base.js`, a mesma do desktop), ou
   * `null`. Só no `sem-rede`, e pelo motivo que a identidade devolveu: a
   * oferta decide pelo nome da falha, e nem toda falta de rede a tem (ver
   * `FALHAS_QUE_OFERECEM_O_TESTE_DE_CONEXAO`, em `frases.js`).
   */
  function testeDeConexaoPara(desfecho) {
    return desfecho?.erro === "sem-rede" ? ofertaDoTesteDeConexao(desfecho.motivo) : null;
  }

  function fraseDoDesfecho(desfecho) {
    if (desfecho.erro === "recusado" && desfecho.razao === AINDA_NAO_NO_NAVEGADOR) return PALAVRAS.desfechos["sem-identidade"];
    if (desfecho.erro === "recusado" && desfecho.razao && !(MOTIVOS[desfecho.razao] ?? FRASES[desfecho.razao])) return PALAVRAS.desfechos.recusadoSemFrase;
    return PALAVRAS.desfechos[desfecho.erro] ?? PALAVRAS.desfechos.recusado;
  }

  function agoraNao() {
    fecharAFolha();
    identidade?.agoraNao();
    inicio();
    if (telasAntesDoLink) {
      boot.hidden = true;
      for (const tela of telasAntesDoLink) tela.hidden = false;
      telasAntesDoLink = null;
    }
  }

  // ------------------------------------------------------- a folha da porta

  /**
   * O que a folha mostra: `{ modo: "senha" | "espera" | "recusada", lido,
   * apelido, enviada, sair, titulo, texto }`, ou `null` com ela fechada. Nada
   * aqui guarda a senha: ela é lida do campo no envio e sai dele.
   */
  let porta = null;
  /** O tique de um segundo da espera na folha, e quantos segundos faltam. */
  let contagemDaFolha = null;
  let faltamNaFolha = 0;
  /** Os controles da folha, na ordem do Tab, para o foco não sair dela. */
  let focaveisDaFolha = [];
  /**
   * O controle do cartão que abriu a folha (o ENTRAR, redesenhado com o
   * desfecho): o foco volta a ele quando a folha fecha. Sem ele (a espera, que
   * tira os botões do cartão), volta ao título do cartão.
   */
  let abridorDaFolha = null;

  function pararDeBaterNaFolha() {
    if (contagemDaFolha !== null) clearInterval(contagemDaFolha);
    contagemDaFolha = null;
  }

  function fecharAFolha() {
    pararDeBaterNaFolha();
    porta = null;
    focaveisDaFolha = [];
    const abridor = abridorDaFolha;
    abridorDaFolha = null;
    if (folha.hidden) return;
    folha.hidden = true;
    folha.replaceChildren();
    if (abridor?.isConnected && !abridor.disabled) abridor.focus({ preventScroll: true });
    else corpo.querySelector("#cel-entrada-titulo")?.focus({ preventScroll: true });
  }

  /** Desenha a caixa da folha: o título, o que vai no corpo e as ações. */
  function desenharAFolha(modo, cabeca, conteudo, acoes) {
    folha.dataset.modo = modo;
    folha.replaceChildren(h("div", { class: "nomear-caixa cel-entrada-folha-caixa" },
      h("div", { class: "nomear-cabeca" }, cabeca),
      h("div", { class: "nomear-corpo" }, conteudo, h("div", { class: "nomear-acoes" }, acoes))));
    focaveisDaFolha = acoes.filter(Boolean);
    folha.hidden = false;
  }

  const tituloDaFolha = (texto) => h("h2", { id: "cel-entrada-folha-titulo", class: "nomear-titulo", tabindex: "-1", text: texto });

  /**
   * **A senha do servidor na folha** (1.1.1; folha desde a 2.0.7). Sem tom de
   * erro na primeira vez, e o começo pelo que a entrada levou: sem segredo
   * (`levouSegredo === false`), o servidor é fechado; com um convite, ou sem
   * saber, as duas causas. A senha recusada de novo é dita aqui dentro, sem
   * fechar, e o campo volta vazio.
   */
  function pedirASenhaNaFolha(lido, apelido, desfecho) {
    const f = FRASES_DA_SENHA_NA_ENTRADA;
    // De novo só no mesmo servidor, como o `deNovo` do desktop confere o alvo.
    const deNovo = porta?.modo === "senha" && porta.enviada === true && !folha.hidden && mesmoServidor(porta.lido, lido);
    const comeco = comecoDoPedidoDaSenha(desfecho?.levouSegredo !== false, desfecho?.porta);
    const titulo = deNovo ? porta.titulo : comeco.titulo;
    const texto = deNovo ? porta.texto : comeco.texto;
    pararDeBaterNaFolha();
    porta = { modo: "senha", lido, apelido, enviada: false, titulo, texto };
    const campo = h("input", {
      type: "password", id: "cel-entrada-senha", class: "cel-entrada-campo-texto",
      autocomplete: "off", autocapitalize: "none", spellcheck: "false", enterkeyhint: "go",
      "aria-describedby": "cel-entrada-senha-erro cel-entrada-senha-nota",
      "aria-invalid": deNovo ? "true" : null,
    });
    const lembrar = h("input", { type: "checkbox", id: "cel-entrada-senha-lembrar" });
    lembrar.checked = true;
    const cancelar = h("button", { class: "botao-fantasma", type: "button", onclick: () => cancelarNaFolha() }, f.cancelar);
    const entrarComEla = h("button", { class: "nomear-confirmar", type: "button", onclick: () => enviar() }, f.entrar);
    const enviar = () => {
      if (porta?.modo !== "senha" || porta.enviada) return;
      const digitada = campo.value;
      if (digitada.trim() === "") return campo.focus();
      campo.value = "";
      porta.enviada = true;
      for (const no of [campo, lembrar, cancelar, entrarComEla]) no.disabled = true;
      entrarComEla.textContent = f.entrando;
      folha.setAttribute("aria-busy", "true");
      entrar(lido, apelido, digitada, lembrar.checked);
    };
    campo.addEventListener("keydown", (evento) => {
      if (evento.key !== "Enter" || evento.isComposing || evento.repeat) return;
      evento.preventDefault();
      enviar();
    });
    folha.setAttribute("aria-busy", "false");
    desenharAFolha("senha", tituloDaFolha(titulo), [
      h("p", { class: "entrada-senha-texto", id: "cel-entrada-folha-texto", text: texto }),
      h("label", { class: "nomear-campo", for: "cel-entrada-senha" }, rotulo(f.rotulo)),
      campo,
      deNovo && h("p", { class: "nomear-erro", id: "cel-entrada-senha-erro", role: "alert", text: f.naoAceita }),
      h("label", { class: "entrada-senha-lembrar" }, lembrar, f.lembrar),
      h("p", { class: "nota", text: f.lembrarNaPagina }),
      h("p", { class: "nota", id: "cel-entrada-senha-nota", text: f.nota }),
    ], [cancelar, entrarComEla]);
    folha.setAttribute("aria-describedby", "cel-entrada-folha-texto");
    focaveisDaFolha = [campo, lembrar, cancelar, entrarComEla];
    campo.focus();
  }

  /** Se duas leituras de link são do mesmo servidor: a impressão, ou o endereço. */
  function mesmoServidor(um, outro) {
    if (um === outro) return true;
    const chave = (l) => l?.impressao ?? l?.endereco ?? null;
    return chave(um) !== null && chave(um) === chave(outro);
  }

  /** CANCELAR da senha, e o Escape: não enquanto a senha está indo. */
  function cancelarNaFolha() {
    if (porta?.modo === "senha" && porta.enviada) return;
    fecharAFolha();
  }

  /**
   * **A espera da aprovação na folha** (ADR 0030; folha desde a 2.0.7). O
   * pedido foi enviado, falta quem cuida do servidor liberar, e a folha bate de
   * novo sozinha a cada `SEGUNDOS_ENTRE_BATIDAS` (de `tela-auth.js`, o mesmo
   * ritmo do desktop) enquanto a página está à vista, e entra quando liberarem.
   * SAIR DA ESPERA pergunta antes e diz que o pedido continua guardado
   * (`camada-sair-da-espera.js`): não há como cancelar o pedido.
   *
   * `falha` é a batida que não alcançou o servidor: a folha continua
   * esperando, e diz isso, como o «tentando de novo» do desktop.
   */
  function esperarNaFolha(lido, apelido, sair, falha = null) {
    const f = PALAVRAS.entrarEm;
    const jaAberta = porta?.modo === "espera" && !folha.hidden;
    porta = { modo: "espera", lido, apelido, sair, enviada: false };
    const repique = h("p", { class: "auth-repique cel-entrada-folha-repique", "aria-hidden": "true" });
    const sairDaEspera = h("button", { class: "botao-fantasma", type: "button", onclick: () => porta?.sair?.() }, FRASES_DA_ESPERA.sairDaEspera);
    const doFracasso = falha && fraseDoDesfecho(falha);
    desenharAFolha("espera",
      h("div", { class: "cel-entrada-espera", role: "status" },
        h("img", { class: "cel-entrada-simbolo", src: "marca-simbolo.svg", alt: "" }),
        h("span", { class: "cel-entrada-espera-rotulo", text: FRASES_DA_ESPERA.rotulo }),
        h("h2", { id: "cel-entrada-folha-titulo", class: "cel-entrada-espera-titulo", tabindex: "-1", text: FRASES_DA_ESPERA.titulo }),
        h("p", { class: "cel-entrada-espera-nota", text: FRASES_DA_ESPERA.naoEErroCelular })),
      [
        doFracasso && h("p", { class: "cel-entrada-nota cel-entrada-folha-falha", text: `${doFracasso[0]}. ${doFracasso[1]}` }),
        h("p", { class: "cel-entrada-nota cel-entrada-ao-aprovar", text: f.aoAprovar(apelido) }),
        h("ul", { class: "auth-espera-fatos" },
          h("li", { text: FRASES_DA_ESPERA.confereSozinho }),
          h("li", { text: FRASES_DA_ESPERA.guardado })),
        repique,
      ],
      [sairDaEspera]);
    folha.setAttribute("aria-busy", "false");
    folha.removeAttribute("aria-describedby");
    if (!jaAberta) sairDaEspera.focus();
    contarNaFolha(repique);
  }

  /** A contagem da folha: só com a página à vista, como a do desktop. */
  function contarNaFolha(repique) {
    pararDeBaterNaFolha();
    if (document.visibilityState !== "visible") {
      repique.textContent = PALAVRAS.esperaPausa;
      return;
    }
    faltamNaFolha = typeof SEGUNDOS_ENTRE_BATIDAS === "number" ? SEGUNDOS_ENTRE_BATIDAS : 15;
    repique.textContent = FRASES_DA_ESPERA.repique(faltamNaFolha);
    contagemDaFolha = setInterval(() => {
      faltamNaFolha -= 1;
      if (faltamNaFolha > 0) {
        repique.textContent = FRASES_DA_ESPERA.repique(faltamNaFolha);
        return;
      }
      pararDeBaterNaFolha();
      repique.textContent = FRASES_DA_SENHA_NA_ENTRADA.entrando;
      if (porta?.modo === "espera" && !porta.enviada) {
        porta.enviada = true;
        entrar(porta.lido, porta.apelido);
      }
    }, 1000);
  }

  document.addEventListener("visibilitychange", () => {
    if (porta?.modo !== "espera" || porta.enviada || folha.hidden) return;
    const repique = folha.querySelector(".cel-entrada-folha-repique");
    if (!repique) return;
    if (document.visibilityState === "visible") contarNaFolha(repique);
    else {
      pararDeBaterNaFolha();
      repique.textContent = PALAVRAS.esperaPausa;
    }
  });

  /**
   * **A recusa chega com a espera aberta**: a mesma folha diz que a entrada foi
   * recusada, e que não foi a senha nem o convite (`MOTIVOS.AdmissionDenied`),
   * com FECHAR. Atrás, o cartão já diz que não deu para entrar.
   */
  function recusarNaFolha() {
    pararDeBaterNaFolha();
    porta = { modo: "recusada" };
    const fechar = h("button", { class: "botao-fantasma", type: "button", onclick: () => fecharAFolha() }, FRASES_DA_ESPERA.fecharRecusada);
    const [houve, fazer] = String(MOTIVOS.AdmissionDenied).split("\n");
    desenharAFolha("recusada", tituloDaFolha(FRASES_DA_ESPERA.tituloRecusada), [
      h("p", { class: "entrada-senha-texto", role: "alert", text: houve }),
      fazer && h("p", { class: "nota", text: fazer }),
    ], [fechar]);
    folha.setAttribute("aria-busy", "false");
    fechar.focus();
  }

  // **O Tab de fora volta à folha** (como o diálogo do desktop, em
  // `tela-boot.js`): se o foco saiu dela por outro caminho, o próximo Tab o
  // traz de volta, ao primeiro controle, ou ao último com Shift.
  document.addEventListener("keydown", (evento) => {
    if (evento.key !== "Tab" || folha.hidden || folha.contains(document.activeElement)) return;
    const lista = focaveisDaFolha.filter((no) => no.isConnected && !no.disabled);
    if (lista.length === 0) return;
    evento.preventDefault();
    (evento.shiftKey ? lista[lista.length - 1] : lista[0]).focus();
  });

  // Escape e Tab da folha: a saída de cada modo, e o foco preso nela.
  folha.addEventListener("keydown", (evento) => {
    if (evento.key === "Escape") {
      evento.preventDefault();
      if (porta?.modo === "senha") cancelarNaFolha();
      else if (porta?.modo === "espera") porta.sair?.();
      else fecharAFolha();
      return;
    }
    if (evento.key !== "Tab") return;
    const lista = focaveisDaFolha.filter((no) => no.isConnected && !no.disabled);
    if (lista.length === 0) return;
    const primeiro = lista[0];
    const ultimo = lista[lista.length - 1];
    if (evento.shiftKey && document.activeElement === primeiro) {
      evento.preventDefault();
      ultimo.focus();
    } else if (!evento.shiftKey && document.activeElement === ultimo) {
      evento.preventDefault();
      primeiro.focus();
    }
  });

  // --------------------------------------------------------- conectando

  /**
   * A tela de conectar: a única animação da marca, a Chama que respira
   * (`cel-chama`, em `celular-entrada.css`; até a 1.2, o enlace de dois nós
   * que se desenhava pelo traço), e embaixo as etapas de hoje, que o
   * desktop escreve em `#boot-etapa` pelo `ConnectStageChanged`. Dura o tempo
   * da conexão, e só.
   */
  async function conectando(endereco, tentar, lido, conhecido = null) {
    const etapa = document.getElementById("boot-etapa");
    // A decoração não participa da entrada: uma resposta de imagem parada
    // não pode segurar persistência, chave e transporte (nem o gesto do toque).
    const simbolo = h("img", { class: "cel-entrada-simbolo-parado", src: "marca-simbolo.svg", alt: "" });
    mostrar([
      h("div", { class: "cel-entrada-conectando", "aria-busy": "true" },
        simbolo,
        // O nome do servidor, quando se sabe; sem ele, só «Entrando…»: o
        // endereço é detalhe técnico (design-celular, glossário).
        titulo(PALAVRAS.conectandoA(conhecido?.nome ?? lido?.nome ?? null)),
        etapa),
    ], []);
    const minha = desenho;
    simboloDaMarca().then((desenhado) => {
      // A tentativa pode ter terminado enquanto a imagem chegava.
      if (simbolo.isConnected) simbolo.replaceWith(desenhado);
    });
    let desfecho;
    try {
      desfecho = await tentar();
    } catch (falha) {
      desfecho = { erro: "recusado", razao: String(falha?.message ?? falha) };
    }
    if (minha !== desenho) return;
    // A etapa volta para a caixa do desktop, que é de onde ela é escrita.
    if (etapa) boot.querySelector(".boot-caixa")?.append(etapa);
    if (desfecho?.ok) {
      // A sessão abre pelo mesmo caminho do desktop (`depoisDeConectar`, em
      // tela-boot.js): a geração, o desenho e a tela de entrada, com a resposta
      // do `connect` que a identidade devolveu. Sem resposta, o contrato da
      // identidade quebrou, e a tela diz isso em vez de ficar conectando.
      if (desfecho.resposta) {
        fecharAFolha();
        telasAntesDoLink = null;
        dizerAPersistencia(desfecho.persistencia);
        return depoisDeConectar(desfecho.resposta, endereco);
      }
      desfecho = { erro: "recusado", razao: "sem-resposta" };
    }
    if (desfecho?.erro === "mods-a-aceitar") return aceite(endereco, desfecho, lido);
    if (lido) return entrarEm(identidade.ler() ?? lido, desfecho);
    // Sem apelido para entrar pela lista: a tentativa segue aberta na identidade,
    // e a «ENTRAR EM» pede o nome no campo de sempre.
    if (desfecho?.erro === "pede-apelido" && identidade.ler()) return entrarEm(identidade.ler(), desfecho);
    // O servidor da lista recusou a credencial: ele pode ter senha, e quem volta
    // por aqui não trouxe nenhuma. A tentativa segue aberta, e a «ENTRAR EM» a pede.
    if (desfecho?.erro === "segredo-recusado" && identidade.ler()) return entrarEm(identidade.ler(), desfecho);
    // A portaria de um servidor da lista (2.0.7): a mesma folha da espera, e
    // não a linha vermelha do início. A tentativa segue aberta na identidade.
    if (desfecho?.erro === "espera-de-admissao" && identidade.ler()) return entrarEm(identidade.ler(), desfecho);
    fecharAFolha();
    return inicio(conhecido && desfecho);
  }

  // ------------------------------------------- a resposta do persist() na sessão

  // A matriz (N-07) pede a resposta do `persist()` dita depois da entrada que
  // deu certo; aprovado pela orquestradora em 15/10 (itens 1 e 2). Um aviso do
  // núcleo na pilha de baixo da sessão, acima da faixa, como o de fone, que o
  // `celular-sessao.css` põe no pé: os palcos dos MODs e AJUSTES ficam acima
  // dele. A região `role="status"` existe sempre, vazia: o leitor de tela
  // anuncia o que entra numa região que ele já conhece.
  //
  // Dita na primeira entrada e quando a resposta muda, guardada na origem;
  // com o armazenamento recusado, de novo a cada entrada, que é a verdade.
  // **Dita só quando a frase apareceu inteira**: uma entrada que para no
  // aperto e volta não viu a sessão, e a próxima diz de novo. É o «negada»,
  // o único dos três em que a pessoa pode perder a identidade sem saber.
  const DITA = "seele.persistencia-dita";
  const sessao = document.getElementById("tela-sessao");
  const avisoDaPersistencia = h("div", { id: "cel-aviso-persistencia", class: "veredito", role: "status" });
  sessao.append(avisoDaPersistencia);
  let vigiaDaFrase = null;

  function jaDita() {
    try {
      return localStorage.getItem(DITA);
    } catch {
      return null;
    }
  }

  function calarAPersistencia() {
    vigiaDaFrase?.disconnect();
    vigiaDaFrase = null;
    avisoDaPersistencia.replaceChildren();
  }

  function dizerAPersistencia(resposta) {
    calarAPersistencia();
    const frase = PALAVRAS.persistencia[resposta];
    if (!frase || jaDita() === resposta) return;
    // A resposta vai ao elemento: a faixa de avisos do celular recolhe a que só informa («concedida») e deixa à vista a que alerta.
    avisoDaPersistencia.dataset.resposta = resposta;
    const texto = h("span", { class: "veredito-texto", text: frase });
    avisoDaPersistencia.append(texto, h("button", {
      class: "botao-fantasma",
      type: "button",
      onclick: () => {
        calarAPersistencia();
        sessao.focus({ preventScroll: true });
      },
    }, PALAVRAS.dispensar));
    // Inteira: a frase toda na tela, sem corte de quem a contém. Com a sessão
    // escondida (o aperto, a espera), nada se cruza, e nada é dito.
    vigiaDaFrase = new IntersectionObserver((vistas) => {
      if (!vistas.some((vista) => vista.intersectionRatio >= 1)) return;
      vigiaDaFrase.disconnect();
      vigiaDaFrase = null;
      try {
        localStorage.setItem(DITA, resposta);
      } catch {
        // Sem o armazenamento da origem, a próxima entrada diz de novo.
      }
    }, { threshold: 1 });
    vigiaDaFrase.observe(texto);
  }

  async function entrar(lido, apelido, senha = null, lembrar = false) {
    await conectando(lido.endereco, async () => ({ ...(await identidade.entrar(apelido, senha, lembrar)), apelido }), lido);
  }

  /** O símbolo inteiro, lido do arquivo da `ui/` e posto inline, para a folha poder animá-lo. */
  let simboloLido = null;
  async function simboloDaMarca() {
    if (!simboloLido) {
      try {
        const texto = await (await fetch("marca-simbolo.svg")).text();
        const svg = new DOMParser().parseFromString(texto, "image/svg+xml").documentElement;
        if (svg.nodeName !== "svg") throw new Error(svg.nodeName);
        simboloLido = document.importNode(svg, true);
        simboloLido.setAttribute("aria-hidden", "true");
        simboloLido.removeAttribute("role");
      } catch (falha) {
        console.warn("celular-entrada, marca-simbolo.svg:", falha);
        return h("img", { class: "cel-entrada-simbolo-parado", src: "marca-simbolo.svg", alt: "" });
      }
    }
    return simboloLido.cloneNode(true);
  }

  // ------------------------------------------------------- o aceite de MODs

  /**
   * O aceite do desktop, com a mesma lista e as mesmas frases. O ACEITAR é
   * desviado na captura para o `aceitarOsMods` da identidade: no navegador o
   * sim é gravado por ela, e a volta usa o token que só ela guarda. RECUSAR
   * fecha pelo caminho do desktop e encerra a tentativa.
   */
  /** O desvio do aceite aberto, para o próximo não somar outro por cima. */
  let soltarOAceite = null;

  function aceite(endereco, { mods, conjunto }, lido) {
    fecharAFolha();
    soltarOAceite?.();
    const camada = document.getElementById("mods-aceite");
    const aceitar = document.getElementById("mods-aceitar");
    let aceitou = false;
    const aoAceitar = (evento) => {
      evento.stopImmediatePropagation();
      aceitou = true;
      soltarOAceite();
      fecharAceiteDeMods();
      conectando(endereco, () => identidade.aceitarOsMods(conjunto), lido);
    };
    // RECUSAR, Escape e o toque fora fecham pelo caminho do desktop, e os três
    // dizem a mesma coisa: sair da pergunta não entra. Aqui isso encerra a
    // tentativa, venha o fechamento de onde vier.
    const observador = new MutationObserver(() => {
      if (!camada.hidden) return;
      soltarOAceite();
      if (!aceitou) agoraNao();
    });
    soltarOAceite = () => {
      aceitar.removeEventListener("click", aoAceitar, true);
      observador.disconnect();
      soltarOAceite = null;
    };
    aceitar.addEventListener("click", aoAceitar, true);
    // A «ENTRAR EM» fica embaixo do aceite, e é o que se vê quando ele fecha.
    entrarEm(identidade.ler() ?? lido);
    abrirAceiteDeMods(endereco, mods, conjunto, null);
    observador.observe(camada, { attributes: true, attributeFilter: ["hidden"] });
  }

  // ---------------------------------------- a entrada direta (D-celular-3)
  //
  // Com a impressão conferida (a chave de sempre, ou a primeira conferida pelo
  // link), a entrada diz no registro e em voz alta que a pessoa já conferiu o
  // endereço e a impressão na «ENTRAR EM», e que o navegador só abriu a conexão
  // com o certificado que o link anuncia. Desde 04/12/2026 toda entrada segue
  // direto (a tela «Entrar no servidor» saiu, `entrarNaAutenticacao`); o que a
  // casca escolhe aqui são só essas frases, e um veredito diferente fica com as
  // frases comuns.
  // A espera da portaria volta pela lista deste aparelho (`camada-sair-da-espera.js`).
  CASCA.esperaNoAparelho = true;
  CASCA.entradaDireta = (veredito) => {
    if (!(veredito === "Known" || veredito?.FirstContactVerified)) return null;
    return PALAVRAS.entradaDireta;
  };

  // A espera da portaria para quando a página sai da tela (o `visibilitychange`
  // do `tela-auth.js`), e no celular «enquanto estiver aberta» não basta: uma
  // página aberta atrás de outro app está aberta e parada. A espera diz isso.
  document.querySelector("#tela-auth .auth-espera-fatos")?.append(h("li", { class: "cel-espera-pausa", text: PALAVRAS.esperaPausa }));

  // ------------------------------------------------------------ a ligação

  CELULAR.registrar("entrada", {
    /**
     * Passa a tela para a identidade da página e mostra a entrada: a
     * «ENTRAR EM» do link da carga, quando a página veio com um, ou a tela de
     * início. `conhecidos` e `entrarNoConhecido` são os servidores deste
     * aparelho.
     */
    async usar(daPagina, { conhecidos, entrarNoConhecido, link = null } = {}) {
      identidade = daPagina;
      fontes = {
        conhecidos: conhecidos ?? (identidade.conhecidos ? () => identidade.conhecidos() : async () => []),
        entrarNoConhecido: entrarNoConhecido
          ?? (identidade.entrarNoConhecido ? (impressao, apelido) => identidade.entrarNoConhecido(impressao, apelido) : null),
      };
      // A identidade da página chega com o link da carga já aberto (a F4 o
      // abre, e a casca nunca vê o token do fragmento): a tentativa dela é a
      // «ENTRAR EM»; sem tentativa, a tela de início.
      const lido = link ? await identidade.abrir(link) : identidade.ler();
      return lido ? entrarEm(lido) : inicio();
    },
  });
  inicio();
  CASCA.oferecerLinkDoNavegador = (daPagina) => {
    if (!daPagina.ler()) return;
    // Só a vista muda. As sessões, as suas gerações e a voz continuam vivas;
    // AGORA NÃO devolve a tela que estava aberta antes do convite.
    if (boot.hidden) {
      telasAntesDoLink = [...document.querySelectorAll("section.tela")].filter((tela) => !tela.hidden);
      for (const tela of telasAntesDoLink) tela.hidden = true;
      boot.hidden = false;
    }
    soltarOAceite?.();
    fecharAceiteDeMods();
    return CELULAR.ajudante("entrada").usar(daPagina);
  };
  // **A identidade da página** é da F4 (`identidadeDaPagina()`, combinada em
  // 10/10): uma instância só, com o `.wasm` e o `conectar` da sessão pelo
  // navegador. Enquanto ela não existe na `identidade-web.js`, a tela fica na de
  // início, e o COLAR diz que a entrada pelo navegador ainda não está pronta.
  // **Remover um servidor da lista pede um segundo toque** (design-celular,
  // D13). No desktop o REMOVER some com o servidor no primeiro clique; no
  // celular ele fica colado ao cartão que entra, e um dedo que erra apaga o
  // servidor. O primeiro toque troca a palavra; o segundo, em até 4 s, aperta
  // o REMOVER do desktop de verdade. O cartão é redesenhado depois, e a troca
  // não precisa ser desfeita.
  // O nome lido do REMOVER começa pela palavra que se vê nele (WCAG 2.5.3):
  // o desktop o chama de «Esquecer …», e a lista é redesenhada inteira.
  const listaDoInicio = document.getElementById("boot-servidores-lista");
  const nomearOsRemover = () => {
    for (const esquecer of Array.from(listaDoInicio.querySelectorAll?.("button[data-esquecer]:not([data-cel-confirmar])") ?? [])) {
      const nome = esquecer.closest("li")?.querySelector(".servidor-nome")?.textContent ?? "";
      porOAtributo(esquecer, "aria-label", PALAVRAS.inicio.removerDe(nome));
    }
  };
  if (listaDoInicio && typeof MutationObserver === "function") {
    new MutationObserver(nomearOsRemover).observe(listaDoInicio, { childList: true });
    nomearOsRemover();
  }
  listaDoInicio?.addEventListener("click", (evento) => {
    const esquecer = evento.target.closest("button[data-esquecer]");
    if (!esquecer || esquecer.dataset.celConfirmar === "sim") return;
    evento.preventDefault();
    evento.stopImmediatePropagation();
    const nome = esquecer.closest("li")?.querySelector(".servidor-nome")?.textContent ?? "";
    const palavra = esquecer.textContent;
    const rotulo = esquecer.getAttribute("aria-label");
    esquecer.dataset.celConfirmar = "sim";
    esquecer.textContent = PALAVRAS.inicio.removerConfirmar;
    esquecer.setAttribute("aria-label", PALAVRAS.inicio.removerConfirmarDe(nome));
    setTimeout(() => {
      if (!esquecer.isConnected) return;
      delete esquecer.dataset.celConfirmar;
      esquecer.textContent = palavra;
      if (rotulo) esquecer.setAttribute("aria-label", rotulo);
    }, 4000);
  }, true);

  if (typeof identidadeDaPagina === "function") {
    identidadeDaPagina().then((daPagina) => CELULAR.ajudante("entrada").usar(daPagina))
      .catch((falha) => console.warn("celular-entrada, identidadeDaPagina:", falha));
  }
})();
