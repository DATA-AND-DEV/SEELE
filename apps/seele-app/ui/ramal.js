// SEELE — a moldura do Ramal na tela do servidor (2.0.7, desktop).
//
// As salas, a chamada e a conversa mantêm a composição do Ramal v5.
// Na navegação vale o Sleek 2.0.7 (tela «Clube Lume»): Início e perfil
// em cima e, no rodapé, Conversa, Canais, Pessoas e Ajustes.
//
// Como `composicao-0174.js`, este arquivo **reorganiza os controles que já
// existem**, preservando ids, ouvintes e estado: ele muda onde cada peça mora
// e não o que ela faz. Nenhuma chamada ao `invoke`, nenhum dado novo. As peças
// que ainda não foram convertidas continuam onde estavam e com a folha delas.
//
// - O cabeçalho do servidor (`.canais-servidor`, com o menu e o banner) sobe
//   para o alto da tela, e o «+» da trilha vai junto, com rótulo.
// - As salas de voz (`.canais-cabeca-salas` e `#lista-voice_rooms`) saem da
//   coluna de canais e viram a faixa de ramais.
// - O painel da chamada (`#painel-chamada`) vira a faixa «Sua chamada», de
//   largura inteira. Quando ele aparece e some continua com `painel-chamada.js`.
// - O menu do nome do servidor continua sendo a origem de Convidar e Mods.
//   O painel de Canais também dá acesso à lista de servidores da antiga trilha.
//
// O banner do servidor **não muda de comportamento** (a posição está em estudo
// com o dono): ele segue dentro do cabeçalho do servidor e a folha dele mora
// numa seção isolada de `ramal.css`, para ser trocada sozinha.
//
// Só no app do computador: quando a ponte do navegador está no lugar do Tauri
// (a página e o celular), nada muda. Sem a marca `data-moldura` em
// `#tela-sessao` a tela é a de antes.

"use strict";

