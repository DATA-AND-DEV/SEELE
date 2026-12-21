// Reorganiza os próprios controles, preservando IDs, eventos e estado.
"use strict";
// **A entrada só aparece recomposta** (o pisca da interface antiga, 21/12). O
// `index.html` traz `#tela-boot` na composição antiga, e este arquivo é o
// último script da página: sem a marca, o navegador pintava a entrada antiga
// até aqui e trocava pela nova. `tela-boot.css` a esconde enquanto não há
// `data-composta`, e a marca sai no `finally`: uma falha no meio não deixa a
// entrada escondida para sempre.
try {
(() => {
  const boot = document.getElementById("tela-boot");
  // `CELULAR` e `CASCA_LARGA` só existem na casca que os declara.
  const celular = typeof CELULAR !== "undefined";
  const caixa = boot?.querySelector(".boot-caixa");
  const topo = boot?.querySelector(".boot-topo");
  const proposito = boot?.querySelector(".boot-proposito");
  if (boot && caixa && topo) {
    // O celular segue com a introdução e o contexto de sempre; no desktop e no
    // navegador cada painel traz o próprio título (a entrada do 0.19).
    if (celular) {
      const introducao = document.createElement("div"); introducao.className = "inicio-introducao";
      const titulo = document.createElement("h1"); titulo.textContent = "Conversas";
      introducao.append(titulo); caixa.prepend(introducao);
      const contexto = document.createElement("span"); contexto.className = "inicio-contexto"; contexto.textContent = "Início";
      topo.querySelector(".boot-marca")?.after(contexto);
    }
    proposito?.remove();
    boot.prepend(topo);
  }
  const esquerda = boot?.querySelector(".boot-esq");
  const direita = boot?.querySelector(".boot-dir");
  const codigo = document.getElementById("boot-codigo");
  const amigos = document.getElementById("boot-amigos");
  if (esquerda && direita && codigo && amigos) {
    const hospedar = document.createElement("div"); hospedar.className = "inicio-hospedar";
    while (direita.firstChild) hospedar.append(direita.firstChild);
    if (celular) {
      direita.append(codigo, hospedar);
      esquerda.append(amigos);
    } else {
      direita.append(hospedar);
    }
    const conectar = document.createElement("section");
    conectar.className = "inicio-conectar";
    conectar.setAttribute("aria-label", "Conectar");
    const larga = typeof CASCA_LARGA !== "undefined";
    const acao = document.getElementById("botao-conectar")?.closest(".boot-saidas");
    const dica = esquerda.querySelector(".boot-dica");
    if (celular) {
      const titulo = document.createElement("h2"); titulo.textContent = "Conectar";
      conectar.append(titulo);
    }
    if (acao) {
      const rotulo = document.createElement("label");
      rotulo.className = "campo";
      rotulo.textContent = celular ? "Convite, endereço ou código"
        : larga ? "O link que alguém te mandou" : "Outro endereço, ou um link seele://";
      const entrada = document.createElement("input");
      entrada.type = "text";
      entrada.placeholder = celular ? "Cole o convite aqui"
        : larga ? `https://${location.host}/#…` : "seele://… ou 10.0.0.4:8383";
      entrada.autocomplete = "off"; entrada.spellcheck = false;
      rotulo.append(entrada);
      const grupo = document.createElement("div"); grupo.className = "inicio-conectar-linha";
      grupo.append(rotulo, acao); conectar.append(grupo);
      const seguir = async (origem) => {
        const valor = entrada.value.trim();
        await abrirServidores(celular ? document.activeElement : origem);
        if (valor) {
          document.getElementById("servidores-endereco").value = valor;
          entrada.value = "";
          document.getElementById("servidores-forma").requestSubmit();
        }
      };
      const botao = acao.querySelector("#botao-conectar");
      botao.addEventListener("click", event => { event.stopImmediatePropagation(); seguir(botao); }, true);
      entrada.addEventListener("keydown", event => {
        if (event.key === "Enter" && !event.isComposing) { event.preventDefault(); seguir(entrada); }
      });
    }
    if (dica) dica.remove();
    esquerda.prepend(conectar);
    // **O desfecho mora perto de onde se tentou entrar** (sessao-android, 3).
    // No celular a linha vermelha da entrada (`#boot-erro`) e o que ela
    // oferece (o TESTAR A CONEXÃO, a senha do servidor) ficavam no pé da tela
    // inicial, depois do código e dos amigos: quem colou o convite no alto não
    // via por que não entrou. Agora ficam logo abaixo do campo; e, se a
    // tentativa foi por uma linha da lista de servidores, logo abaixo da lista.
    // Os mesmos nós (ids, ouvintes e estado), só em outro lugar.
    // Na página larga, o código e os amigos também podiam empurrar o
    // diagnóstico e a senha para fora da janela.
    if (celular || larga) {
      const desfecho = document.createElement("div");
      desfecho.className = "inicio-desfecho";
      for (const id of ["boot-erro", "boot-teste-de-conexao", "boot-senha"]) {
        const no = document.getElementById(id);
        if (no) desfecho.append(no);
      }
      conectar.append(desfecho);
      const listaDeServidores = document.getElementById("boot-servidores-lista");
      const levarPara = (onde) => { if (desfecho.previousElementSibling !== onde) onde.after(desfecho); };
      listaDeServidores?.addEventListener("click", (evento) => {
        if (evento.target.closest("button[data-esquecer]")) return;
        levarPara(listaDeServidores);
      }, true);
      const voltarAoCampo = () => { if (desfecho.parentElement !== conectar) conectar.append(desfecho); };
      conectar.addEventListener("click", voltarAoCampo, true);
      conectar.addEventListener("keydown", voltarAoCampo, true);
    }
  }
  const sessao = document.getElementById("tela-sessao");
  const lista = document.getElementById("lista-mods-navegacao");
  const palcoDePaginas = document.getElementById("palco-de-paginas");
  // A entrada da página aberta fica marcada como o canal aberto: `aria-current`
  // é o estado, e o CSS o pinta igual ao do canal. Vale nas duas cascas.
  const marcarAPaginaAberta = (conversa) => {
    if (!lista) return;
    const ativa = palcoDePaginas ? !palcoDePaginas.hidden : false;
    if (conversa) {
      if (ativa) conversa.removeAttribute("aria-current");
      else conversa.setAttribute("aria-current", "page");
    }
    const pagina = palcoDePaginas?.querySelector('[data-mod]:not([hidden])');
    for (const entrada of lista.querySelectorAll(".entrada-de-mod")) {
      if (ativa && pagina?.dataset.mod === entrada.dataset.modDaAcao) entrada.setAttribute("aria-current", "page");
      else entrada.removeAttribute("aria-current");
    }
    // O canal aberto deixa de ser «onde se está» enquanto uma página o cobre.
    sessao?.classList.toggle("com-pagina-de-mod", ativa);
  };
  // **Sem barra superior (0.19), nas duas cascas.** As páginas dos MODs ficam
  // na coluna de canais, sob «DOS MODS», onde `index.html` as declara — no
  // celular, a coluna é a aba SERVIDOR (canvas `Cel-servidor`). A volta à
  // conversa é escolher um canal (`alternarCanal` fecha a página) ou o VOLTAR
  // da própria página, que é do produto.
  if (sessao && lista) {
    const observar = () => marcarAPaginaAberta(null);
    if (palcoDePaginas) new MutationObserver(observar).observe(palcoDePaginas, { attributes: true, attributeFilter: ["hidden"], childList: true, subtree: true });
    new MutationObserver(observar).observe(lista, { childList: true, subtree: true });
  }
  const codigoEstado = document.getElementById("boot-codigo-estado");
  if (codigo && codigoEstado && PONTE_NO_LUGAR_DO_TAURI) {
    const tentar = document.createElement("button"); tentar.type = "button"; tentar.className = "botao-fantasma";
    tentar.textContent = SALA_PESSOAL.codigo.tentarReceberDeNovo; tentar.hidden = true;
    const atualizar = () => { tentar.hidden = estadoDoCodigoPessoal()?.estado !== "Falhou"; };
    tentar.addEventListener("click", async () => {
      tentar.disabled = true;
      try { await window.seelePessoalWeb?.receber(true); }
      catch { /* O serviço já anunciou o estado e a mensagem correspondente. */ }
      finally { tentar.disabled = false; atualizar(); }
    });
    codigo.append(tentar);
    new MutationObserver(atualizar).observe(codigoEstado, { childList: true, characterData: true, subtree: true });
    atualizar();
  }
  // A janela estreita do app oferece os mesmos comandos da coluna recolhida.
  // Cada ação e cada estado pertencem ao controle original, nunca a uma cópia
  // do estado da chamada. O navegador celular já tem sua faixa persistente.
  const chamada = document.getElementById("vista-chamada");
  if (chamada) {
    const acoes = document.createElement("div"); acoes.className = "chamada-acoes-estreitas";
    for (const [id, nome] of [["botao-mudo", "Microfone"], ["botao-surdo", "Som"], ["operador-sair", "Sair da chamada"]]) {
      const original = document.getElementById(id);
      if (!original) continue;
      const botao = document.createElement("button"); botao.type = "button"; botao.className = "botao-fantasma";
      botao.textContent = nome;
      botao.addEventListener("click", () => original.click());
      // O espelho escreve só o que mudou no original (`base.js`): este
      // observador acorda a cada atributo escrito nele, mude ou não.
      const atualizar = () => {
        if (botao.disabled !== original.disabled) botao.disabled = original.disabled;
        porOAtributo(botao, "aria-label", original.getAttribute("aria-label") || original.title || nome);
        const pressionado = original.getAttribute("aria-pressed");
        if (pressionado !== null) porOAtributo(botao, "aria-pressed", pressionado);
      };
      atualizar(); new MutationObserver(atualizar).observe(original, { attributes: true });
      acoes.append(botao);
    }
    chamada.querySelector(".vista-chamada-barra")?.after(acoes);
  }

  // ------------------------------------------------- a chamada do canvas 0.19
  //
  // `Chamada`: na vista da chamada a coluna de canais sai de cena (o CSS a
  // esconde enquanto `#vista-chamada` está à vista), e a chamada traz o que
  // a coluna trazia: um CHAT que devolve à conversa do canal aberto, e a barra
  // de baixo com microfone, som, COMPARTILHAR, SAIR DA SALA e SAIR DO SERVIDOR.
  //
  // **Nenhum comando novo.** Cada botão daqui aperta o controle original do
  // operador (ou chama a mesma função que ele chama), e copia dele o estado —
  // rótulo, `aria-pressed`, `hidden`, `disabled` —, como a fileira estreita de
  // cima já fazia. O furo do véu dos MODs conta esta barra (`foraDoModal`, em
  // `mods-superficies.js`): com a coluna escondida, é ela que leva o microfone
  // e a saída, e nenhum modal de MOD a cobre.
  if (chamada && !celular) {
    const barra = chamada.querySelector(".vista-chamada-barra");
    if (barra && typeof fecharChamada === "function") {
      const chat = document.createElement("button");
      chat.type = "button";
      chat.id = "chamada-chat";
      chat.className = "chamada-chat";
      chat.title = "Voltar à conversa do canal aberto, sem sair da sala";
      if (typeof glifo === "function") chat.append(glifo("linhas"));
      chat.append("Chat");
      chat.addEventListener("click", () => fecharChamada());
      barra.append(chat);
    }
    const controles = document.createElement("div");
    controles.id = "chamada-controles";
    controles.className = "chamada-controles";
    controles.setAttribute("role", "toolbar");
    controles.setAttribute("aria-label", "Controles da chamada");
    const espelhar = (botao, original, { icone = false, rotulo = null, curto = null, mostrar = () => !original.hidden } = {}) => {
      const atualizar = () => {
        // Só o que mudou, como a fileira estreita de cima.
        porOEscondido(botao, !mostrar());
        // A palavra junto do ícone (protótipo aprovado da 2.0: «Ligar
        // microfone», «Desligar som»…), desenhada pela folha a partir daqui.
        if (curto) porODado(botao, "rotulo", curto());
        if (botao.disabled !== original.disabled) botao.disabled = original.disabled;
        const desligado = original.getAttribute("aria-disabled");
        if (desligado !== null) porOAtributo(botao, "aria-disabled", desligado);
        const pressionado = original.getAttribute("aria-pressed");
        if (pressionado !== null) porOAtributo(botao, "aria-pressed", pressionado);
        if (original.title) porOTitulo(botao, original.title);
        if (icone) {
          // O desenho do original (o glifo com ou sem o corte) e o nome dele.
          // Snapshots chegam durante pointerdown/up: preservar o alvo mantém o clique no WebKit.
          if (botao.childNodes.length !== original.childNodes.length ||
              [...botao.childNodes].some((no, i) => !no.isEqualNode(original.childNodes[i]))) {
            botao.replaceChildren(...[...original.childNodes].map((no) => no.cloneNode(true)));
          }
          porOAtributo(botao, "aria-label", original.getAttribute("aria-label") || original.title || "");
        } else if (rotulo) {
          const texto = rotulo();
          if (botao.lastChild?.nodeType === Node.TEXT_NODE) {
            if (botao.lastChild.nodeValue !== texto) botao.lastChild.nodeValue = texto;
          } else botao.append(texto);
        }
      };
      atualizar();
      new MutationObserver(atualizar).observe(original, { attributes: true, childList: true, subtree: true, characterData: true });
      return atualizar;
    };
    const comGlifo = (nome) => {
      const b = document.createElement("button");
      b.type = "button";
      if (nome && typeof glifo === "function") b.append(glifo(nome));
      return b;
    };
    const mudo = document.getElementById("botao-mudo");
    const surdo = document.getElementById("botao-surdo");
    const vista = document.getElementById("operador-vista");
    const sair = document.getElementById("operador-sair");
    if (mudo && surdo && vista && sair) {
      const bMudo = comGlifo(null); bMudo.className = "chamada-controle";
      bMudo.addEventListener("click", () => mudo.click());
      espelhar(bMudo, mudo, { icone: true, curto: () => (mudo.dataset.ativo === "sim" ? "Ligar microfone" : "Desligar microfone") });
      const bSurdo = comGlifo(null); bSurdo.className = "chamada-controle";
      bSurdo.addEventListener("click", () => surdo.click());
      espelhar(bSurdo, surdo, { icone: true, curto: () => (surdo.dataset.ativo === "sim" ? "Ligar som" : "Desligar som") });
      // **Todos redondos e só ícone** (0.19, pedido do dono): o mesmo desenho do
      // cartão do operador — a tela, a porta e o × —, e a palavra no nome
      // acessível e no `title`. O desenho, o nome, o `aria-disabled` e o porquê
      // do indisponível vêm do botão original (`espelhar` com `icone`).
      const bVista = comGlifo(null); bVista.className = "chamada-controle";
      bVista.addEventListener("click", () => vista.click());
      espelhar(bVista, vista, { icone: true, curto: () => vista.getAttribute("aria-label") || "Compartilhar tela" });
      // A CÂMERA, ao lado do COMPARTILHAR: o mesmo espelho do botão do operador,
      // com o estado, o indisponível e o porquê dele.
      const camera = document.getElementById("operador-camera");
      const bCamera = comGlifo(null); bCamera.className = "chamada-controle";
      if (camera) {
        bCamera.addEventListener("click", () => camera.click());
        espelhar(bCamera, camera, {
          icone: true,
          curto: () => (camera.getAttribute("aria-label") || "Ligar a câmera").replace(/ a câmera$/, " câmera"),
          mostrar: () => !camera.hidden,
        });
      }
      const troca = document.getElementById("operador-trocar-tela");
      const bTroca = comGlifo(null); bTroca.className = "chamada-controle";
      bTroca.addEventListener("click", () => troca.click());
      espelhar(bTroca, troca, { icone: true, curto: () => "Trocar tela", mostrar: () => !troca.hidden });
      // SAIR DO SERVIDOR: a mesma função do SAIR do operador fora de sala.
      const bServidor = comGlifo("porta"); bServidor.className = "chamada-controle chamada-controle-servidor";
      bServidor.setAttribute("aria-label", "Sair do servidor");
      bServidor.title = "Sair do servidor e voltar à tela inicial";
      bServidor.addEventListener("click", () => {
        if (typeof sairDoServidorParaAEntrada === "function") sairDoServidorParaAEntrada();
      });
      // SAIR DA SALA: o × do operador, com o rótulo e o alvo dele.
      const bSala = comGlifo(null); bSala.className = "chamada-controle chamada-controle-sair";
      bSala.addEventListener("click", () => sair.click());
      espelhar(bSala, sair, { icone: true, curto: () => "Sair da chamada", mostrar: () => sair.dataset.alvo === "sala" });
      // A ordem do protótipo aprovado da 2.0: microfone, som, câmera, tela, sair.
      controles.append(bMudo, bSurdo, ...(camera ? [bCamera] : []), bVista, bTroca, bServidor, bSala);
      // O estado da câmera, por extenso, na própria bandeja: nesta vista a
      // coluna do operador sai de cena, e a frase que mora nela
      // (`camera-estado`) sairia junto — a câmera negada ou parada ficaria só
      // com um ícone a dizer isso. Quem a escreve é `desenharACamera`.
      const estadoDaCamera = document.createElement("p");
      estadoDaCamera.id = "chamada-camera-estado";
      estadoDaCamera.className = "chamada-camera-estado";
      estadoDaCamera.setAttribute("role", "status");
      estadoDaCamera.hidden = true;
      controles.append(estadoDaCamera);
      if (typeof desenharACamera === "function") desenharACamera();
      // E a queda da transmissão de tela, pelo mesmo motivo: a linha que a
      // diz mora no operador (`tela-estado`), que nesta vista sai de cena. A
      // mesma letra do estado da câmera, na cor do aviso. Quem a escreve é
      // `desenharAQuedaDaTela`, em `camada-compartilhar.js`.
      const estadoDaTela = document.createElement("p");
      estadoDaTela.id = "chamada-tela-estado";
      estadoDaTela.className = "chamada-camera-estado";
      estadoDaTela.dataset.estado = "desligada";
      estadoDaTela.setAttribute("role", "status");
      estadoDaTela.hidden = true;
      controles.append(estadoDaTela);
      if (typeof desenharAQuedaDaTela === "function") desenharAQuedaDaTela();
      chamada.append(controles);
    }

    // A lista de pessoas recolhe numa faixa de 72px (o alternador do canvas).
    const pessoas = document.querySelector("#tela-sessao .painel-pessoas");
    const cartela = pessoas?.querySelector(".pessoas-cartela");
    if (pessoas && cartela) {
      const alternar = document.createElement("button");
      alternar.type = "button";
      alternar.id = "pessoas-recolher";
      alternar.className = "pessoas-recolher";
      const desenhar = () => {
        const recolhida = sessao?.dataset.pessoasRecolhidas === "sim";
        alternar.setAttribute("aria-expanded", recolhida ? "false" : "true");
        alternar.setAttribute("aria-label", recolhida ? "Abrir a lista de pessoas" : "Recolher a lista de pessoas");
        alternar.title = recolhida ? "abrir a lista de pessoas" : "recolher a lista de pessoas";
        alternar.replaceChildren(typeof glifo === "function" ? glifo(recolhida ? "abrir-coluna" : "recolher-coluna") : "");
      };
      // Recolhida, a faixa mostra um quadrado por pessoa: as iniciais (ou o
      // retrato) e o nome no `title`, lidos da lista de verdade — o produto
      // desenha, e não o MOD que apresenta a linha. Quem fala ganha o anel.
      const roster = document.getElementById("lista-roster");
      const mini = document.createElement("ul");
      mini.className = "pessoas-mini";
      mini.setAttribute("aria-label", "Pessoas no servidor");
      const redesenharMini = () => {
        if (sessao?.dataset.pessoasRecolhidas !== "sim" || !roster) return;
        const linhas = [...roster.querySelectorAll("li.pessoa[data-pessoa-id]")];
        // **Um quadrado por pessoa, reaproveitado.** A faixa é refeita a cada
        // mudança da lista (várias por segundo com alguém falando), e um
        // quadrado novo a cada vez pagaria a leitura da imagem inteira de novo
        // (ver `pintarOFundo`).
        //
        // **Cada quadrado é um botão que abre a ficha** (pedido do dono de
        // 04/12): o mesmo `abrirFichaDaPessoa` da linha da lista aberta, pelo
        // mesmo alvo (`data-ficha-pessoa`), com o selo e tudo o que a ficha
        // mostra. Botão de verdade, e não `li` clicável: Tab e Enter chegam.
        const antigos = new Map([...mini.children].map((item) => [item.dataset.pessoaId, item]));
        mini.replaceChildren(...linhas.map((linha) => {
          const item = antigos.get(linha.dataset.pessoaId) ?? document.createElement("li");
          item.dataset.pessoaId = linha.dataset.pessoaId;
          let botao = item.firstElementChild;
          if (!botao || botao.tagName !== "BUTTON") {
            botao = document.createElement("button");
            botao.type = "button";
            botao.className = "pessoas-mini-item";
            item.replaceChildren(botao);
          }
          // A ficha é a da linha: o alvo do produto, e o `id` dela sem alvo.
          botao.dataset.fichaPessoa = linha.querySelector("button[data-ficha-pessoa]")?.dataset.fichaPessoa ?? linha.dataset.pessoaId;
          const quadro = linha.querySelector("[data-pessoa-do-avatar]");
          const nome = (linha.querySelector(".pessoa-nome")?.textContent || "").trim();
          const falando = linha.classList.contains("falando");
          botao.dataset.fala = falando ? "sim" : "nao";
          botao.title = falando ? `${nome} · falando` : nome;
          botao.setAttribute("aria-label", botao.title);
          // A imagem vem da anotação, e não do estilo: ler o estilo de volta
          // devolveria o `data:` inteiro, por pessoa, a cada mudança.
          const imagem = quadro && typeof fundoDe === "function" ? fundoDe(quadro) : null;
          const iniciais = imagem ? "" : (quadro?.dataset.iniciaisDoAvatar || nome).slice(0, 1).toUpperCase();
          if (typeof pintarOFundo === "function") pintarOFundo(botao, imagem);
          if (botao.textContent !== iniciais) botao.textContent = iniciais;
          return item;
        }));
      };
      mini.addEventListener("click", (evento) => {
        const alvo = evento.target.closest?.("button[data-ficha-pessoa]");
        if (alvo && typeof abrirFichaDaPessoa === "function") abrirFichaDaPessoa(alvo.dataset.fichaPessoa);
      });
      if (roster) new MutationObserver(redesenharMini).observe(roster, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "data-fundo-pendente"] });
      alternar.addEventListener("click", () => {
        if (!sessao) return;
        if (sessao.dataset.pessoasRecolhidas === "sim") delete sessao.dataset.pessoasRecolhidas;
        else sessao.dataset.pessoasRecolhidas = "sim";
        desenhar();
        redesenharMini();
      });
      desenhar();
      cartela.after(alternar);
      alternar.after(mini);
    }
  }
})();
} finally {
  document.getElementById("tela-boot")?.setAttribute("data-composta", "");
}