(() => {
  const raiz = document.documentElement;
  // larga-casca.js monta a entrada da página e a sinaliza também quando
  // o navegador conta com uma ponte local compatível com a do aplicativo.
  if (PONTE_NO_LUGAR_DO_TAURI || globalThis.CASCA_LARGA) return;
  // O app do celular também roda no Tauri: a casca dele (`celular-casca.js`,
  // que carrega antes) publica o `CELULAR`, e lá a moldura é a do celular.
  if (typeof CELULAR === "object" && CELULAR !== null) return;
  const tela = document.getElementById("tela-sessao");
  const paineis = tela?.querySelector(".paineis");
  if (!paineis) return;
  const F = FRASES_DO_RAMAL;
  const porId = (id) => document.getElementById(id);

  // ---- o tema: Claro ou Escuro, o da janela ----
  //
  // A janela do app é escura (`tauri.conf.json`), e o Escuro é o padrão. A
  // escolha pessoal (Claro, Escuro, Igual ao sistema) é proposta do Ramal e
  // espera decisão; até lá o tema acompanha a aparência que a janela reporta.
  const janelaClara = matchMedia("(prefers-color-scheme: light)");
  const aplicarTema = () => {
    raiz.dataset.tema = janelaClara.matches ? "claro" : "escuro";
  };
  aplicarTema();
  janelaClara.addEventListener("change", aplicarTema);
  tela.dataset.moldura = "ramal";

  /** Um elemento com classe e, se houver, texto (sempre por `textContent`). */
  const novo = (tag, classe, texto) => {
    const no = document.createElement(tag);
    no.className = classe;
    if (texto !== undefined) no.textContent = texto;
    return no;
  };
  const rotulo = (texto) => novo("span", "ramal-rotulo", texto);

  /** Um ícone de traço, do mesmo desenho dos do protótipo (24 × 24); `SVG` é o namespace de `glifos.js`. */
  const icone = (caminho) => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("class", "ramal-icone");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("focusable", "false");
    const traco = document.createElementNS(SVG, "path");
    traco.setAttribute("d", caminho);
    svg.append(traco);
    return svg;
  };

  // ---- Início do computador ----
  // A composição comum já criou e ligou os campos de convite, a agenda e a
  // hospedagem. Preservar os nós mantém os rascunhos, o foco e as mensagens
  // de erro. A ordem de leitura e de Tab é a das linhas do Ramal.
  function montarInicio() {
    const boot = porId("tela-boot");
    const marca = boot?.querySelector(".boot-marca-texto");
    const conectar = boot?.querySelector(".inicio-conectar");
    const hospedar = boot?.querySelector(".boot-dir");
    if (!marca || !conectar || !hospedar) return;
    const texto = F.entrada;
    boot.dataset.moldura = "ramal";
    const titulo = porId("boas-vindas-titulo");
    const boasVindas = titulo.closest(".boas-vindas");
    boasVindas.setAttribute("aria-label", titulo.textContent);
    boasVindas.removeAttribute("aria-labelledby");
    const cabecalho = novo("div", "boot-marca-texto");
    titulo.textContent = F.inicio;
    cabecalho.append(marca.querySelector(".boot-nome"), titulo);
    marca.replaceWith(cabecalho);

    const adicionar = novo("button", "ramal-inicio-novo");
    adicionar.type = "button";
    adicionar.setAttribute("aria-haspopup", "dialog");
    adicionar.append(icone("M12 4v16M4 12h16"), rotulo(F.novoServidor));
    adicionar.addEventListener("click", () => abrirEntrarEmMaisUm(adicionar));
    boot.querySelector(".boot-marca").after(adicionar);
    porId("boot-perfil").setAttribute("aria-labelledby", "boot-perfil-inicial boot-perfil-nome boot-perfil");

    const servidores = boot.querySelector(".boot-esq");
    servidores.querySelector(".boot-painel-titulo").textContent = texto.meusServidores;
    servidores.append(conectar);
    conectar.prepend(novo("h2", "boot-painel-titulo", F.novoServidor));
    const rotuloDoCampo = conectar.querySelector(".campo");
    const campo = rotuloDoCampo.querySelector("input");
    campo.placeholder = texto.endereco;
    rotuloDoCampo.replaceChildren(novo("span", "ramal-entrada-nome", texto.porConvite), campo);
    conectar.append(porId("boot-erro"), porId("boot-teste-de-conexao"), porId("boot-senha"));

    servidores.after(hospedar);
    const painel = hospedar.querySelector(".boot-painel-titulo");
    painel.textContent = hospedar.querySelector(".boot-hospedar-titulo").textContent;
    const apoio = hospedar.querySelector(".boot-hospedar-frase");
    apoio.replaceChildren(novo("b", "ramal-entrada-nome", texto.nesteComputador), novo("span", "", texto.preparar));
    const terminal = hospedar.querySelector(".boot-terminal");
    const detalhes = novo("details", "ramal-terminal");
    terminal.replaceWith(detalhes);
    detalhes.append(novo("summary", "", texto.terminal), terminal);
  }
  montarInicio();

  // Mesmos comandos do diretório, com os sinais do Ramal.
  porId("perfis-diretorio-editar")?.prepend(glifo("lapis"));
  porId("perfis-diretorio-voltar")?.prepend(icone("M20 12H4m6-6-6 6 6 6"));

  // Com Pessoas aberta, o primeiro Esc fecha só a ficha e devolve o foco
  // à linha. Sem isso a mesma tecla também recolhe a lista em segundo plano.
  porId("ficha-pessoa")?.addEventListener("keydown", (evento) => {
    if (evento.key !== "Escape" || evento.defaultPrevented || tela.dataset.pessoas !== "abertas") return;
    evento.preventDefault();
    evento.stopPropagation();
    porId("ficha-pessoa-fechar").click();
  });

  // ---- o cabeçalho do servidor ----
  const cabeca = novo("div", "ramal-cabeca");
  const servidor = paineis.querySelector(".canais-servidor");
  const adicionar = porId("trilha-adicionar");
  if (servidor) cabeca.append(servidor);
  // A porta do menu do servidor com o ícone do protótipo (os ajustes do
  // servidor, `icon-button` ao lado do nome), e não a seta.
  servidor?.querySelector(".menu-servidor-seta")?.replaceChildren(icone("M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6"));
  if (adicionar) {
    adicionar.replaceChildren(icone("M12 4v16M4 12h16"), rotulo(F.novoServidor));
    adicionar.setAttribute("aria-label", F.novoServidor);
    cabeca.append(adicionar);
  }

  // ---- as salas de voz, como ramais ----
  const voz = novo("section", "ramal-voz");
  voz.setAttribute("aria-label", F.salasDeVoz);
  const cabecaDasSalas = paineis.querySelector(".canais-cabeca-salas");
  const salas = porId("lista-voice_rooms");
  if (cabecaDasSalas) voz.append(cabecaDasSalas);
  if (salas) voz.append(salas);

  // ---- «Sua chamada» ----
  const chamada = porId("painel-chamada");
  if (chamada) chamada.prepend(novo("strong", "ramal-chamada-rotulo", F.suaChamada));

  // ---- «Sua chamada»: cada controle é uma chave com o estado escrito ----
  //
  // No protótipo (`rv-device`) cada controle mostra uma chave (desligada à
  // esquerda, ligada à direita), o nome e o estado em palavra: «Microfone Mudo»,
  // «Som Ligado», «Câmera Desligada», «Compartilhar tela Inativa». Os botões
  // são os de verdade (do núcleo e de `tela-chamada.js`), que trocam o próprio
  // desenho a cada estado e conferem que ele é o único filho; então nada entra
  // dentro deles. Eles só ganham três marcas, lidas do que o botão já diz
  // (`data-ativo`, `data-estado`, `data-modo`): o nome, o estado e se está
  // ligado. A folha desenha a chave e as duas palavras com elas
  // (`ramal.css`, seção 17). O nome acessível continua o do botão (`aria-label`).
  const indisponivel = (b) => "ramalIndisponivel" in b.dataset || b.getAttribute("aria-disabled") === "true";
  const ESTADO_DA_CHAVE = {
    "botao-mudo": (b) => [F.microfone, b.dataset.ativo === "sim" ? F.mudo : F.aberto, b.dataset.ativo !== "sim"],
    "botao-surdo": (b) => [F.som, b.dataset.ativo === "sim" ? F.desligado : F.ligado, b.dataset.ativo !== "sim"],
    "operador-camera": (b) => {
      const no = b.dataset.estado === "no-ar" || b.dataset.estado === "ligando";
      return [F.camera, indisponivel(b) ? F.indisponivel : no ? F.ligada : F.desligada, no && !indisponivel(b)];
    },
    "operador-vista": (b) => {
      const parar = b.dataset.modo === "parar";
      return [parar ? F.pararDeCompartilhar : F.compartilharTela, indisponivel(b) ? F.indisponivel : parar ? F.transmitindo : F.inativa, parar];
    },
    "painel-chamada-camera": (b) => [F.camera, indisponivel(b) ? F.indisponivel : "", false],
    "painel-chamada-tela": (b) => [F.compartilharTela, indisponivel(b) ? F.indisponivel : "", false],
    "operador-trocar-tela": () => [F.trocarTela, "", null],
    // A palavra à vista é a do nome acessível que o núcleo escreveu («Sair da
    // sala» na tela do servidor; «Sair da chamada» na ligação pessoal).
    "operador-sair": (b) => [b.getAttribute("aria-label") === F.sairDaChamada ? F.sairDaChamada : F.sairDaSala, "", null],
    "painel-chamada-sair": (b) => [b.getAttribute("aria-label") === F.sairDaChamada ? F.sairDaChamada : F.sairDaSala, "", null],
  };
  const marcarAChave = (botao, ler) => {
    const [palavra, situacao, ligado] = ler(botao);
    const marcas = { ramalNome: palavra, ramalEstado: situacao, ramalLigado: ligado === null ? "acao" : ligado ? "sim" : "nao" };
    for (const [chave, valor] of Object.entries(marcas)) if (botao.dataset[chave] !== valor) botao.dataset[chave] = valor;
  };
  for (const [id, ler] of Object.entries(ESTADO_DA_CHAVE)) {
    const botao = porId(id);
    if (!botao) continue;
    marcarAChave(botao, ler);
    new MutationObserver(() => marcarAChave(botao, ler)).observe(botao, {
      attributes: true,
      attributeFilter: ["data-ativo", "data-estado", "data-modo", "aria-disabled", "aria-label", "data-ramal-indisponivel"],
    });
  }

  // «Modos ▾», entre o microfone e o som: abre Ajustes › Microfone e som, a
  // seção que já existe (decisão do Leif, 12/12). Nenhum modo novo aqui.
  const controlesDaChamada = porId("painel-chamada-controles");
  const engrenagemPessoal = porId("botao-server-sessao");
  if (controlesDaChamada && engrenagemPessoal) {
    const modos = novo("button", "ramal-modos");
    modos.type = "button";
    modos.setAttribute("aria-label", F.modosRotulo);
    modos.title = F.modosRotulo;
    modos.append(novo("span", "ramal-modos-palavra", F.modos));
    modos.addEventListener("click", () => {
      engrenagemPessoal.click();
      if (typeof abrirSecao === "function") abrirSecao("secao-audio");
    });
    controlesDaChamada.append(modos);
  }

  // ---- a navegação do Sleek ----
  // Um só nav, em duas faixas da grade. Os comandos de navegação continuam
  // juntos no Tab. A marca da sessão volta à barra da janela.
  const trilha = paineis.querySelector(".trilha");
  trilha.after(voz, ...(chamada ? [chamada] : []));
  const inicio = porId("trilha-inicio");
  inicio.append(rotulo(F.inicio));
  cabeca.prepend(inicio);

  // Mantém os botões reais de sessões abertas, hospedadas, recentes e dos
  // MODs. Com Canais aberto eles rolam junto com a lista, sem cobrir a barra.
  const redes = novo("section", "ramal-servidores");
  redes.setAttribute("aria-labelledby", "trilha-titulo");
  porId("trilha-titulo").textContent = FRASES_DO_MENU_DO_SERVIDOR.meus;
  redes.append(...trilha.querySelectorAll(":scope > [id]"));
  paineis.querySelector(".canais-rolagem").append(redes);
  trilha.removeAttribute("aria-labelledby");
  trilha.setAttribute("aria-label", F.navegacao);

  // O título de uma sessão inclui endereço e estado. No texto da lista
  // aparece só o nome. As marcas e o rótulo completo do botão continuam lá.
  const abertas = porId("trilha-sessoes");
  const rotularServidores = () => {
    const nomes = new Map((sessoesNaTela ?? []).map((s) => [String(s.carimbo?.sessao ?? ""), s.nome?.trim()]));
    for (const botao of abertas.querySelectorAll("button[data-sessao]")) {
      botao.dataset.ramalNome = nomes.get(botao.dataset.sessao) || F.semNome;
    }
  };
  rotularServidores();
  new MutationObserver(rotularServidores).observe(abertas, { childList: true });

  // A coluna aberta pela porta «Pessoas» se chama «Pessoas», como a porta e a
  // folha do protótipo (marco 3), e não «Membros», uma palavra para a mesma
  // coisa (o celular já faz o mesmo, `celular-pessoas.js`).
  const cartelaDePessoas = document.querySelector("#titulo-pessoas > span:first-child");
  if (cartelaDePessoas) cartelaDePessoas.textContent = F.pessoas;

  // As duas portas de tela-sessao.js já cuidam do foco, de Esc e de
  // aria-expanded. Mudam só o desenho e o lugar, inclusive na janela mínima.
  const pe = tela.querySelector(".sessao-navegacao");
  pe.setAttribute("role", "group");
  pe.classList.add("ramal-trilha-pe");
  const canais = pe.querySelector(".linha-canais");
  const pessoas = pe.querySelector(".linha-pessoas");
  pessoas.classList.add("ramal-trilha-pessoas");
  const conversa = novo("button", "ramal-trilha-conversa");
  const ajustes = novo("button", "ramal-trilha-configuracoes");
  conversa.type = ajustes.type = "button";
  conversa.setAttribute("aria-controls", "vista-conversa");
  ajustes.id = "trilha-configuracoes";
  ajustes.dataset.icone = "ajustes";
  ajustes.setAttribute("aria-haspopup", "dialog");
  ajustes.setAttribute("aria-controls", "tela-server");

  // Os quatro desenhos da barra de Navegar.html. O balão tem preenchimento
  // e uma prancheta de 256, os demais são contornos de 24.
  const balao = icone("M128 24a104 104 0 0 0-91.82 152.88l-11.35 34.05a16 16 0 0 0 20.24 20.24l34.05-11.35A104 104 0 1 0 128 24m0 192a87.87 87.87 0 0 1-44.06-11.81a8 8 0 0 0-6.54-.67L40 216l12.47-37.4a8 8 0 0 0-.66-6.54A88 88 0 1 1 128 216");
  balao.setAttribute("viewBox", "0 0 256 256");
  conversa.append(balao, rotulo(F.conversa));
  canais.replaceChildren(icone("M4 9h16M4 15h16M10 3 7 21m10-18-3 18"), rotulo(F.canais));
  pessoas.replaceChildren(icone("M12 8a3 3 0 1 1-6 0 3 3 0 1 1 6 0M2 20c0-7 14-7 14 0M16 5c4 0 4 6 0 6m1 3q5 0 5 5"), rotulo(F.pessoas));
  const roda = icone("M3 8l2-3 3 1 2-3h4l2 3 3-1 2 3-2 3 2 3-2 4-3-1-2 3h-4l-2-3-3 1-2-4 2-3zM15 11.5a3 3 0 1 1-6 0 3 3 0 1 1 6 0");
  roda.classList.add("icone-ui");
  ajustes.append(roda, rotulo(F.ajustes));
  pe.prepend(conversa);
  pe.append(ajustes);
  trilha.replaceChildren(cabeca, pe);

  conversa.addEventListener("click", () => {
    alternarCanais(false);
    alternarPessoas(false);
    fecharDiretorioDosPerfis();
    // Só troca a vista se a grade ocupar o lugar do texto. A chamada ao
    // lado da conversa fica lá e nenhuma destas ações sai da sala.
    if (porId("vista-conversa").hidden) fecharChamada();
    else mostrarDestinoNativo();
    porId("campo-mensagem").focus();
  });
  canais.addEventListener("click", () => {
    if (tela.dataset.canais !== "abertos") return;
    const atual = porId("lista-linhas").querySelector('button[aria-current="true"]');
    (atual ?? porId("lista-linhas").querySelector("button") ?? canais).focus();
  });
  // Abrir um destino também recolhe a gaveta nos 720 px. A escolha de
  // canal já faz isso por conta própria em tela-sessao.js.
  porId("perfis-entrada").addEventListener("click", () => alternarCanais(false));
  redes.addEventListener("click", (evento) => {
    if (evento.target.closest("button")) alternarCanais(false);
  });
  ajustes.addEventListener("click", () => porId("botao-server-sessao").click());

  // Deriva a aba atual das vistas, inclusive ao fechar por Esc, Voltar ou
  // clique fora. Nenhuma seleção paralela para a sessão carregar ou salvar.
  const marcarAba = () => {
    const atual = !porId("tela-server").hidden ? ajustes
      : tela.dataset.pessoas === "abertas" ? pessoas
      : tela.dataset.canais === "abertos" ? canais
      : !porId("perfis-diretorio").hidden ? pessoas
      : conversa;
    for (const aba of [conversa, canais, pessoas, ajustes]) {
      if (aba === atual) aba.setAttribute("aria-current", "page");
      else aba.removeAttribute("aria-current");
    }
  };
  const abas = new MutationObserver(marcarAba);
  abas.observe(tela, { attributes: true, attributeFilter: ["data-canais", "data-pessoas"] });
  for (const id of ["perfis-diretorio", "tela-server"]) {
    abas.observe(porId(id), { attributes: true, attributeFilter: ["hidden"] });
  }
  marcarAba();

  // O avatar no alto à direita abre o mesmo editor do operador. Continua
  // usando o retrato e o nome que aquele cartão já desenhou.
  const quem = porId("operador-quem");
  if (quem) {
    const perfil = novo("button", "ramal-trilha-perfil");
    perfil.type = "button";
    const avatar = novo("span", "ramal-trilha-avatar");
    avatar.setAttribute("aria-hidden", "true");
    perfil.setAttribute("aria-haspopup", "dialog");
    perfil.setAttribute("aria-controls", "perfil");
    perfil.append(avatar);
    const copiarOCartao = () => {
      const inicial = porId("operador-inicial");
      avatar.replaceChildren(...(inicial ? [...inicial.childNodes].map((no) => no.cloneNode(true)) : []));
      if (inicial?.style.cssText !== undefined && avatar.style.cssText !== inicial.style.cssText) avatar.style.cssText = inicial.style.cssText;
      const texto = (porId("operador-nome")?.textContent ?? "").trim();
      perfil.title = texto ? `${F.seuPerfil} · ${texto}` : F.seuPerfil;
      const rotuloDoBotao = F.abrirPerfil(texto || F.seuPerfil);
      if (perfil.getAttribute("aria-label") !== rotuloDoBotao) perfil.setAttribute("aria-label", rotuloDoBotao);
    };
    copiarOCartao();
    new MutationObserver(copiarOCartao).observe(quem, { subtree: true, childList: true, characterData: true, attributes: true });
    perfil.addEventListener("click", () => quem.click());
    cabeca.append(perfil);
  }

  // ---- a região `operador.barra`, na folha «Seu perfil» (decisão 3) ----
  //
  // No protótipo não há bloco do operador, e sem ele o que um MOD acrescenta
  // à barra de quem está conectado (o ponto `operador.barra`) não aparecia em
  // lugar nenhum. Vai para a folha que «Seu perfil» abre (`#perfil`), logo
  // abaixo do título, como o celular a leva para logo abaixo de SEU PERFIL
  // (`celular-ajustes.js`). O mesmo nó, e não uma cópia: quem a desenha a acha
  // pelo id (`aplicarARegiao`, `CONTEINERES_DOS_PONTOS`), e o contrato do MOD
  // não muda. A capa de quem usa já veste o cabeçalho dessa folha
  // (`abrirPerfil`). As cores que um tema dá à região são escritas no
  // `.operador` (`escreverAsRegioesDoTema`, `base.js`); aqui elas são
  // repetidas na região, para o tema dela continuar valendo onde ela está.
  const regiaoDoOperador = porId("operador-mods");
  const cabecaDoPerfil = document.querySelector("#perfil .perfil-cabeca");
  const blocoDoOperador = tela.querySelector(".operador");
  if (regiaoDoOperador && cabecaDoPerfil) {
    regiaoDoOperador.classList.add("ramal-perfil-mods");
    cabecaDoPerfil.after(regiaoDoOperador);
    if (blocoDoOperador) {
      const copiadas = new Set();
      const copiarAsCores = () => {
        const agora = new Set();
        for (const nome of blocoDoOperador.style) {
          if (!nome.startsWith("--") && nome !== "color" && nome !== "background-color") continue;
          agora.add(nome);
          const valor = blocoDoOperador.style.getPropertyValue(nome);
          if (regiaoDoOperador.style.getPropertyValue(nome) !== valor) regiaoDoOperador.style.setProperty(nome, valor);
        }
        for (const nome of copiadas) if (!agora.has(nome)) regiaoDoOperador.style.removeProperty(nome);
        copiadas.clear();
        for (const nome of agora) copiadas.add(nome);
      };
      copiarAsCores();
      new MutationObserver(copiarAsCores).observe(blocoDoOperador, { attributes: true, attributeFilter: ["style"] });
    }
  }

  // ---- a folha «Seu perfil» como a «Editar meu perfil» do protótipo (marco 4) ----
  //
  // Só o vestido (`ramal.css`, seção 29): o título do protótipo e, dentro de
  // um servidor, o nome dele em cima, pequeno. Os campos, o SALVAR e o
  // CANCELAR são os de sempre (`abrirPerfil`, `perfis.js`); o título volta a
  // ser escrito por `abrirPerfil` a cada abertura, e a pergunta do nome, que
  // tem o título dela, fica como está.
  const caixaDoPerfil = porId("perfil");
  const tituloDoPerfil = porId("perfil-titulo");
  if (caixaDoPerfil && tituloDoPerfil) {
    const servidorDoPerfil = novo("small", "ramal-perfil-servidor");
    servidorDoPerfil.setAttribute("aria-hidden", "true");
    servidorDoPerfil.hidden = true;
    tituloDoPerfil.before(servidorDoPerfil);
    // **O tamanho e a disposição do protótipo, e o «Fechar» no canto** (marco
    // 5, item 3). A folha «Editar meu perfil» tem 840 × 550 com os campos à
    // esquerda e a prévia do cartão à direita (`ramal.css`, seção 30), com e
    // sem perfis no servidor. A prévia com perfis é a de `perfis.js`
    // (`#perfil-previa-cartao`); sem perfis (servidor 0.18, ou o perfil desta
    // máquina) é o mesmo cartão (`montarCartaoDoPerfil`) com o que o app já
    // tem: o nome do campo, a imagem desta máquina (`#perfil-previa`), a capa
    // e a tag que o servidor apresenta. Nenhum dado novo.
    //
    // A saída da folha continua uma só (`pedirParaSairDoPerfil`,
    // `camada-nomear.js`): o CANCELAR do rodapé vai para o canto e passa a
    // dizer «Fechar», como no protótipo, que não desenha CANCELAR. É o mesmo
    // botão (o mesmo id e o mesmo ouvinte), e não um segundo. Na pergunta do
    // nome, que tem o título dela, ele volta ao rodapé como CANCELAR.
    const rodapeDoPerfil = porId("perfil-fim-normal");
    const sairDoPerfil = porId("perfil-cancelar");
    const salvarOPerfil = porId("perfil-salvar");
    const previaDoPerfil = novo("div", "ramal-perfil-previa");
    previaDoPerfil.setAttribute("aria-hidden", "true");
    previaDoPerfil.dataset.rotulo = F.previa;
    previaDoPerfil.hidden = true;
    const previaComPerfis = porId("perfil-previa-cartao");
    if (previaComPerfis) previaComPerfis.dataset.rotulo = F.previa;
    previaComPerfis?.after(previaDoPerfil);
    const xis = icone("M6 6l12 12M18 6 6 18");
    const porOSairNoCanto = (noCanto) => {
      if (!sairDoPerfil || !rodapeDoPerfil) return;
      if (noCanto && sairDoPerfil.parentElement !== cabecaDoPerfil) {
        cabecaDoPerfil?.append(sairDoPerfil);
        sairDoPerfil.replaceChildren(xis, document.createTextNode(F.fechar));
        sairDoPerfil.classList.add("ramal-perfil-fechar");
      } else if (!noCanto && sairDoPerfil.parentElement !== rodapeDoPerfil) {
        rodapeDoPerfil.prepend(sairDoPerfil);
        sairDoPerfil.replaceChildren(document.createTextNode(F.cancelar));
        sairDoPerfil.classList.remove("ramal-perfil-fechar");
      }
      const palavra = noCanto ? F.salvarPerfil : F.salvar;
      if (salvarOPerfil && salvarOPerfil.textContent !== palavra) salvarOPerfil.textContent = palavra;
    };
    const quemEdita = () => {
      if (tela.hidden || typeof desenhado === "undefined" || !desenhado) return null;
      const me = desenhado.me;
      return me === null || me === undefined ? null : me;
    };
    const desenharAPrevia = () => {
      if (previaDoPerfil.hidden || typeof montarCartaoDoPerfil !== "function") return;
      const campo = porId("perfil-apelido");
      const apelido = campo?.value.trim() || "?";
      const imagem = porId("perfil-previa")?.querySelector("img")?.getAttribute("src") ?? null;
      const me = quemEdita();
      let cartao;
      try {
        cartao = me === null
          ? montarCartaoDoPerfil(null, { perfil: null, apelido, imagens: { foto: imagem, capa: null }, selo: null })
          // Sem perfis no servidor a tag não aparece em lugar nenhum (`tags.cjs`):
          // a prévia mostra o apelido como a lista e a conversa o mostram.
          : montarCartaoDoPerfil(me, { perfil: null, apelido, tag: "", selo: seloDe(me) });
      } catch (falha) {
        console.warn("a prévia do perfil:", falha);
        return;
      }
      // A imagem que vale é a desta máquina, que o ESCOLHER já aplicou: a do
      // retrato do servidor chega depois.
      const foto = cartao.querySelector(".perfil-cartao-foto");
      if (me !== null && imagem && foto) {
        const figura = document.createElement("img");
        figura.src = imagem;
        figura.alt = "";
        foto.replaceChildren(figura);
        foto.dataset.ramalImagemLocal = "sim";
      }
      previaDoPerfil.replaceChildren(cartao);
    };
    const vestirAFolhaDoPerfil = () => {
      if (caixaDoPerfil.hidden) return;
      if (tituloDoPerfil.textContent === "Seu perfil") tituloDoPerfil.textContent = F.editarMeuPerfil;
      const editar = tituloDoPerfil.textContent === F.editarMeuPerfil;
      const servidor = !tela.hidden && editar
        ? (porId("canais-servidor-nome")?.textContent.trim() ?? "")
        : "";
      if (servidorDoPerfil.textContent !== servidor) servidorDoPerfil.textContent = servidor;
      if (servidorDoPerfil.hidden !== !servidor) servidorDoPerfil.hidden = !servidor;
      const folha = editar ? "editar" : "";
      if ((caixaDoPerfil.dataset.ramalFolha ?? "") !== folha) {
        if (folha) caixaDoPerfil.dataset.ramalFolha = folha;
        else delete caixaDoPerfil.dataset.ramalFolha;
      }
      porOSairNoCanto(editar);
      const semPerfis = editar && caixaDoPerfil.dataset.oficial !== "sim";
      if (previaDoPerfil.hidden !== !semPerfis) previaDoPerfil.hidden = !semPerfis;
      desenharAPrevia();
    };
    new MutationObserver(vestirAFolhaDoPerfil).observe(caixaDoPerfil, { attributes: true, attributeFilter: ["hidden", "data-oficial", "data-modo"] });
    new MutationObserver(vestirAFolhaDoPerfil).observe(tituloDoPerfil, { childList: true, characterData: true, subtree: true });
    porId("perfil-apelido")?.addEventListener("input", desenharAPrevia);
    const imagemDestaMaquina = porId("perfil-previa");
    if (imagemDestaMaquina) new MutationObserver(desenharAPrevia).observe(imagemDestaMaquina, { childList: true, subtree: true, attributes: true, attributeFilter: ["src"] });
  }

  // ---- o bilhete da chamada, no alto à direita ----
  //
  // No protótipo, a chamada fica anotada no alto, à direita do servidor: o
  // fone, «Sua chamada · Sala de estar», quem está nela (e quem transmite) e o
  // «← Voltar à chamada»; fora de uma sala, só «Fora da voz». A sala que leva
  // de volta é o botão de `painel-chamada.js` (`#painel-chamada-sala`), que
  // continua dono do nome acessível e de quando aparece; ele ganha aqui a
  // palavra do protótipo. A qualidade da conexão fica junto e só aparece quando
  // não é boa (ela também é um botão: abre os detalhes técnicos).
  const bilhete = novo("div", "ramal-bilhete");
  const qualidade = porId("painel-chamada-qualidade");
  const salaDaChamada = porId("painel-chamada-sala");
  const tituloDoBilhete = novo("strong", "ramal-bilhete-titulo");
  const quemNoBilhete = novo("small", "ramal-bilhete-quem");
  const infoDoBilhete = novo("div", "ramal-bilhete-info");
  infoDoBilhete.append(tituloDoBilhete, quemNoBilhete);
  const foraDaVoz = novo("span", "ramal-bilhete-fora", F.foraDaVoz);
  const FONE = "M3 14v-2a9 9 0 0 1 18 0v2M3 13h4v8H5a2 2 0 0 1-2-2zm18 0h-4v8h2a2 2 0 0 0 2-2z";
  if (qualidade && salaDaChamada) {
    const voltar = novo("span", "ramal-voltar");
    voltar.setAttribute("aria-hidden", "true");
    voltar.append(icone("M20 12H4m6-6-6 6 6 6"), document.createTextNode(F.voltar));
    salaDaChamada.append(voltar);
    bilhete.append(icone(FONE), infoDoBilhete, foraDaVoz, qualidade, salaDaChamada);
    cabeca.insertBefore(bilhete, cabeca.querySelector(".ramal-trilha-perfil"));
  }
  const nomeDe = (pessoa) =>
    typeof apelidoApresentado === "function" ? apelidoApresentado(pessoa.id, pessoa.nickname) : pessoa.nickname;
  const desenharOBilhete = (snapshot) => {
    const origem = typeof origemDoPainel === "undefined" ? null : origemDoPainel;
    const tipo = origem?.tipo ?? "";
    if (bilhete.dataset.origem !== tipo) bilhete.dataset.origem = tipo;
    let titulo = "";
    let quem = "";
    if (tipo === "aqui" || tipo === "outra") {
      titulo = F.bilhete(origem.sala);
      const sala = tipo === "aqui" ? snapshot?.voice_rooms?.find((c) => c.occupied_by_us) : null;
      if (sala) {
        quem = sala.people.map(nomeDe).join(", ");
        const transmitem = (Array.isArray(snapshot.transmissoes) ? snapshot.transmissoes : [])
          .filter((t) => t.tela && !t.e_minha)
          .map((t) => sala.people.find((p) => p.id === t.pessoa))
          .filter(Boolean)
          .map(nomeDe);
        if (transmitem.length) quem += ` / ${F.transmite(transmitem)}`;
      } else {
        quem = origem.servidor ?? "";
      }
    }
    if (tituloDoBilhete.textContent !== titulo) tituloDoBilhete.textContent = titulo;
    if (quemNoBilhete.textContent !== quem) quemNoBilhete.textContent = quem;
  };
  CASCA.depoisDeDesenhar.push(desenharOBilhete);
  if (chamada) new MutationObserver(() => desenharOBilhete(desenhado)).observe(chamada, { attributes: true, attributeFilter: ["data-origem"] });

  // ---- o painel da sala, ao lado das salas ----
  //
  // No protótipo, à direita das salas de voz fica o painel da sala: fora da
  // voz, «Fora da voz» e como entrar; na chamada com a conversa à frente,
  // «Chamada recolhida», a sala, quem está e «Voltar à chamada»; com a chamada
  // aberta, a própria chamada (seção 21 de `ramal.css`). Tudo aqui é leitura do
  // que já está desenhado: a origem é a de `painel-chamada.js`, a volta é a
  // mesma do bilhete (`voltarAChamadaDoPainel`).
  const painelDaSala = novo("section", "ramal-sala");
  painelDaSala.setAttribute("aria-label", F.painelDaSala);
  const cartaoFora = novo("div", "ramal-sala-cartao ramal-sala-fora");
  cartaoFora.append(icone("M3 9h4l5-5v16l-5-5H3zm13-1q4 4 0 8"), novo("h2", "ramal-sala-titulo", F.foraDaVoz), novo("p", "ramal-sala-texto", F.comoEntrar));
  const cartaoRecolhida = novo("div", "ramal-sala-cartao ramal-sala-recolhida");
  const nomeDaSalaAoLado = novo("h2", "ramal-sala-titulo");
  const quemNaSalaAoLado = novo("p", "ramal-sala-texto");
  const voltarAoLado = novo("button", "ramal-sala-voltar");
  voltarAoLado.type = "button";
  voltarAoLado.append(document.createTextNode(F.voltar), icone("M3 12h17m-6-6 6 6-6 6"));
  voltarAoLado.addEventListener("click", () => {
    if (typeof voltarAChamadaDoPainel === "function") voltarAChamadaDoPainel().catch((falha) => console.warn("voltar à chamada:", falha));
  });
  cartaoRecolhida.append(icone(FONE), novo("small", "ramal-sala-sobre", F.chamadaRecolhida), nomeDaSalaAoLado, quemNaSalaAoLado, voltarAoLado);
  painelDaSala.append(cartaoFora, cartaoRecolhida);
  voz.after(painelDaSala);
  const desenharOPainelAoLado = (snapshot) => {
    const origem = typeof origemDoPainel === "undefined" ? null : origemDoPainel;
    const tipo = origem?.tipo ?? "";
    const aberta = !porId("vista-chamada")?.hidden;
    const estado = tipo === "fora" ? "fora" : tipo === "aqui" && aberta ? "aberta" : tipo === "aqui" || tipo === "outra" ? "recolhida" : "";
    if (painelDaSala.dataset.estado !== estado) painelDaSala.dataset.estado = estado;
    if (tela.dataset.ramalSala !== estado) tela.dataset.ramalSala = estado;
    if (estado !== "recolhida") return;
    if (nomeDaSalaAoLado.textContent !== origem.sala) nomeDaSalaAoLado.textContent = origem.sala;
    const sala = tipo === "aqui" ? snapshot?.voice_rooms?.find((c) => c.occupied_by_us) : null;
    const quem = [origem.servidor, sala ? sala.people.map(nomeDe).join(", ") : ""].filter(Boolean).join(" · ");
    if (quemNaSalaAoLado.textContent !== quem) quemNaSalaAoLado.textContent = quem;
    voltarAoLado.setAttribute("aria-label", F.voltarA(origem.sala));
  };
  CASCA.depoisDeDesenhar.push(desenharOPainelAoLado);
  if (chamada) new MutationObserver(() => desenharOPainelAoLado(desenhado)).observe(chamada, { attributes: true, attributeFilter: ["data-origem"] });
  const vistaDaChamada = porId("vista-chamada");
  if (vistaDaChamada) new MutationObserver(() => desenharOPainelAoLado(desenhado)).observe(vistaDaChamada, { attributes: true, attributeFilter: ["hidden"] });

  // ---- a chamada aberta, no painel da sala ----
  //
  // No protótipo, abrir a chamada não tira a conversa da tela: a grade (e a
  // tela de quem transmite) ocupa o painel ao lado das salas, e a conversa
  // continua embaixo. A vista da chamada é a mesma (`#vista-chamada`, de
  // `tela-chamada.js`); aqui ela só muda de lugar: com espaço (a mesma medida
  // da seção 21 de `ramal.css`) ela mora no painel, e a conversa fica à vista;
  // sem espaço, ou na ligação pessoal, ela volta ao lugar de sempre, no lugar
  // da conversa, como antes. «Recolher» é o «Voltar à conversa» de sempre
  // (`fecharChamada`).
  const espaco = matchMedia("(min-width: 1201px) and (min-height: 681px)");
  const lugarDaVista = vistaDaChamada ? { pai: vistaDaChamada.parentElement, depois: vistaDaChamada.nextSibling } : null;
  const cabecaDaChamada = novo("div", "ramal-sala-cabeca");
  const recolher = novo("button", "ramal-sala-recolher", F.recolher);
  recolher.type = "button";
  recolher.addEventListener("click", () => {
    if (typeof fecharChamada === "function") fecharChamada();
  });
  const conectada = novo("small", "ramal-sala-conectada", F.conectadaAVoz);
  const nomeDaChamada = novo("h2", "ramal-sala-titulo");
  const tituloDaChamada = novo("div", "ramal-sala-cabeca-textos");
  tituloDaChamada.append(conectada, nomeDaChamada);

  // «Ampliar» e «Tela cheia», depois de «Recolher», como no protótipo.
  //
  // «Ampliar» é só lugar: a chamada aberta fica com a altura da conversa (os
  // canais e a conversa saem da frente, as salas ficam à esquerda), e
  // «Restaurar tamanho» devolve. Nada de sala nem de voz muda; a marca é
  // `data-ramal-ampliada` (`ramal.css`, seção 25), e sai sozinha quando a
  // chamada deixa o painel (recolhida, fora da sala, janela estreita).
  //
  // «Tela cheia» é a única do painel (marco 4: o TELA CHEIA do palco e o da
  // própria câmera ficam escondidos aqui, `ramal.css`, seção 28): aparece com
  // uma imagem no palco e aperta o botão do núcleo que leva a ela.
  const ampliar = novo("button", "ramal-sala-ampliar", F.ampliar);
  ampliar.type = "button";
  ampliar.setAttribute("aria-pressed", "false");
  const porAmpliada = (sim) => {
    if (sim) tela.dataset.ramalAmpliada = "sim";
    else delete tela.dataset.ramalAmpliada;
    const palavra = sim ? F.restaurarTamanho : F.ampliar;
    if (ampliar.textContent !== palavra) ampliar.textContent = palavra;
    ampliar.setAttribute("aria-pressed", sim ? "true" : "false");
  };
  ampliar.addEventListener("click", () => {
    const sim = tela.dataset.ramalAmpliada !== "sim";
    // Pessoas aberta mora na fileira da conversa, que sai da frente: fecha
    // junto, como a conversa (e volta pela porta da trilha).
    if (sim && tela.dataset.pessoas === "abertas" && typeof alternarPessoas === "function") alternarPessoas(false);
    porAmpliada(sim);
  });
  const palcoCheio = porId("palco-cheia");
  const telaCheia = novo("button", "ramal-sala-tela-cheia");
  telaCheia.type = "button";
  telaCheia.append(icone("M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5"), document.createTextNode(F.telaCheia));
  // No painel ele é o único (marco 4, item 3; `ramal.css`, seção 28): aperta
  // o TELA CHEIA de quem está no palco, a imagem assistida ou a própria
  // câmera (`#quadro-minha-camera-cheia`, `camera.js`).
  const cheiaDaCamera = porId("quadro-minha-camera-cheia");
  const alvoDaTelaCheia = () => {
    const grade = porId("chamada-grade");
    const quadro = porId("palco-quadro");
    const camera = porId("quadro-minha-camera");
    const comCamera = Boolean(camera && !camera.hidden && camera.closest(".chamada-cartao"));
    const comImagem = Boolean(palcoCheio && !palcoCheio.hidden && quadro && !quadro.hidden);
    if (comCamera && (grade?.dataset.foco === "camera" || !comImagem)) return cheiaDaCamera;
    return comImagem ? palcoCheio : null;
  };
  telaCheia.addEventListener("click", () => alvoDaTelaCheia()?.click());
  const porATelaCheia = () => {
    const some = !alvoDaTelaCheia();
    if (telaCheia.hidden !== some) telaCheia.hidden = some;
  };
  porATelaCheia();
  const olharATelaCheia = new MutationObserver(porATelaCheia);
  for (const [id, atributos] of [["palco-cheia", ["hidden"]], ["palco-quadro", ["hidden"]], ["quadro-minha-camera", ["hidden"]], ["chamada-grade", ["data-foco"]]]) {
    const no = porId(id);
    if (no) olharATelaCheia.observe(no, { attributes: true, attributeFilter: atributos });
  }
  CASCA.depoisDeDesenhar.push(porATelaCheia);
  cabecaDaChamada.append(tituloDaChamada, recolher, ampliar, telaCheia);
  painelDaSala.append(cabecaDaChamada);
  // As três vistas da barra precisam da fileira que a ampliação ocupa.
  for (const aba of [conversa, canais, pessoas]) {
    aba.addEventListener("click", () => porAmpliada(false), true);
  }
  // O Escape, com a chamada ampliada, devolve o tamanho antes de fechar a
  // chamada (no protótipo, o mesmo). O destaque do palco e a tela cheia têm o
  // Escape deles primeiro; uma caixa aberta também.
  window.addEventListener("keydown", (evento) => {
    if (evento.key !== "Escape" || tela.dataset.ramalAmpliada !== "sim") return;
    if (document.body.dataset.cinema || porId("chamada-grade")?.dataset.foco) return;
    if (document.querySelector('[role="dialog"]:not([hidden])')) return;
    evento.preventDefault();
    evento.stopImmediatePropagation();
    porAmpliada(false);
  }, true);
  const porAVista = () => {
    if (!vistaDaChamada || !lugarDaVista) return;
    const aoLado = espaco.matches && tela.dataset.vista !== "ligacao";
    if (tela.dataset.ramalAmpliada === "sim" && (!aoLado || painelDaSala.dataset.estado !== "aberta")) porAmpliada(false);
    const marca = aoLado ? "sim" : "nao";
    if (tela.dataset.ramalChamadaAoLado !== marca) tela.dataset.ramalChamadaAoLado = marca;
    const alvo = aoLado ? painelDaSala : lugarDaVista.pai;
    if (vistaDaChamada.parentElement !== alvo) {
      const focado = document.activeElement;
      if (aoLado) painelDaSala.append(vistaDaChamada);
      else lugarDaVista.pai.insertBefore(vistaDaChamada, lugarDaVista.depois?.parentElement === lugarDaVista.pai ? lugarDaVista.depois : null);
      if (focado && focado !== document.activeElement && focado.isConnected) focado.focus({ preventScroll: true });
    }
    // Com a chamada ao lado, a conversa continua à vista; sem espaço, a grade
    // fica no lugar dela, como sempre foi.
    const aberta = !vistaDaChamada.hidden;
    const conversa = porId("vista-conversa");
    if (conversa && aberta && tela.dataset.vista !== "ligacao") {
      if (conversa.hidden === aoLado) conversa.hidden = !aoLado;
    }
    const sala = typeof origemDoPainel === "undefined" ? null : origemDoPainel?.sala ?? "";
    if (sala !== null && nomeDaChamada.textContent !== sala) nomeDaChamada.textContent = sala;
    pedirAMedida();
  };
  // O palco do painel (marco 4, item 2; `ramal.css`, seção 27) fica com a
  // altura que a fila de nomes deixa: a fila corre embaixo, quebra em quantas
  // linhas os nomes pedirem, e o palco nunca desce de 120 px (com muita gente,
  // a grade rola). Só lê medidas e escreve uma variável; quem vai ao palco é o
  // núcleo que decide.
  const gradeDaChamada = porId("chamada-grade");
  // **Uma parada por pílula** (marco 5, item 1): no painel, a pílula de quem
  // transmite e não está no palco é coberta pelo selo do núcleo
  // (`pintarSeloDaTransmissao`), e o clique em qualquer ponto dela leva a
  // transmissão ao palco. O teclado faz o mesmo: o Tab para no selo (o nome
  // dele diz «Ver a câmera de caio»), e o Enter é o clique. O botão da ficha,
  // por baixo, sai do Tab só enquanto o selo o cobre; a ficha continua na
  // coluna Pessoas. Fora do painel nada muda.
  const umaParadaPorPilula = (noPainel) => {
    for (const cartao of gradeDaChamada.querySelectorAll(":scope > .chamada-cartao")) {
      const abrir = cartao.querySelector(":scope > .chamada-cartao-abrir");
      if (!abrir) continue;
      const coberto = noPainel && Boolean(cartao.querySelector(":scope > .chamada-cartao-selo"));
      if (coberto && abrir.getAttribute("tabindex") !== "-1") abrir.setAttribute("tabindex", "-1");
      else if (!coberto && abrir.dataset.ramalSemTab !== undefined) abrir.removeAttribute("tabindex");
      if (coberto) abrir.dataset.ramalSemTab = "";
      else delete abrir.dataset.ramalSemTab;
    }
  };
  let medindoOPalco = false;
  const medirOPalco = () => {
    medindoOPalco = false;
    if (!gradeDaChamada) return;
    umaParadaPorPilula(Boolean(vistaDaChamada && vistaDaChamada.parentElement === painelDaSala && !vistaDaChamada.hidden));
    if (!vistaDaChamada || vistaDaChamada.parentElement !== painelDaSala || vistaDaChamada.hidden) {
      if (gradeDaChamada.style.getPropertyValue("--ramal-altura-do-palco")) gradeDaChamada.style.removeProperty("--ramal-altura-do-palco");
      return;
    }
    let topo = Infinity;
    let fundo = -Infinity;
    for (const no of gradeDaChamada.children) {
      if (!no.checkVisibility?.() || getComputedStyle(no).getPropertyValue("--ramal-no-palco").trim() === "1") continue;
      const caixa = no.getBoundingClientRect();
      topo = Math.min(topo, caixa.top);
      fundo = Math.max(fundo, caixa.bottom);
    }
    const estilo = getComputedStyle(gradeDaChamada);
    const fila = fundo > topo ? fundo - topo + (parseFloat(estilo.rowGap) || 0) : 0;
    const livre = gradeDaChamada.clientHeight - (parseFloat(estilo.paddingTop) || 0) - (parseFloat(estilo.paddingBottom) || 0);
    const altura = `${Math.max(120, Math.floor(livre - fila))}px`;
    if (gradeDaChamada.style.getPropertyValue("--ramal-altura-do-palco") !== altura) gradeDaChamada.style.setProperty("--ramal-altura-do-palco", altura);
  };
  const pedirAMedida = () => {
    if (medindoOPalco) return;
    medindoOPalco = true;
    requestAnimationFrame(medirOPalco);
  };
  if (gradeDaChamada) {
    new ResizeObserver(pedirAMedida).observe(gradeDaChamada);
    new MutationObserver(pedirAMedida).observe(gradeDaChamada, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["hidden", "data-foco", "data-destacado", "data-video"] });
  }
  porAVista();
  pedirAMedida();
  espaco.addEventListener("change", porAVista);
  new MutationObserver(porAVista).observe(tela, { attributes: true, attributeFilter: ["data-vista"] });
  if (vistaDaChamada) new MutationObserver(porAVista).observe(vistaDaChamada, { attributes: true, attributeFilter: ["hidden"] });
  const conversaDaSessao = porId("vista-conversa");
  if (conversaDaSessao) new MutationObserver(porAVista).observe(conversaDaSessao, { attributes: true, attributeFilter: ["hidden"] });
  CASCA.depoisDeDesenhar.push(porAVista);

  // ---- conversa: controles do Ramal v5 ----
  // Mantém os botões, seus nomes acessíveis, atalhos e ouvintes. A mesma
  // faixa que já informa a edição escolhe o rótulo visível Enviar/Salvar.
  const buscar = porId("botao-buscar");
  buscar?.replaceChildren(
    icone("M16 16l5 5M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0"),
    rotulo(F.buscar),
  );
  const nomeDoCanal = porId("linha-nome");
  if (buscar && nomeDoCanal) {
    porId("campo-busca")?.setAttribute("aria-labelledby", [buscar.id, nomeDoCanal.id].join(" "));
  }
  porId("busca-anterior")?.replaceChildren(icone("M12 20V4m-7 7 7-7 7 7"));
  porId("busca-proxima")?.replaceChildren(icone("M12 4v16m-7-7 7 7 7-7"));
  const fecharBusca = porId("busca-fechar");
  if (fecharBusca) {
    fecharBusca.setAttribute("aria-label", fecharBusca.title);
    fecharBusca.replaceChildren(icone("M6 6l12 12M18 6 6 18"));
  }
  porId("botao-anexar")?.replaceChildren(icone("M6 2h8l4 4v16H6zM14 2v5h4m-9 5h6m-6 4h6"));
  const enviar = porId("botao-enviar");
  if (enviar) {
    const seta = icone("m4 11 16-7-6 17-3-7zm7 3 9-10");
    seta.classList.add("compor-enviar-seta");
    enviar.replaceChildren(seta, rotulo(enviar.textContent.trim()), novo("span", "ramal-salvar", F.salvar));
  }

  // Ao sair da tela cheia ou aumentar o rascunho, a lista pode encolher
  // sem uma nova mensagem. Acompanhe o fim só para quem já estava nele.
  const historico = porId("lista-mensagens");
  if (historico) {
    let acompanhar = true;
    let largura = 0;
    let altura = 0;
    let topo = 0;
    let inicioOculto = null;
    let realceDeixado = null;
    const campoBusca = porId("campo-busca");
    const realceAtual = () => campoBusca?.value ? historico.querySelector(".realce-atual") : null;
    const aparece = alvo => {
      const lista = historico.getBoundingClientRect();
      const marca = alvo.getBoundingClientRect();
      return marca.top >= lista.top - 1 && marca.bottom <= lista.bottom + 1;
    };
    const lembrarLeitura = () => {
      // No WebKit, a rolagem da medida anterior pode chegar já na nova.
      // Não a confunda com alguém subindo para ler, nem meça a vista oculta.
      if (!altura || historico.clientHeight !== altura || historico.clientWidth !== largura) return;
      topo = historico.scrollTop;
      acompanhar = historico.scrollHeight - altura - topo <= 1;
      // Se a pessoa rolou para ler outro trecho, não a puxe de volta.
      const alvo = realceAtual();
      realceDeixado = alvo && !aparece(alvo) ? alvo : null;
    };
    historico.addEventListener("scroll", lembrarLeitura, { passive: true });
    new ResizeObserver(() => {
      altura = historico.clientHeight;
      largura = historico.clientWidth;
      if (!altura) {
        inicioOculto = historico.querySelector("[data-mensagem-id]");
        return;
      }
      // A busca pode encontrar a palavra no mesmo quadro em que a barra
      // encolhe a conversa. A ocorrência escolhida tem prioridade sobre o fim.
      const alvo = realceAtual();
      if (alvo && alvo !== realceDeixado) {
        if (!aparece(alvo)) alvo.scrollIntoView({ block: "center" });
      } else if (acompanhar) {
        historico.scrollTop = historico.scrollHeight;
      } else if (inicioOculto && historico.scrollTop === 0 &&
                 inicioOculto === historico.querySelector("[data-mensagem-id]")) {
        // O WebKit pode zerar a rolagem ao esconder a conversa. Só recupere
        // a posição se a lista ainda começa pela mesma mensagem.
        historico.scrollTop = topo;
      }
      inicioOculto = null;
      lembrarLeitura();
    }).observe(historico);
  }

  // ---- o tema do servidor (MOD) sobre a moldura ----
  //
  // O tema de um MOD escreve as cores dele no estilo de `#tela-sessao`, nos
  // tokens que a API conhece (`TEMA_DA_API`, `base.js`). A moldura lê os
  // `--seele-ramal-*`, então cada cor que o tema escreveu é repetida, aqui, nos
  // tokens do ramal que fazem o mesmo papel — o mesmo mapa do protótipo
  // aprovado (`[data-estilo]` no `tokens.css` dele). Sem tema, nada é escrito e
  // a moldura fica com a paleta pessoal; o tema sai, as cópias saem junto. Só
  // cor: quem decide se o tema vale continua sendo `escreverOTemaDaSessao`.
  const PAPEIS_DO_TEMA = Object.freeze({
    // A coluna de canais fica sobre o fundo do tema, e não sobre o painel como
    // no protótipo: a 2.0 garante que o tema chega atrás dos canais
    // (`bancada/tema-do-servidor.cjs`).
    fundo: ["fundo", "mapa", "selecao", "canal-fundo"],
    painel: ["painel", "trilho", "pressionado", "campo"],
    texto: ["texto", "trilho-texto"],
    apagado: ["secundario", "forte", "trilho-secundario"],
    acento: ["placa-texto", "selecao-texto", "marca-canal"],
    borda: ["borda", "filete", "trilho-hover", "linha-ramo"],
  });
  /** A luminância relativa (WCAG) de um `#rrggbb`, que é o que a API aceita. */
  const luminancia = (hex) => {
    const canal = (i) => {
      const v = parseInt(hex.slice(i, i + 2), 16) / 255;
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * canal(1) + 0.7152 * canal(3) + 0.0722 * canal(5);
  };
  let espelhando = false;
  const espelharOTema = () => {
    if (espelhando) return;
    espelhando = true;
    try {
      for (const [chave, papeis] of Object.entries(PAPEIS_DO_TEMA)) {
        const valor = tela.style.getPropertyValue(TEMA_DA_API[chave]).trim();
        for (const papel of papeis) {
          const token = `--seele-ramal-${papel}`;
          if (valor && tela.style.getPropertyValue(token) !== valor) tela.style.setProperty(token, valor);
          else if (!valor && tela.style.getPropertyValue(token)) tela.style.removeProperty(token);
        }
      }
      // A claridade do pacote: o fundo dele, ou escuro quando ele não declara
      // fundo (a API mede o tema contra o produto escuro). Sem tema, nada.
      const comTema = Object.values(TEMA_DA_API).some((token) => tela.style.getPropertyValue(token).trim());
      const fundo = tela.style.getPropertyValue(TEMA_DA_API.fundo).trim();
      const avisos = !comTema ? null : fundo && luminancia(fundo) > 0.4 ? "claro" : "escuro";
      if (avisos && tela.dataset.avisos !== avisos) tela.dataset.avisos = avisos;
      else if (!avisos && tela.dataset.avisos) delete tela.dataset.avisos;
    } finally {
      espelhando = false;
    }
  };
  espelharOTema();
  new MutationObserver(espelharOTema).observe(tela, { attributes: true, attributeFilter: ["style"] });

  // ---- a sala como ramal ----
  //
  // `vestirASalaComoItem` (`tela-sessao.js`) continua montando a linha: o botão
  // inteiro entra na sala, ou volta à chamada. Aqui ele só ganha, dentro dele,
  // o que o ramal mostra: «Você está aqui», quantas pessoas e o verbo, que é o
  // começo do nome acessível que a linha já tem.
  const vestirAntes = CASCA.vestirASala;
  CASCA.vestirASala = (item, sala, snapshot) => {
    vestirAntes(item, sala, snapshot);
    const ir = item.querySelector("button[data-voice_room]");
    if (!ir) return;
    // O contador da sala continua o mesmo nó (`.voice_room-conta`), agora com
    // a palavra: «2 pessoas», e não só «2».
    const conta = ir.querySelector(".voice_room-conta") ?? novo("span", "voice_room-conta");
    conta.classList.add("voice_room-lugares");
    conta.textContent = F.lugares(sala.people.length);
    if (sala.occupied_by_us) ir.append(" ", novo("span", "voice_room-aqui-ramal", F.aqui));
    // O nome acessível acompanha o texto visível, na mesma ordem. Assim
    // «Conectar» e «Ver sala» também funcionam como comandos de voz.
    const verbo = novo("span", "voice_room-verbo", sala.occupied_by_us ? F.verSala : F.conectar);
    if (sala.occupied_by_us) verbo.prepend(icone(FONE));
    ir.append(" ", conta, " ", verbo);
    const partes = [sala.name, sala.occupied_by_us && F.aqui, conta.textContent, verbo.textContent];
    ir.setAttribute("aria-label", partes.filter(Boolean).join(", ") + ". " + F.limiteDaSala(sala.limit));
    // A seta à esquerda abre e fecha quem está na sala, que o retrato já traz
    // (`.voice_room-dentro`): fechada, como no protótipo. É só mostrar o que já
    // está na tela; espiar a sala sem entrar (ouvir, ver a tela) não existe.
    const cabecaDaLinha = item.querySelector(".canal-cabeca");
    const dentro = item.querySelector(".voice_room-dentro");
    if (cabecaDaLinha && dentro) {
      const chave = String(sala.id);
      dentro.id ||= `ramal-quem-esta-${chave}`;
      let seta = cabecaDaLinha.querySelector(":scope > .ramal-sala-seta");
      if (!seta) {
        seta = novo("button", "ramal-sala-seta");
        seta.type = "button";
        seta.append(icone("m9 6 6 6-6 6"));
        seta.addEventListener("click", () => {
          const aberta = !salasAbertas.has(seta.dataset.sala);
          if (aberta) salasAbertas.add(seta.dataset.sala);
          else salasAbertas.delete(seta.dataset.sala);
          marcarAberta(seta.closest("li"), seta, aberta);
        });
        cabecaDaLinha.prepend(seta);
      }
      seta.dataset.sala = chave;
      seta.setAttribute("aria-controls", dentro.id);
      seta.setAttribute("aria-label", F.quemEsta(sala.name));
      marcarAberta(item, seta, salasAbertas.has(chave));
    }
  };
  const salasAbertas = new Set();
  const marcarAberta = (item, seta, aberta) => {
    if (!item) return;
    const marca = aberta ? "sim" : "nao";
    if (item.dataset.ramalAberta !== marca) item.dataset.ramalAberta = marca;
    if (seta.getAttribute("aria-expanded") !== String(aberta)) seta.setAttribute("aria-expanded", String(aberta));
  };

  // «Salas de voz 3 salas»: o contador ao lado do título.
  const tituloDasSalas = cabecaDasSalas?.querySelector(".painel-titulo");
  const contaDasSalas = novo("small", "ramal-salas-conta");
  tituloDasSalas?.append(contaDasSalas);
  CASCA.depoisDeDesenhar.push((snapshot) => {
    const quantas = Array.isArray(snapshot?.voice_rooms) ? snapshot.voice_rooms.length : 0;
    const texto = F.salas(quantas);
    if (contaDasSalas.textContent !== texto) contaDasSalas.textContent = texto;
  });

  // A data no alto do canal, como no protótipo («10 de dezembro»): o dia de hoje.
  const dataDoCanal = novo("time", "ramal-data");
  buscar?.before(dataDoCanal);
  const formatoDoDia = new Intl.DateTimeFormat("pt-BR", { day: "numeric", month: "long" });
  CASCA.depoisDeDesenhar.push(() => {
    const hoje = new Date();
    const dia = formatoDoDia.format(hoje);
    if (dataDoCanal.textContent !== dia) {
      dataDoCanal.textContent = dia;
      dataDoCanal.dateTime = hoje.toISOString().slice(0, 10);
    }
  });
})();
