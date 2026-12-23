// Onde você já esteve: os servidores conhecidos, e um campo para outro.
//
// # O que esta camada muda de comportamento
//
// A comp da 0.9.0 tira o endereço da tela de entrada e o traz para aqui. O
// ganho é o caso comum: quem já usou o produto volta ao mesmo lugar, e voltar
// deixa de ser digitar um endereço para virar apertar uma linha.
//
// O campo continua embaixo porque o caso raro não pode sumir — e ele aceita
// tanto o endereço cru quanto um `seele://`, que é a forma em que alguém manda
// um servidor para outra pessoa.
//
// # O que ela não decide
//
// Como se conecta. Ela chama o que a tela de entrada já chamava; a diferença é
// só de onde vem o endereço.

"use strict";

/** Para onde o teclado volta quando esta camada fecha. */
let focoAntesDosServidores = null;

/**
 * Quando foi a última visita, em palavra.
 *
 * Relativo e não a data: «há 3 dias» responde a pergunta que se faz olhando
 * esta lista — *qual destes eu usei por último* —, e uma data obriga quem lê a
 * fazer a subtração de cabeça.
 */
function quandoFoi(segundos) {
  if (!segundos) return "";
  const agora = Math.floor(Date.now() / 1000);
  const passou = Math.max(0, agora - segundos);
  if (passou < 60) return "agora há pouco";
  if (passou < 3600) return `há ${Math.floor(passou / 60)} min`;
  if (passou < 86_400) return `há ${Math.floor(passou / 3600)} h`;
  return `há ${Math.floor(passou / 86_400)} d`;
}

/**
 * A sigla de duas letras de um servidor guardado, como o «CV» do protótipo
 * (`Entry.tsx`, `iniciais`): as iniciais das duas primeiras palavras do nome,
 * sem «do», «da», «de», «e»; sem nome, as duas primeiras do endereço.
 */
function siglaDoConhecido(conhecido) {
  const nome = (conhecido.nome ?? "").trim();
  if (nome) {
    const palavras = (nome.match(/\S+/g) ?? []).filter((p) => !/^(d[aeo]s?|e)$/i.test(p));
    const letras = palavras.slice(0, 2).map((p) => Array.from(p)[0] ?? "").join("");
    if (palavras.length === 1) return Array.from(palavras[0]).slice(0, 2).join("").toLocaleUpperCase("pt-BR");
    if (letras) return letras.toLocaleUpperCase("pt-BR");
  }
  return Array.from(siglaDoAlvo(conhecido.alvo)).slice(0, 2).join("");
}

/**
 * **Os nomes `seele://` já conferidos, pelo código do servidor** (pedido do
 * dono de 04/12, «nada de IP à vista»). Quem confere é o Rust
 * (`nomes_dos_servidores`): o serviço de contas assina o par nome–código, e
 * o app confere a assinatura antes de guardar. `null` é «perguntado, sem
 * nome»; ausente é «ainda não perguntado».
 */
const NOMES_DOS_CODIGOS = new Map();

/**
 * **O que vai embaixo do nome de um servidor**: o `seele://nome` dele, se
 * houver um conferido; senão o código do servidor (`XXXXX-XXXXX-XXXXX-XXXXX`,
 * a identidade dele, ADR 0069). **Nunca o IP:porta**: o endereço fica em
 * Configurações › Este servidor › Conexão. Vazio quando não há nem um nem
 * outro (uma linha gravada antes de a lista guardar a impressão).
 */
function apoioDoServidor(codigo) {
  if (!codigo) return "";
  const nome = NOMES_DOS_CODIGOS.get(codigo);
  return nome ? `seele://${nome}` : codigo;
}

function apoioDoConhecido(conhecido) {
  return apoioDoServidor(conhecido.codigo);
}

/**
 * Pergunta os nomes dos códigos que ainda não foram perguntados, e redesenha
 * as linhas de apoio que mudaram. Um app sem o comando (o navegador, uma
 * versão anterior) fica com o código.
 */
async function conhecerOsNomes(codigos) {
  const faltam = [...new Set(codigos.filter((c) => c && !NOMES_DOS_CODIGOS.has(c)))];
  if (faltam.length === 0) return false;
  for (const codigo of faltam) NOMES_DOS_CODIGOS.set(codigo, null);
  let achados = {};
  try {
    const pedido = invoke("nomes_dos_servidores", { codigos: faltam });
    // A pergunta dos nomes é a que guarda os selos: quem os lê espera ela.
    nomesEmVoo = Promise.resolve(pedido).catch(() => null);
    achados = (await pedido) ?? {};
  } catch (falha) {
    console.debug("nomes_dos_servidores:", falha);
    return false;
  }
  let mudou = false;
  for (const [codigo, nome] of Object.entries(achados)) {
    if (typeof nome === "string" && nome && NOMES_DOS_CODIGOS.get(codigo) !== nome) {
      NOMES_DOS_CODIGOS.set(codigo, nome);
      mudou = true;
    }
  }
  if (mudou) {
    for (const no of document.querySelectorAll(".servidor-endereco[data-codigo]")) {
      const apoio = apoioDoServidor(no.dataset.codigo);
      if (no.textContent !== apoio) no.textContent = apoio;
    }
  }
  return mudou;
}

/** A última pergunta dos nomes, enquanto ela não volta (`conhecerOsSelos`). */
let nomesEmVoo = Promise.resolve();

/**
 * **Os selos dos servidores, pelo código** (escolha do dono de 04/12: o
 * brilho no cartão de um servidor de conta Premium). Quem confere é o Rust
 * (`selos_dos_servidores`): o selo é assinado pelo serviço de contas sobre o
 * código do servidor — que sai da impressão que o app conferiu —, e o Rust
 * confere assinatura, código e validade a cada leitura. Nada aqui vem do
 * servidor. `null` é «perguntado, sem selo».
 */
const SELOS_DOS_CODIGOS = new Map();

/** Os tipos que a tela conhece, e os que brilham («beta» só leva o carimbo). */
const TIPOS_DE_SELO = new Set(["premium", "premium_beta", "beta"]);
const TIPOS_QUE_BRILHAM = new Set(["premium", "premium_beta"]);

/**
 * Um só observador para todos os brilhos: o cartão que sai da tela para a
 * faixa dele (`data-parado`), que volta a andar quando ele reaparece. Vigia o
 * **cartão**, e não a faixa: parada, ela fica fora do banner, recortada, e
 * nunca contaria como à vista. Sem o observador (um motor antigo), o brilho
 * anda sempre — é só `transform`.
 */
let vigiaDosBrilhos = null;
function vigiarOBrilho(botao) {
  if (typeof IntersectionObserver !== "function") return;
  vigiaDosBrilhos ??= new IntersectionObserver((vistas) => {
    for (const vista of vistas) {
      vista.target.querySelector(".servidor-brilho")?.toggleAttribute("data-parado", !vista.isIntersecting);
    }
  });
  vigiaDosBrilhos.observe(botao);
}

/**
 * **Veste o cartão com o selo que vale agora**, ou o despe: `data-selo` com o
 * tipo (o carimbo lê), e a classe `premium` com a faixa de luz
 * (`.servidor-brilho`, `camada-servidores.css`) só nos tipos Premium. A faixa
 * passa no banner, quando há; sem banner, no cartão inteiro.
 */
function vestirOSelo(botao) {
  const selo = SELOS_DOS_CODIGOS.get(botao.dataset.codigo);
  const vale = Boolean(selo) && selo.valido_ate > Date.now() / 1000;
  if (vale) botao.dataset.selo = selo.tipo;
  else delete botao.dataset.selo;
  // O dono já tirou do selo o que desligou (o serviço o rebaixa); aqui sai o
  // que quem vê desligou (`efeitoDosOutrosLigado`, CONFIGURAÇÕES › APARÊNCIA).
  pintarOCarimbo(botao, vale && efeitoDosOutrosLigado("carimbo") ? selo.tipo : null);
  const brilha = vale && TIPOS_QUE_BRILHAM.has(selo.tipo) && efeitoDosOutrosLigado("brilho");
  botao.classList.toggle("premium", brilha);
  const antes = botao.querySelector(".servidor-brilho");
  if (!brilha) {
    if (antes) {
      vigiaDosBrilhos?.unobserve(botao);
      antes.remove();
    }
    return;
  }
  if (antes) return;
  const brilho = elemento("span", "servidor-brilho");
  brilho.setAttribute("aria-hidden", "true");
  (botao.querySelector(":scope > .servidor-banner:not([hidden])") ?? botao).append(brilho);
  vigiarOBrilho(botao);
}

/**
 * **Mostra ou esconde o banner do cartão** (2.0.6): só o que já carregou, e
 * só se quem vê não desligou os banners (`efeitoDosOutrosLigado("banner")`,
 * CONFIGURAÇÕES › APARÊNCIA). O brilho e o carimbo moram no banner quando ele
 * aparece, e no cartão quando não: mudando, eles saem e o selo os veste de
 * novo no lugar certo.
 */
function vestirOBanner(botao) {
  const faixa = botao.querySelector(":scope > .servidor-banner");
  if (!faixa) return;
  // O Início compacto só mostra o ícone e o nome. A faixa volta na lista
  // completa. Brilho e carimbo precisam ficar onde a pessoa os vê.
  const compacto = CASCA.inicioCompacto && botao.closest("#boot-servidores");
  const mostra = !compacto && faixa.dataset.carregado !== undefined && efeitoDosOutrosLigado("banner");
  if (faixa.hidden === !mostra) return;
  faixa.hidden = !mostra;
  if (mostra) botao.dataset.banner = "";
  else delete botao.dataset.banner;
  const brilho = botao.querySelector(".servidor-brilho");
  if (brilho) {
    vigiaDosBrilhos?.unobserve(botao);
    brilho.remove();
  }
  botao.querySelector(".servidor-carimbo")?.remove();
  if (botao.dataset.codigo) vestirOSelo(botao);
}

/** Os selos de dono que ganham o carimbo da bancada (2.0.3): os da turma. */
const TIPOS_DA_BANCADA = new Set(["beta", "premium_beta"]);

/**
 * **O carimbo da bancada** (2.0.3, maquete 5 do programa beta): o servidor
 * cujo dono é da turma beta ganha a pílula «bancada beta» no canto do banner
 * (sem banner, embaixo do nome) e as barras de teste na base. **Parado**:
 * o movimento é do Premium (o brilho de `vestirOSelo`), e os dois não
 * disputam o mesmo pedaço do cartão. Só com o selo do dono conferido pelo
 * Rust e na validade; desenho, e não conteúdo: `aria-hidden`.
 */
function pintarOCarimbo(botao, tipo) {
  const carimbo = botao.querySelector(".servidor-carimbo");
  const barras = botao.querySelector(":scope > .servidor-barras");
  if (!TIPOS_DA_BANCADA.has(tipo)) {
    carimbo?.remove();
    barras?.remove();
    return;
  }
  if (!carimbo) {
    const novo = elemento("span", "servidor-carimbo");
    novo.setAttribute("aria-hidden", "true");
    novo.append(glifo("selo-turma"), elemento("span", null, "bancada beta"));
    // No banner, o canto de baixo; sem banner, embaixo do nome, no fluxo do
    // texto (no canto, ele disputaria o lugar do «Abrir →»).
    (botao.querySelector(":scope > .servidor-banner:not([hidden])") ?? botao.querySelector(":scope > .servidor-texto") ?? botao).append(novo);
  }
  if (!barras) {
    const novas = elemento("span", "servidor-barras");
    novas.setAttribute("aria-hidden", "true");
    botao.append(novas);
  }
}

function vestirOsSelos() {
  for (const botao of document.querySelectorAll(".servidor-linha[data-codigo]")) vestirOSelo(botao);
}

/** O relógio que tira o brilho na hora em que o selo vence. */
let fimDoSelo = null;
function vigiarOFimDosSelos() {
  clearTimeout(fimDoSelo);
  const agora = Date.now() / 1000;
  const fins = [...SELOS_DOS_CODIGOS.values()]
    .filter((selo) => selo && selo.valido_ate > agora)
    .map((selo) => selo.valido_ate);
  if (fins.length === 0) return;
  const espera = Math.min((Math.min(...fins) - agora) * 1000 + 500, 2 ** 31 - 1);
  fimDoSelo = setTimeout(() => {
    vestirOsSelos();
    vigiarOFimDosSelos();
  }, espera);
}

/**
 * Pergunta ao Rust os selos dos códigos ainda não perguntados — depois da
 * pergunta dos nomes, que é a que os traz do serviço — e veste os cartões.
 * Um app sem o comando (o navegador, uma versão anterior) fica sem brilho.
 */
async function conhecerOsSelos(codigos) {
  await nomesEmVoo;
  const faltam = [...new Set(codigos.filter((c) => c && !SELOS_DOS_CODIGOS.has(c)))];
  if (faltam.length > 0) {
    for (const codigo of faltam) SELOS_DOS_CODIGOS.set(codigo, null);
    let achados = {};
    try {
      achados = (await invoke("selos_dos_servidores", { codigos: faltam })) ?? {};
    } catch (falha) {
      console.debug("selos_dos_servidores:", falha);
    }
    for (const [codigo, selo] of Object.entries(achados)) {
      if (selo && TIPOS_DE_SELO.has(selo.tipo) && Number.isFinite(selo.valido_ate)) {
        SELOS_DOS_CODIGOS.set(codigo, { tipo: selo.tipo, valido_ate: selo.valido_ate });
      }
    }
    vigiarOFimDosSelos();
  }
  vestirOsSelos();
}

/**
 * **Os selos de novo, ao vivo** (2.0.6): um dono ligou ou desligou o brilho
 * ou o carimbo. Quem avisa é a espera longa da conta
 * (`seele://efeitos-premium`, com a marca global dos efeitos), a escolha
 * feita aqui mesmo (`camada-conta.js`) ou, sem a espera, o relógio de reserva
 * abaixo. O Rust esquece os selos guardados, a pergunta dos nomes os traz de
 * novo, e os cartões se vestem com o que veio. Os à vista vão primeiro.
 */
async function renovarOsSelos() {
  const aVista = [...document.querySelectorAll(".servidor-linha[data-codigo]")]
    .map((botao) => botao.dataset.codigo)
    .filter(Boolean);
  const codigos = [...new Set([...aVista, ...SELOS_DOS_CODIGOS.keys()])];
  try {
    await invoke("esquecer_selos_dos_servidores");
  } catch (falha) {
    console.debug("esquecer_selos_dos_servidores:", falha);
    return;
  }
  if (codigos.length === 0) return;
  const pedido = invoke("nomes_dos_servidores", { codigos });
  nomesEmVoo = Promise.resolve(pedido).catch(() => null);
  try {
    await pedido;
  } catch (falha) {
    console.debug("nomes_dos_servidores:", falha);
  }
  SELOS_DOS_CODIGOS.clear();
  await conhecerOsSelos(codigos);
}

/** A última marca dos efeitos vista; `null` antes da primeira. */
let marcaDosEfeitosVista = null;

/** A marca andou: os selos de novo. A primeira só é guardada. */
function marcaDosEfeitosChegou(marca) {
  if (!Number.isFinite(marca)) return;
  const antes = marcaDosEfeitosVista;
  marcaDosEfeitosVista = marca;
  if (antes !== null && antes !== marca) renovarOsSelos();
}

/**
 * **O relógio de reserva** (provisório, escolha do coordenador): enquanto a
 * espera longa da conta não traz `seele://efeitos-premium`, a marca pública é
 * perguntada a cada minuto, só com a janela à vista e cartões na tela. Um
 * pedido pequeno, sem cache, sem sessão. Desde a junção com o tempo real
 * (2.0.7), a primeira resposta da espera já avisa (`alinhou`), e o relógio
 * para ali: ele fica só para quem não tem conta aberta ou fala com um serviço
 * sem a espera.
 */
const RELOGIO_DA_MARCA_MS = 60_000;
let relogioDaMarca = null;
let esperaLongaDosEfeitos = false;
function armarORelogioDaMarca() {
  if (relogioDaMarca !== null || esperaLongaDosEfeitos || typeof setInterval !== "function") return;
  relogioDaMarca = setInterval(async () => {
    if (document.visibilityState === "hidden") return;
    if (!document.querySelector(".servidor-linha[data-codigo]")) return;
    try {
      marcaDosEfeitosChegou(await invoke("marca_dos_efeitos"));
    } catch (falha) {
      console.debug("marca_dos_efeitos:", falha);
    }
  }, RELOGIO_DA_MARCA_MS);
}

// A espera longa da conta (o tempo real): a marca andou, agora. Com ela, o
// relógio de reserva para.
listen("seele://efeitos-premium", (mensagem) => {
  esperaLongaDosEfeitos = true;
  clearInterval(relogioDaMarca);
  relogioDaMarca = null;
  const marca = Number(mensagem?.payload?.marca);
  // A primeira resposta da espera só alinha: guarda a marca, e renova só se
  // o relógio já tinha visto outra.
  if (mensagem?.payload?.alinhou === true) {
    marcaDosEfeitosChegou(marca);
    return;
  }
  if (Number.isFinite(marca) && marca === marcaDosEfeitosVista) return;
  marcaDosEfeitosVista = Number.isFinite(marca) ? marca : marcaDosEfeitosVista;
  renovarOsSelos();
});
// Quem vê mudou a escolha: os cartões se vestem de novo, sem rede.
document.addEventListener("seele:efeitos-dos-outros", () => {
  for (const botao of document.querySelectorAll(".servidor-linha")) vestirOBanner(botao);
  vestirOsSelos();
});

/**
 * **As imagens grandes de um servidor guardado** — o banner e o ícone
 * animado —, que não vêm na lista: cada uma pode ter centenas de KiB, e a
 * lista é lida mais de uma vez por desenho. Pedidas uma vez por visita (a
 * chave leva `visto_em`, que anda a cada entrada no servidor).
 */
const IMAGENS_DOS_CONHECIDOS = new Map();

/** Os comandos de cada imagem guardada, escritos por inteiro (`frontend.rs` os procura). */
const PEDIDOS_DE_IMAGEM_DO_CONHECIDO = Object.freeze({
  banner_do_conhecido: (alvo) => invoke("banner_do_conhecido", { alvo }),
  icone_animado_do_conhecido: (alvo) => invoke("icone_animado_do_conhecido", { alvo }),
});

/**
 * **A versão das imagens de cada endereço**, que entra na chave do cache
 * acima: anda quando a aparência real de um servidor da VPS trocou o banner
 * ou o ícone animado guardados (`trazerAsAparenciasDaVps`) sem que ninguém
 * entrasse nele — aí o `visto_em` não anda, e o cache daria a imagem velha.
 */
const VERSAO_DAS_IMAGENS = new Map();

/**
 * **Na página, a imagem de um servidor da VPS vem da conta** (relato do dono
 * de 19/12: «os cards dos servidores não mostram as imagens e o banner na
 * tela inicial»). A página não guarda imagens de servidores, e o banner e o
 * ícone animado dos comandos do app são recusados aqui; mas a conta titular
 * tem a aparência real de cada servidor dela na VPS (a mesma do painel), e a
 * baixa pelo hash. O ícone sem animação vai pelo mesmo caminho.
 */
function imagemDaVpsNaPagina(comando, conhecido) {
  const aparencia = conhecido.aparenciaDaVps;
  const imagem = comando === "banner_do_conhecido" ? aparencia?.banner : (aparencia?.icone_animado ?? aparencia?.icone);
  if (!imagem || typeof contaDaPagina !== "function") return Promise.resolve(null);
  return contaDaPagina().imagemDaVps(conhecido.vpsId, imagem.sha256);
}

function imagemDoConhecido(comando, conhecido) {
  const daVpsNaPagina = PONTE_NO_LUGAR_DO_TAURI && conhecido.aparenciaDaVps;
  const versao = VERSAO_DAS_IMAGENS.get(conhecido.alvo) ?? 0;
  const chave = daVpsNaPagina
    ? `${comando}|vps|${conhecido.vpsId}|${JSON.stringify(conhecido.aparenciaDaVps)}`
    : `${comando}|${conhecido.alvo}|${conhecido.visto_em ?? 0}|${versao}`;
  let pedido = IMAGENS_DOS_CONHECIDOS.get(chave);
  if (!pedido) {
    pedido = Promise.resolve()
      .then(() => (daVpsNaPagina ? imagemDaVpsNaPagina(comando, conhecido) : PEDIDOS_DE_IMAGEM_DO_CONHECIDO[comando](conhecido.alvo)))
      .catch(() => null)
      .then((uri) => (typeof uri === "string" && uri.startsWith("data:image/") ? uri : null));
    IMAGENS_DOS_CONHECIDOS.set(chave, pedido);
    while (IMAGENS_DOS_CONHECIDOS.size > 24) {
      IMAGENS_DOS_CONHECIDOS.delete(IMAGENS_DOS_CONHECIDOS.keys().next().value);
    }
  }
  return pedido;
}

// ------------------------------------------- as sessões abertas, no cartão
//
// **O estado mora no próprio cartão** (2.0.3, pedido do dono de 04/12). A
// entrada tinha, embaixo dos cartões, uma segunda lista com os mesmos
// servidores («2 conversas continuam abertas…», VOLTAR e SAIR em cada um), que
// duplicava os cartões e mostrava o IP. Agora o cartão de um servidor
// conectado diz «conectado» (o ponto verde do operador), e só: o botão continua
// «Abrir →», e abrir leva à sessão aberta (`verSessao`, sem conexão nova).
// **Nada de «Voltar» nem «Desconectar» no cartão** (decisão do dono sobre a
// primeira versão: «o botão deve sempre ser abrir nos servidores; voltar e
// desconectar não fazem sentido em nenhum dos casos»). Desconectar é o «Sair do
// servidor» de dentro da sessão (`menu-servidor.js`, `celular-ajustes.js`).
// Um servidor conectado que não está na lista (entrou pelo endereço digitado,
// por uma ligação) ganha um cartão igual enquanto estiver conectado, sem o
// «Remover», que não teria o que esquecer. O servidor desta máquina não: o
// «Você continua hospedando» já leva a ele.

/** A última lista que a entrada desenhou (`undefined` antes da primeira leitura). */
let conhecidosDaEntrada;

/** O que dos cartões depende das sessões, na última vez que eles foram desenhados. */
let assinaturaDasSessoesNosCartoes = "";

/** As sessões abertas (`camada-sessoes.js`), ou nenhuma sem o contrato. */
function sessoesAbertas() {
  if (typeof variasSessoes !== "function" || !variasSessoes()) return [];
  return sessoesNaTela.filter((s) => s.enlace !== "encerrada" && s.carimbo?.sessao != null);
}

/**
 * A sessão aberta do servidor deste cartão: pelo código do servidor (a
 * identidade dele, qualquer que tenha sido o endereço), senão pelo endereço.
 */
function sessaoDoConhecido(conhecido, abertas) {
  return abertas.find((s) =>
    (s.codigo && conhecido.codigo && s.codigo === conhecido.codigo) || s.endereco === conhecido.alvo) ?? null;
}

/**
 * O cartão de uma sessão sem cartão na lista, montado como o de um conhecido.
 * Nunca o endereço à vista: o `seele://`, o código, ou «ligação».
 */
function conhecidoDaSessao(s) {
  return {
    alvo: s.endereco,
    apelido: "",
    nome: (s.nome ?? "").trim() || "servidor sem nome",
    codigo: s.codigo ?? null,
    visto_em: null,
    ligacao: s.ligacao != null || s.onde === "Pessoal",
    // Não está na lista: o cartão vive enquanto a sessão vive.
    daSessao: true,
  };
}

// ---------------------------------------------- os servidores da conta e da VPS
//
// **Entrar na conta traz os servidores para cá** (relato do dono de 05/12:
// «entrei na minha máquina Windows, coloquei minha conta, e ele não puxou os
// servidores para a lista de servidores da tela inicial»). A rodada da conta
// grava os servidores que chegaram nos conhecidos, e o Rust avisa
// (`seele://servidores-da-conta`, `conta::sincronizar_e_avisar`); a CONTA
// avisa também quando a pessoa entra, troca ou sai (`seele:servidores-da-conta`,
// `camada-conta.js`). Antes, a lista só era relida quando a `#tela-boot`
// trocava de `hidden`, e as CONFIGURAÇÕES são um diálogo sobre ela: os
// servidores estavam no disco e só apareciam ao reabrir o app.
//
// **Os da VPS do titular** vêm do serviço de contas
// (`servidores_na_vps_da_conta`): um servidor que a frota criou e em que este
// aparelho nunca entrou também é da pessoa. Ganha cartão o que ainda não está
// entre os conhecidos (pelo código), entra por `#CÓDIGO` (ADR 0069) e não tem
// «Remover»: não está na lista deste aparelho, e apagá-lo é no painel.

/** Os servidores da VPS da conta, da última leitura que deu certo. */
let servidoresDaVps = [];
/** A leitura da VPS em curso: a de antes não pinta por cima da nova. */
let vezDosDaVps = 0;

/** O código na forma de comparar: sem espaço, em maiúsculas. */
function codigoComparavel(codigo) {
  return typeof codigo === "string" ? codigo.trim().toUpperCase() : "";
}

/**
 * **Na página, quem confere se um código é o de uma impressão** (ADR 0069,
 * `codigo_do_servidor_confere` do `.wasm`): é ele que casa o servidor da conta
 * guardado por `IP:porta`, que traz a impressão e não o código, com o mesmo
 * servidor na VPS da conta, que traz o código e não a impressão. Fica pronto
 * antes de cada desenho que lê a rede; antes do `.wasm`, nada casa por ele.
 */
let conferidorDoCodigoNaPagina = null;
async function prepararOConferidorDoCodigo() {
  if (!PONTE_NO_LUGAR_DO_TAURI || conferidorDoCodigoNaPagina) return;
  if (typeof carregarOWasmDaPagina !== "function" || typeof conferidorDoWasm !== "function") return;
  try {
    conferidorDoCodigoNaPagina = conferidorDoWasm((await carregarOWasmDaPagina()).instancia.exports);
  } catch (falha) {
    console.warn("o conferidor do código do servidor não carregou:", falha);
  }
}

/**
 * Os conhecidos e, depois deles, os da VPS que faltam, como cartões. Um da VPS
 * que já está entre os conhecidos (o mesmo código, ou o alvo `#CÓDIGO`) não
 * repete. Na página, um conhecido sem código (o da conta por `IP:porta`, ou um
 * desta página) casa com o da VPS cujo código confere com a impressão dele: o
 * cartão ganha o código, e com ele a aparência da VPS, e o da VPS não repete.
 */
function juntarOsDaVps(conhecidos, daVps) {
  const vps = Array.isArray(daVps) ? daVps : [];
  const conferir = PONTE_NO_LUGAR_DO_TAURI ? conferidorDoCodigoNaPagina : null;
  const codigoPelaImpressao = (c) => {
    const impressao = String(c.impressao || c.chaveDaConta || "").toLowerCase();
    if (!conferir || c.codigo || !/^[0-9a-f]{64}$/.test(impressao)) return null;
    return vps.find((s) => codigoComparavel(s?.codigo) && conferir(s.codigo.trim(), impressao))?.codigo.trim() ?? null;
  };
  // **Na página, a aparência real vai junto** (`imagemDaVpsNaPagina`): no
  // cartão do servidor da VPS e no do conhecido com o mesmo código, que a
  // página não guarda com banner. No app, a lista já traz as imagens
  // (`trazer_aparencias_da_vps`), e nada muda.
  const aparenciaPorCodigo = new Map();
  if (PONTE_NO_LUGAR_DO_TAURI) {
    for (const s of vps) {
      const codigo = codigoComparavel(s?.codigo);
      if (codigo && s.id && s.aparencia) aparenciaPorCodigo.set(codigo, s);
    }
  }
  const comAAparencia = (cartao, codigo) => {
    const s = aparenciaPorCodigo.get(codigo);
    if (!s) return cartao;
    const { banner, icone, icone_animado: animado } = s.aparencia;
    return {
      ...cartao,
      vpsId: s.id,
      aparenciaDaVps: s.aparencia,
      tem_banner: Boolean(cartao.tem_banner || banner),
      tem_icone_animado: Boolean(cartao.tem_icone_animado || animado || (icone && !cartao.icone)),
    };
  };
  const lista = (Array.isArray(conhecidos) ? conhecidos : []).map((c) => {
    const daImpressao = codigoPelaImpressao(c);
    const comCodigo = daImpressao ? { ...c, codigo: daImpressao } : c;
    const codigo = codigoComparavel(comCodigo.codigo || (typeof c.alvo === "string" && c.alvo.startsWith("#") ? c.alvo.slice(1) : ""));
    return codigo ? comAAparencia(comCodigo, codigo) : comCodigo;
  });
  const vistos = new Set();
  for (const c of lista) {
    if (c.codigo) vistos.add(codigoComparavel(c.codigo));
    if (typeof c.alvo === "string" && c.alvo.startsWith("#")) vistos.add(codigoComparavel(c.alvo.slice(1)));
  }
  const novos = [];
  for (const s of vps) {
    const codigo = codigoComparavel(s?.codigo);
    if (!codigo || vistos.has(codigo)) continue;
    vistos.add(codigo);
    novos.push(comAAparencia({
      alvo: `#${s.codigo.trim()}`,
      apelido: "",
      voice_room: null,
      nome: (s.nome ?? "").trim() || "Servidor na VPS",
      codigo: s.codigo.trim(),
      visto_em: null,
      caminhos: [],
      daVps: true,
    }, codigo));
  }
  return [...lista, ...novos];
}

/**
 * Pergunta à conta os servidores da VPS e, se mudaram, redesenha. Sem conta o
 * Rust devolve a lista vazia sem ir à rede; sem rede, ficam os da última vez
 * (os cartões não somem por uma queda); com a sessão vencida, nenhum.
 */
async function atualizarOsDaVps() {
  const minha = ++vezDosDaVps;
  let lidos;
  try {
    lidos = await invoke("servidores_na_vps_da_conta");
  } catch (falha) {
    if (falha !== "sessao_vencida") return;
    lidos = [];
  }
  if (minha !== vezDosDaVps) return;
  const novos = Array.isArray(lidos) ? lidos : [];
  if (JSON.stringify(novos) === JSON.stringify(servidoresDaVps)) return;
  servidoresDaVps = novos;
  await prepararOConferidorDoCodigo();
  if (conhecidosDaEntrada !== undefined) desenharServidoresNaEntrada(conhecidosDaEntrada);
  if (!$("servidores").hidden) desenharServidores().catch((falha) => console.warn("servidores:", falha));
}

/** A conta mudou: a lista à vista é relida, e os da VPS perguntados de novo. */
function relerOsServidoresDaConta() {
  if (!$("tela-boot").hidden) {
    lerOsServidoresDaEntrada().catch((falha) => console.warn("servidores da conta:", falha));
  } else {
    atualizarOsDaVps().catch((falha) => console.warn("servidores da VPS:", falha));
  }
  if (!$("servidores").hidden) desenharServidores().catch((falha) => console.warn("servidores:", falha));
}

/** Uma linha de servidor conhecido: a que entra, e o esquecer ao lado. */
function linhaDoServidor(conhecido, aberta = null) {
  const item = elemento("li");
  const botao = elemento("button", "servidor-linha");
  botao.type = "button";
  botao.dataset.alvo = conhecido.alvo;
  botao.dataset.apelido = conhecido.apelido ?? "";
  // O nome, para a caixa de confirmação da troca falar por nome.
  if (conhecido.nome) botao.dataset.nome = conhecido.nome;
  // Conectado: o clique volta à sessão aberta, e não disca.
  if (aberta) botao.dataset.sessao = String(aberta.carimbo.sessao);
  // Da VPS ou da conta, e não deste aparelho: no navegador, entra pela porta
  // da aba CONTA (`abrirOServidorDaConta`), e não pela chave guardada.
  if (conhecido.daVps) botao.dataset.daVps = "";
  if (conhecido.chaveDaConta) botao.dataset.chaveDaConta = conhecido.chaveDaConta;

  const nome = conhecido.nome || conhecido.alvo;
  // **O ladrilho traz a imagem do servidor quando há uma.**
  //
  // Ela é gravada desde que `lembrar_aparencia_do_servidor` existe, e esta
  // lista nunca a leu: desenhava sempre a sigla, e a sigla vinha do
  // **endereço** mesmo quando o nome estava guardado. Duas coisas erradas na
  // mesma caixa de 34px — «lista de server não trazem o último nome salvo
  // nem o ícone».
  //
  // A sigla continua sendo o que aparece sem imagem, e passa a sair do nome
  // quando ele existe: `CA` de «Casa» é o que alguém reconhece, e `19` de
  // `192.168.0.39` não é nada.
  const ladrilho = elemento("span", "servidor-sigla", siglaDoConhecido(conhecido));
  // `uriDeIcone` é de `tela-server.js`, que carrega depois desta camada: uma
  // lista lida antes dele (um `invoke` que responde depressa) desenha a sigla,
  // e não some inteira com um `ReferenceError`.
  if (conhecido.icone && typeof uriDeIcone === "function") {
    porImagemQueSeMexe(ladrilho, uriDeIcone(conhecido.icone), { fundo: true });
    ladrilho.textContent = "";
    ladrilho.dataset.comImagem = "sim";
  }
  // **O ícone animado** (protocolo 18), quando o servidor tem um: por cima do
  // PNG, que fica enquanto ele não chega.
  if (conhecido.tem_icone_animado) {
    imagemDoConhecido("icone_animado_do_conhecido", conhecido).then((uri) => {
      if (!uri) return;
      porImagemQueSeMexe(ladrilho, uri, { fundo: true });
      ladrilho.textContent = "";
      ladrilho.dataset.comImagem = "sim";
    });
  }
  // **O banner** (pedido do dono de 04/12): a faixa 3:1 no alto do cartão,
  // com o ícone por cima, como no cabeçalho da lista de canais. Sem banner, o
  // cartão de sempre. Desenho, e não conteúdo: `aria-hidden`.
  if (conhecido.tem_banner) {
    const faixa = elemento("span", "servidor-banner");
    faixa.setAttribute("aria-hidden", "true");
    faixa.hidden = true;
    const imagem = elemento("img");
    imagem.alt = "";
    imagem.decoding = "async";
    faixa.append(imagem);
    botao.append(faixa);
    imagemDoConhecido("banner_do_conhecido", conhecido).then((uri) => {
      if (!uri) return;
      porImagemQueSeMexe(imagem, uri);
      faixa.dataset.carregado = "";
      vestirOBanner(botao);
    });
  }
  const apoio = conhecido.ligacao ? FRASES_DAS_SESSOES.ligacaoNoCartao : apoioDoConhecido(conhecido);
  const endereco = elemento("span", "servidor-endereco", apoio);
  if (conhecido.codigo) endereco.dataset.codigo = conhecido.codigo;
  // O código no cartão: é por ele que o selo do servidor se acha.
  if (conhecido.codigo) botao.dataset.codigo = conhecido.codigo;
  botao.append(
    ladrilho,
    (() => {
      const texto = elemento("span", "servidor-texto");
      const sub = elemento("span", "servidor-sub");
      if (aberta) sub.append(elemento("span", "servidor-conectado", FRASES_DAS_SESSOES.conectado));
      sub.append(
        endereco,
        // Conectado agora, «há 2 min» não diz nada.
        elemento("span", "servidor-visto", aberta ? "" : quandoFoi(conhecido.visto_em)),
      );
      texto.append(elemento("span", "servidor-nome", nome), sub);
      return texto;
    })(),
    // O ENTRAR do cartão é desenho: quem entra é o botão inteiro, e o nome
    // dele (title) já diz o que faz.
    (() => {
      // «Abrir →», o texto laranja do protótipo (`Entry.tsx`, «Seus servidores»),
      // conectado ou não: com a sessão aberta, abrir é voltar a ela.
      const entrar = elemento("span", "servidor-entrar", FRASES_DAS_SESSOES.abrirNoCartao);
      entrar.setAttribute("aria-hidden", "true");
      return entrar;
    })(),
  );
  botao.title = aberta
    ? FRASES_DAS_SESSOES.abrirConectado(nome)
    : `entrar em ${nome} como ${conhecido.apelido || "você mesmo"}`;
  vestirOSelo(botao);
  item.append(botao);

  // O cartão de uma sessão que não está na lista não tem o que esquecer, nem
  // o de um servidor da VPS ou da conta que este aparelho ainda não conhece.
  if (conhecido.daSessao || conhecido.daVps || conhecido.daConta) return item;

  // O esquecer, **fora** do botão que entra: um `<button>` dentro de outro
  // não é marcação válida, e o alvo de cada gesto tem de ser só o seu.
  const esquecer = elemento("button", "servidor-esquecer", "Remover");
  esquecer.type = "button";
  esquecer.dataset.esquecer = conhecido.alvo;
  esquecer.title = `esquecer ${nome}`;
  esquecer.setAttribute("aria-label", `Remover ${nome} da lista`);
  item.append(esquecer);
  return item;
}

/** Desenha a lista do que está gravado em disco. */
async function desenharServidores() {
  let conhecidos = [];
  try {
    const lidos = await invoke("conhecidos");
    await prepararOConferidorDoCodigo();
    conhecidos = juntarOsDaVps(lidos, servidoresDaVps);
  } catch (falha) {
    console.warn("conhecidos:", falha);
    $("servidores-vazio").textContent = "Não deu para ler a lista de servidores. Nenhum arquivo foi apagado.";
    $("servidores-vazio").hidden = false;
    await avisarDadosLocais();
    return;
  }

  const lista = $("servidores-lista");
  // Vazio **e dizendo por quê**: uma lista sem linhas e sem explicação lê como
  // defeito, e este é o estado de quem abriu o produto pela primeira vez.
  $("servidores-vazio").hidden = conhecidos.length > 0;

  const abertas = sessoesAbertas();
  lista.replaceChildren(...conhecidos.map((c) => linhaDoServidor(c, sessaoDoConhecido(c, abertas))));
  desenharServidoresNaEntrada(conhecidos);
}

/**
 * Uma lista desenhada antes de `tela-server.js` carregar ficou com as siglas:
 * redesenha uma vez, com as imagens, quando a página terminar de carregar.
 */
let redesenharDepoisDeCarregar = null;
function redesenharQuandoCarregar(conhecidos) {
  if (typeof uriDeIcone === "function" || document.readyState !== "loading") return;
  redesenharDepoisDeCarregar = conhecidos;
}
document.addEventListener("DOMContentLoaded", () => {
  if (redesenharDepoisDeCarregar) {
    const conhecidos = redesenharDepoisDeCarregar;
    redesenharDepoisDeCarregar = null;
    desenharServidoresNaEntrada(conhecidos);
  }
});

/**
 * **A entrada espera a primeira lista desenhada** (o ajuste do desenho nas
 * boas-vindas, 21/12). A boas-vindas só entra quando a lista diz que não há
 * servidor (`boas-vindas.css`), e entrava por cima do campo do link já à vista,
 * que descia. Agora `entrada-pronta.js` espera esta promessa junto com a do
 * tema, com o mesmo limite de 1 s: o primeiro quadro já vem com a boas-vindas,
 * ou sem ela. Ela se cumpre depois de a lista estar no DOM, e não na resposta
 * do `conhecidos`: entre os dois ainda há o conferidor do código. Uma lista que
 * falha também se desenha (escondida), e solta a entrada do mesmo jeito.
 */
let avisarAListaDaEntrada = null;
globalThis.listaDaEntradaDesenhada = new Promise((pronta) => {
  avisarAListaDaEntrada = pronta;
});

/**
 * **A lista chegou com a entrada já à vista** (passou do limite, ou a entrada
 * saiu pela reserva por tempo): a boas-vindas não entra mais por cima do
 * campo nesta abertura (`data-boas-vindas="tarde"`), e as ações dela
 * (COMEÇAR e JÁ TENHO AS 24 PALAVRAS) vão para baixo do campo, onde nada
 * desce. Elas continuam só da primeira abertura e de quem não tem nome: o CSS
 * as mostra com a lista vazia, e `tela-boot.js` as esconde com um nome.
 *
 * Quem tirou a lista das esperas (o celular, `celular-ramal.js`, que não tem
 * boas-vindas) vê a lista sempre «tarde», e não há nada a segurar: as ações
 * ficam onde estão, escondidas com a boas-vindas.
 */
function aPrimeiraListaDaEntradaSaiu() {
  if (!avisarAListaDaEntrada) return;
  const boot = $("tela-boot");
  const conectar = boot.querySelector(".inicio-conectar");
  const esperada = globalThis.listaDaEntradaDesenhada !== null;
  if (esperada && getComputedStyle(boot).visibility !== "hidden") {
    boot.dataset.boasVindas = "tarde";
    if (conectar) conectar.append($("boas-vindas-acoes"));
  }
  avisarAListaDaEntrada();
  avisarAListaDaEntrada = null;
}

/**
 * A mesma lista, sempre à vista na entrada (0.17). Onde `conhecidos` não existe
 * (o navegador recusa), ela fica escondida inteira.
 */
function desenharServidoresNaEntrada(conhecidos) {
  try {
    desenharAListaDaEntrada(conhecidos);
  } finally {
    aPrimeiraListaDaEntradaSaiu();
    oTituloDaListaTarde();
  }
}

/**
 * **O título da lista na abertura tarde** (o ajuste do desenho, 21/12). A nota
 * «Você ainda não entrou em nenhum servidor» mora acima do campo do link, e ao
 * chegar o desceria: com a lista vazia, ela sai (`boas-vindas.css`), e o título
 * «Meus servidores» diz o mesmo na linha dele, «Nenhum servidor ainda». Se o
 * título novo quebrasse em mais linhas que o de sempre (janela estreita, ou a
 * página ampliada), o campo desceria do mesmo jeito: fica «Meus servidores», e
 * a nota continua, só para o leitor de tela (`data-titulo-da-lista="mantido"`).
 * Com um servidor na lista, o título volta.
 */
function oTituloDaListaTarde() {
  const boot = $("tela-boot");
  if (boot.dataset.boasVindas !== "tarde" || boot.dataset.moldura !== "ramal") return;
  const titulo = boot.querySelector(".boot-esq > .boot-painel-cabeca .boot-painel-titulo");
  if (!titulo) return;
  const texto = FRASES_DO_RAMAL.entrada;
  porOTexto(titulo, texto.meusServidores);
  delete boot.dataset.tituloDaLista;
  if ($("boot-servidores-vazio").hidden) return;
  const altura = titulo.offsetHeight;
  porOTexto(titulo, texto.nenhumServidor);
  if (titulo.offsetHeight > altura) {
    porOTexto(titulo, texto.meusServidores);
    boot.dataset.tituloDaLista = "mantido";
  }
}

function desenharAListaDaEntrada(conhecidos) {
  conhecidosDaEntrada = conhecidos;
  const bloco = $("boot-servidores");
  const abertas = sessoesAbertas();
  assinaturaDasSessoesNosCartoes = assinaturaDasSessoes(abertas);
  const lista = juntarOsDaVps(conhecidos, servidoresDaVps);
  const cartoes = lista.map((c) => linhaDoServidor(c, sessaoDoConhecido(c, abertas)));
  // As sessões que nenhum cartão casou ganham o seu, menos a do servidor
  // desta máquina (o «Você continua hospedando» já leva a ela).
  const casadas = new Set(lista.map((c) => sessaoDoConhecido(c, abertas)).filter(Boolean));
  const soltas = abertas.filter((s) => !casadas.has(s) && s.onde !== "Guardado");
  cartoes.push(...soltas.map((s) => linhaDoServidor(conhecidoDaSessao(s), s)));
  if (!Array.isArray(conhecidos) && cartoes.length === 0) {
    bloco.hidden = true;
    return;
  }
  bloco.hidden = false;
  $("boot-servidores-vazio").hidden = cartoes.length > 0;
  $("boot-servidores-lista").replaceChildren(...cartoes);
  if (Array.isArray(conhecidos)) redesenharQuandoCarregar(conhecidos);
  const codigos = [...lista.map((c) => c.codigo), ...soltas.map((s) => s.codigo)];
  conhecerOsNomes(codigos).finally(() => conhecerOsSelos(codigos));
  armarORelogioDaMarca();
}

function assinaturaDasSessoes(abertas) {
  return JSON.stringify(abertas.map((s) => [s.carimbo.sessao, s.endereco, s.codigo ?? null, s.nome ?? null, s.onde, s.ligacao ?? null]));
}

/**
 * **As sessões mudaram** (`camada-sessoes.js`, a cada releitura): os cartões
 * se redesenham só se o que eles mostram das sessões mudou. A releitura vem a
 * cada 2 s, e redesenhar sempre reiniciaria os GIFs e tiraria o foco do cartão.
 */
function desenharAsSessoesNosCartoes() {
  if (conhecidosDaEntrada === undefined) return;
  if (assinaturaDasSessoes(sessoesAbertas()) === assinaturaDasSessoesNosCartoes) return;
  desenharServidoresNaEntrada(conhecidosDaEntrada);
  if (!$("servidores").hidden) desenharServidores().catch((falha) => console.warn("servidores:", falha));
}

async function lerOsServidoresDaEntrada() {
  let conhecidos = null;
  try {
    conhecidos = await invoke("conhecidos");
  } catch (falha) {
    conhecidos = null;
    if (!PONTE_NO_LUGAR_DO_TAURI) {
      $("boot-dados-locais").textContent = "Não deu para ler os servidores salvos. Nenhum arquivo foi apagado.";
      $("boot-dados-locais").hidden = false;
    }
  }
  await prepararOConferidorDoCodigo();
  desenharServidoresNaEntrada(conhecidos);
  void trazerAsAparenciasDaVps();
  void trazerAsAparenciasPublicas();
  await avisarDadosLocais();
  await atualizarOsDaVps();
}

/**
 * **O banner antes da primeira entrada** (relato do dono de 05/12, app 2.0.4:
 * «Ele não puxa o banner. Tem que entrar a primeira vez para ele puxar»).
 *
 * O cartão desenha o que a lista guarda, e o banner e o ícone animado só eram
 * guardados por uma sessão aberta. Para os servidores da VPS de que a conta é
 * titular, o serviço de contas tem a aparência real (a mesma do painel), e o
 * Rust a grava na lista (`trazer_aparencias_da_vps`), baixando só a imagem
 * cujo hash mudou. O desenho de antes, do disco, fica na tela enquanto isso
 * (nada pisca); os cartões se redesenham só quando algum mudou.
 *
 * Uma vez a cada `INTERVALO_DAS_APARENCIAS_DA_VPS`, no máximo: a entrada é
 * relida a cada volta à tela inicial, e a troca pelo painel não tem pressa
 * de segundos. Sem conta, sem servidor na VPS ou sem rede, nada muda. O
 * navegador não guarda imagens de servidores (`ponte-web.js`).
 */
const INTERVALO_DAS_APARENCIAS_DA_VPS = 60_000;
let aparenciasDaVpsEm = -Infinity;
let aparenciasDaVpsEmVoo = null;

function trazerAsAparenciasDaVps({ agora = false } = {}) {
  if (PONTE_NO_LUGAR_DO_TAURI) return Promise.resolve();
  if (aparenciasDaVpsEmVoo) return aparenciasDaVpsEmVoo;
  // `agora`: quem sabe que a aparência mudou (um aviso do serviço) pula o
  // intervalo.
  if (!agora && Date.now() - aparenciasDaVpsEm < INTERVALO_DAS_APARENCIAS_DA_VPS) return Promise.resolve();
  aparenciasDaVpsEm = Date.now();
  aparenciasDaVpsEmVoo = (async () => {
    let mudaram = [];
    try {
      mudaram = (await invoke("trazer_aparencias_da_vps")) ?? [];
    } catch (falha) {
      console.debug("trazer_aparencias_da_vps:", falha);
      return;
    }
    if (!Array.isArray(mudaram) || mudaram.length === 0) return;
    for (const alvo of mudaram) VERSAO_DAS_IMAGENS.set(alvo, (VERSAO_DAS_IMAGENS.get(alvo) ?? 0) + 1);
    if (!$("tela-boot").hidden) await lerOsServidoresDaEntrada();
    if (!$("servidores").hidden) await desenharServidores();
  })().finally(() => {
    aparenciasDaVpsEmVoo = null;
  });
  return aparenciasDaVpsEmVoo;
}

// **Ao fim de cada rodada da conta** (`seele://servidores-da-conta`, que a
// sincronia emite; a espera longa do serviço roda uma rodada quando a
// aparência de um servidor da conta na VPS anda): a aparência real vem na
// hora, sem esperar o intervalo. Numa versão que não emite o evento, nada
// acontece aqui, e o intervalo continua valendo.
if (!PONTE_NO_LUGAR_DO_TAURI) {
  listen("seele://servidores-da-conta", () => {
    void trazerAsAparenciasDaVps({ agora: true });
  });
}

/**
 * **A aparência pública de qualquer servidor, antes da primeira entrada**
 * (ADR 0080; pedido do dono de 05/12: «tem que puxar o banner de começo»).
 *
 * O Rust pergunta a cada servidor da lista, antes do `Hello`, o nome, o
 * ícone, o ícone animado e o banner, e grava nos conhecidos só o que mudou
 * (`trazer_aparencias_publicas`). Vale para o servidor de casa, o da VPS de
 * outra pessoa e o cego, sem conta. O desenho do disco fica na tela enquanto
 * isso (nada pisca), e os cartões se redesenham só quando algum mudou.
 *
 * O Rust já espaça cada servidor (10 min, e 6 h para um servidor antigo);
 * aqui, só não se pergunta de novo enquanto uma rodada está no ar ou antes de
 * `INTERVALO_DAS_APARENCIAS_PUBLICAS`. A página não guarda imagens de
 * servidores (`ponte-web.js`).
 */
const INTERVALO_DAS_APARENCIAS_PUBLICAS = 30_000;
let aparenciasPublicasEm = -Infinity;
let aparenciasPublicasEmVoo = null;

function trazerAsAparenciasPublicas() {
  if (PONTE_NO_LUGAR_DO_TAURI) return Promise.resolve();
  if (aparenciasPublicasEmVoo) return aparenciasPublicasEmVoo;
  if (Date.now() - aparenciasPublicasEm < INTERVALO_DAS_APARENCIAS_PUBLICAS) return Promise.resolve();
  aparenciasPublicasEm = Date.now();
  aparenciasPublicasEmVoo = (async () => {
    let mudaram = [];
    try {
      mudaram = (await invoke("trazer_aparencias_publicas")) ?? [];
    } catch (falha) {
      console.debug("trazer_aparencias_publicas:", falha);
      return;
    }
    if (!Array.isArray(mudaram) || mudaram.length === 0) return;
    for (const alvo of mudaram) VERSAO_DAS_IMAGENS.set(alvo, (VERSAO_DAS_IMAGENS.get(alvo) ?? 0) + 1);
    if (!$("tela-boot").hidden) await lerOsServidoresDaEntrada();
    if (!$("servidores").hidden) await desenharServidores();
  })().finally(() => {
    aparenciasPublicasEmVoo = null;
  });
  return aparenciasPublicasEmVoo;
}

/**
 * **O aviso dos dados deste aparelho, para gente** (sessao-android, 3): a
 * frase de quem usa, e as do núcleo (com o caminho do arquivo) só dentro de
 * «Detalhes técnicos», fechado. O núcleo diz «Recuperei…» quando a cópia de
 * segurança valeu, e «Não consegui ler…» quando nenhuma valeu
 * (`seele_core::arquivo_local`).
 */
function mostrarAvisosDosDadosLocais(onde, avisos) {
  const frases = FRASES_DO_CELULAR.dadosLocais;
  const perdidos = avisos.some((aviso) => !String(aviso).startsWith("Recuperei"));
  const frase = document.createElement("p");
  frase.textContent = perdidos ? frases.preservados : frases.recuperados;
  const detalhes = document.createElement("details");
  const resumo = document.createElement("summary");
  resumo.textContent = frases.detalhes;
  const tecnico = document.createElement("p");
  tecnico.className = "boot-dados-locais-tecnico";
  tecnico.textContent = avisos.join(" ");
  detalhes.append(resumo, tecnico);
  onde.replaceChildren(frase, detalhes);
  onde.hidden = false;
}

async function avisarDadosLocais() {
  if (PONTE_NO_LUGAR_DO_TAURI) return;
  try {
    const avisos = await invoke("avisos_dos_dados_locais");
    if (avisos?.length) mostrarAvisosDosDadosLocais($("boot-dados-locais"), avisos);
  } catch (falha) { console.warn("dados locais:", falha); }
}
// Preferências e perfis podem terminar de abrir depois da lista de servidores.
setInterval(() => { if (!$("tela-boot").hidden) void avisarDadosLocais(); }, 5000);

/**
 * Abre a camada.
 *
 * `voltarPara` é para onde o teclado volta ao fechar. Por padrão, o que tinha o
 * foco; o caminho pela recusa diz o CONECTAR, que naquela hora ainda está
 * apagado e não tem o foco (`entrarPelaRecusa`, em `camada-versoes.js`).
 */
async function abrirServidores(voltarPara = document.activeElement) {
  focoAntesDosServidores = voltarPara;
  $("servidores-erro").hidden = true;
  $("servidores-endereco").value = "";
  await desenharServidores();
  $("servidores").hidden = false;
  $("servidores-endereco").focus();
  anunciar("Servidores em que você já entrou. Esc fecha.");
}

// O convite do navegador chega também numa aba já aberta. A identidade
// guarda a credencial; o diálogo recebe só o endereço e espera CONECTAR.
// Abrir esta camada não troca nem encerra a sessão que já estava na janela.
let vezDoLinkNaCascaLarga = 0;
async function oferecerOLinkDoNavegador() {
  if (!PONTE_NO_LUGAR_DO_TAURI) return;
  const minha = ++vezDoLinkNaCascaLarga;
  const identidade = await identidadeDaPagina();
  const lido = identidade.ler();
  if (!lido || minha !== vezDoLinkNaCascaLarga) return;
  if (CASCA.oferecerLinkDoNavegador) return CASCA.oferecerLinkDoNavegador(identidade);
  await abrirServidores();
  if (minha !== vezDoLinkNaCascaLarga) return;
  $("servidores-endereco").value = lido.endereco ?? "";
  // O link curto que não abre (ADR 0069) diz a frase do código, e não só
  // «incompleto».
  if (lido.motivo?.CodigoDoServidor) {
    recusarServidor(fraseDoCodigoDoServidor(lido.motivo.CodigoDoServidor));
    return;
  }
  if (!["pronto", "ja-conhecido", "numa-aba"].includes(lido.estado)) {
    const frase = FRASES_DO_CELULAR.entrada.estados[lido.estado];
    recusarServidor(frase?.corpo ?? FRASES_DO_CELULAR.entrada.desfechos.recusado[1]);
  }
}
const mostrarOLinkRecebido = () => oferecerOLinkDoNavegador().catch((falha) => console.warn("entrada do link:", falha));
document.addEventListener("DOMContentLoaded", mostrarOLinkRecebido);
document.addEventListener("seele:link-do-navegador", mostrarOLinkRecebido);

/** Fecha, devolvendo o teclado. */
function fecharServidores() {
  $("servidores").hidden = true;
  if (focavel(focoAntesDosServidores)) focoAntesDosServidores.focus();
  focoAntesDosServidores = null;
}

/** Diz, onde se acabou de digitar, por que não deu. */
function recusarServidor(frase) {
  const onde = $("servidores-erro");
  onde.hidden = false;
  onde.textContent = frase;
}

/**
 * O cartão de um servidor da conta ou da VPS entra pelo link dele como o
 * CONECTAR entraria, sem o diálogo. Só o servidor que o `lerOQueFoiColado` dá
 * para entrar segue; o resto (sem link, a recusa, a outra linha, um código de
 * pessoa) é do `recair`, o diálogo de antes.
 */
async function entrarPeloCartao(link, nome, recair) {
  const lido = link ? await lerOQueFoiColado(link) : null;
  if (!lido?.entrar) return recair();
  const { alvo, token, linkColado } = lido.entrar;
  irParaOServidor(alvo, null, token, nome || undefined, linkColado);
}

// Uma linha da lista: entra naquele servidor, com o apelido daquela vez. A do
// diálogo e a da entrada fazem o mesmo gesto; só a do diálogo precisa fechá-lo.
async function cliqueNaListaDeServidores(evento, doDialogo) {
  // O esquecer primeiro: ele está dentro do mesmo `<li>` que a linha, e
  // procurar a linha antes o pegaria como se fosse ela.
  const esquecer = evento.target.closest("button[data-esquecer]");
  if (esquecer) {
    if (typeof CASCA !== "undefined" && CASCA.confirmarRemocao) {
      const linha = esquecer.closest("li")?.querySelector("button[data-alvo]");
      if (!await CASCA.confirmarRemocao(esquecer, "servidor", linha?.dataset.nome || esquecer.dataset.esquecer)) return;
    }
    try {
      await invoke("esquecer", { alvo: esquecer.dataset.esquecer });
      anunciar("Servidor removido da lista.");
    } catch (falha) {
      console.warn("esquecer:", falha);
    }
    await desenharServidores();
    return;
  }
  const linha = evento.target.closest("button[data-alvo]");
  if (!linha) return;
  if (doDialogo) fecharServidores();
  // Conectado: o «Abrir →» leva à sessão aberta, sem discar.
  if (linha.dataset.sessao && typeof verSessao === "function") {
    verSessao(Number(linha.dataset.sessao)).catch((falha) => console.warn("ver sessão:", falha));
    return;
  }
  // No navegador, um servidor da conta ou da VPS que esta página ainda não
  // conhece não tem chave guardada: entra pelo link, **direto**, pelo mesmo
  // caminho do CONECTAR (`lerOQueFoiColado` e `irParaOServidor`). O clique
  // abria o diálogo e esperava o CONECTAR, com o código no campo ou com o
  // endereço recusado (defeito de 19/12/2026). O link que não entra assim (a
  // recusa, a outra linha) ainda cai no diálogo, com a frase dele.
  if (PONTE_NO_LUGAR_DO_TAURI && linha.dataset.chaveDaConta && typeof abrirOServidorDaContaPelaChave === "function") {
    const chave = linha.dataset.chaveDaConta;
    const link = typeof linkDoServidorDaContaPelaChave === "function"
      ? await linkDoServidorDaContaPelaChave(chave).catch(() => null) : null;
    await entrarPeloCartao(link, linha.dataset.nome, () => abrirOServidorDaContaPelaChave(chave));
    return;
  }
  if (PONTE_NO_LUGAR_DO_TAURI && "daVps" in linha.dataset && typeof abrirOServidorDaConta === "function") {
    const alvo = linha.dataset.alvo;
    const link = typeof alvo === "string" && alvo.startsWith("#") ? `seele://${alvo.slice(1)}` : null;
    await entrarPeloCartao(link, linha.dataset.nome, () => abrirOServidorDaConta(alvo));
    return;
  }
  irParaOServidor(linha.dataset.alvo, linha.dataset.apelido, null, linha.dataset.nome);
}

$("servidores-lista").addEventListener("click", (evento) => cliqueNaListaDeServidores(evento, true));
$("boot-servidores-lista").addEventListener("click", (evento) => cliqueNaListaDeServidores(evento, false));

new MutationObserver(() => {
  if (!$("tela-boot").hidden) lerOsServidoresDaEntrada();
}).observe($("tela-boot"), { attributes: true, attributeFilter: ["hidden"] });
lerOsServidoresDaEntrada();
listen("seele://servidores-da-conta", relerOsServidoresDaConta);
document.addEventListener("seele:servidores-da-conta", relerOsServidoresDaConta);
// A conta da página (`conta-web.js`) entrou, sincronizou ou saiu.
document.addEventListener("seele:conta-web", relerOsServidoresDaConta);

/**
 * **O que um texto colado pede**, para o campo deste diálogo e para o do `+`
 * da trilha (o modal de baixo): os dois aceitam o mesmo e recusam com as
 * mesmas frases, e por isso leem pelo mesmo caminho. Nada conecta aqui; quem
 * chama decide o que fazer com cada desfecho:
 *
 * - `{ recusa }`: a frase, e nada sai com o texto;
 * - `{ ligar: { alvo, nome } }`: o código de uma pessoa;
 * - `{ outraLinha }`: o servidor é de outra linha (`entrarPelaLinha`);
 * - `{ entrar: { alvo, token, linkColado, tipo, nome } }`: um servidor, com o
 *   convite quando o link trouxe um, e o nome e o código quando ele veio por
 *   nome (`seele://serginho`).
 */
async function lerOQueFoiColado(escrito) {
  let lida;
  try {
    lida = await invoke("ler_entrada", { texto: escrito });
  } catch (falha) {
    console.warn("ler_entrada:", falha);
    return { recusa: fraseDeErro(falha) };
  }
  if (lida === "CodigoComErro" || lida === "SeuCodigo") return { recusa: ENTRADA_COLADA[lida] };
  // **O código do servidor que não abre** (ADR 0069): cortado, com um símbolo
  // trocado, de outro endereço. O motivo vem inteiro do `ler_entrada`, com o
  // número de símbolos e o caractere, e a frase é a dele.
  if (lida?.CodigoDoServidorComErro) return { recusa: fraseDoCodigoDoServidor(lida.CodigoDoServidorComErro) };
  // **O nome de um servidor** (`seele://serginho`, emenda de 03/12/2026 ao ADR
  // 0069): nunca é endereço. O `resolver_nome` pergunta ao serviço de contas,
  // confere a assinatura dele e devolve o convite curto do código; daqui em
  // diante o texto **é** esse convite curto, e segue o caminho do código, que
  // confere a impressão do servidor. O nome e o código ficam para a prévia
  // dizer «serginho → XXXXX-…».
  let nome = null;
  if (lida?.NomeDoServidor) {
    try {
      const resolvido = await invoke("resolver_nome", { link: escrito });
      nome = { nome: resolvido.nome, codigo: resolvido.codigo };
      escrito = resolvido.convite_curto;
      lida = { CodigoDoServidor: { codigo: resolvido.codigo } };
    } catch (falha) {
      console.warn("resolver_nome:", falha);
      return { recusa: fraseDeErro(typeof falha === "string" ? falha : "NomeSemServico") };
    }
  }
  if (lida?.Codigo) {
    // Ligar: o nome é o que a agenda dá a quem tem esse código, e sem ele o
    // código, que é o que a pessoa colou.
    return { ligar: { alvo: lida.Codigo.alvo, nome: lida.Codigo.nome ?? lida.Codigo.codigo } };
  }

  let alvo = lida?.Endereco ?? escrito;
  let token = null;
  // **O código do servidor** (ADR 0069), pelo link curto ou solto, segue como
  // um convite comum: o `analisar_convite` dá o alvo `#CÓDIGO`, o convite de
  // uso único e a versão, nas duas cascas (no navegador, a ponte guarda o link
  // para a identidade abrir no `connect`). A senha, quando o servidor tem, é
  // pedida como sempre, depois da recusa.
  const doCodigo = Boolean(lida?.CodigoDoServidor);
  if (lida?.Convite || doCodigo) {
    try {
      const convite = await invoke("analisar_convite", { link: escrito });
      alvo = convite.alvo;
      // **O token vem junto, e é a metade que faz o link valer.** Um
      // `seele://` com convite de uso único é uma credencial; ler só o
      // endereço dele é chegar sem ela, e o servidor recusa na porta.
      token = convite.token ?? null;
      // **O servidor é de outra linha de servidor** — ADR 0046, com a emenda
      // de 08/10/2026.
      //
      // Perguntado antes de conectar de propósito: um servidor de outra linha
      // fala um protocolo que este cliente não alcança, e seria recusado sem
      // dizer uma palavra sobre si. O link chega antes disso. O Rust decide
      // (`versoes::para_entrar`); `camada-versoes.js` conduz o resto, com a
      // frase das conversas antes de abrir.
      const ir = convite.para_entrar;
      // O link que vai à outra versão é o lido: o convite curto, quando o
      // texto era um nome (a outra versão leria o nome como uma máquina).
      if (ir && typeof ir === "object") return { outraLinha: ir, linkDaOutraLinha: escrito };
    } catch (falha) {
      console.warn("analisar_convite:", falha);
      return { recusa: fraseDeErro(falha) };
    }
  }
  // O link desce com a tentativa: se o servidor recusar por falar outra
  // versão, é ele que leva o SEELE daquela versão já ao servidor
  // (`entrarPelaRecusa`). Um endereço cru não tem link. **Quem diz o que é
  // link é o `ler_entrada`** (tarefa 30 da F7), e não um `startsWith` aqui.
  // O link curto e o convite curto descem também (o `abrir_versao` os
  // aceita); o código digitado solto, não: ele não é link, e a outra versão
  // não tem o que abrir.
  const eLink = escrito.startsWith("https:") || escrito.startsWith("seele:");
  const linkColado = lida?.Convite || (doCodigo && eLink) ? escrito : null;
  // O que o texto era, para a prévia do `+` dizer (`desenharAPrevia`): quem
  // classifica continua sendo o `ler_entrada`, e aqui só se guarda a variante.
  const tipo = nome ? "nome" : lida?.Convite ? "link" : doCodigo ? "codigo" : "endereco";
  return { entrar: { alvo, token, linkColado, tipo, nome } };
}

// O campo: um endereço cru, um `seele://`, ou o código de uma pessoa.
//
// **Quem lê é o Rust** (`ler_entrada`, tarefa 30 da F7; spec de 23/09, «Como um
// texto colado é classificado»): todo texto vai a ele, e a tela segue pela
// variante (`lerOQueFoiColado`, logo acima). O código com erro de digitação e o
// próprio código são ditos aqui, sem consultar a rede; o código de outra pessoa
// vira o alvo `@CÓDIGO`, que se basta sozinho.
//
// O link é resolvido **antes** de conectar, e não depois: ele carrega a
// impressão digital do certificado, e é ela que faz quem recebe não precisar
// conferi-la por outro canal. Tratá-lo como endereço perderia essa metade.
$("servidores-forma").addEventListener("submit", async (evento) => {
  evento.preventDefault();
  const escrito = $("servidores-endereco").value.trim();
  if (escrito === "") return;
  // **O campo é zerado quando o link segue para uma tentativa** (lote R da F5,
  // rodada 1). Um `seele://` colado aqui carrega o convite de uso único, e o
  // campo só era zerado ao reabrir o diálogo: quem colava, entrava ou desistia
  // deixava o token escrito num campo da página até a próxima vez. Por isso as
  // duas saídas que levam o link adiante — `entrarPelaLinha` e
  // `irParaOServidor`, logo abaixo — o zeram antes; dali em diante ele vive só
  // em `escrito`, e segue o caminho da credencial da tentativa.
  //
  // O link que `analisar_convite` recusa **fica**: ele não inicia tentativa
  // nenhuma e nada sai com ele, e mantê-lo deixa a pessoa corrigir o erro de
  // digitação em vez de colar tudo de novo.
  const consumirOCampo = () => {
    $("servidores-endereco").value = "";
  };
  $("servidores-erro").hidden = true;

  const lido = await lerOQueFoiColado(escrito);
  if (lido.recusa) {
    recusarServidor(lido.recusa);
    return;
  }
  if (lido.ligar) {
    consumirOCampo();
    fecharServidores();
    irParaOServidor(lido.ligar.alvo, null, null, lido.ligar.nome, null, true);
    return;
  }
  if (lido.outraLinha) {
    consumirOCampo();
    entrarPelaLinha(lido.outraLinha, lido.linkDaOutraLinha ?? escrito);
    return;
  }
  const { alvo, token, linkColado } = lido.entrar;
  consumirOCampo();
  fecharServidores();
  irParaOServidor(alvo, null, token, undefined, linkColado);
});

$("servidores-fechar").addEventListener("click", fecharServidores);
fecharAoClicarFora("servidores", fecharServidores);

window.addEventListener(
  "keydown",
  (evento) => {
    if (evento.key !== "Escape" || $("servidores").hidden) return;
    evento.preventDefault();
    evento.stopPropagation();
    fecharServidores();
  },
  true,
);

// ------------------------------------------- o `+` da trilha: mais um servidor
//
// **Entrar em mais um servidor sem sair deste** (desenho de 01/12, «O + abre um
// modal»). O `+` levava à tela inicial sem fechar nada, e mesmo assim tirava a
// conversa da frente: «clicar em mais e voltar para a tela inicial é
// desconfortável». Agora ele abre este modal por cima da sessão: cola-se o link
// ou o código, ENTRAR, e a sessão nova abre na trilha ao lado das outras.
//
// **O caminho é o da tela inicial**, e não um novo: o texto é lido por
// `lerOQueFoiColado`, como no diálogo de cima, e a entrada é `irParaOServidor`,
// com os ganchos deste modal. Quem decide o que é sucesso e o que é recusa
// continua sendo o `conectar` (`tela-boot.js`); daqui só se escolhe ONDE a
// recusa é dita:
//
// - **a recusa simples** (o link que não abre, o servidor fora do ar, a chave
//   que não confere…) fica no modal, com a frase de sempre, e a sessão de baixo
//   continua na vista;
// - **a recusa que tem tela própria** — a espera da portaria, a pergunta dos
//   MODs, o campo da senha, a outra versão — vai à entrada sem sair de nenhuma
//   sessão (`irParaAEntradaSemSair`), que é onde ela sabe se desenhar. Escrevê-la
//   numa tela escondida atrás da sessão é o defeito que `trocarDeServidor`
//   (`tela-sessao.js`) já conta.

// **A janela «Adicionar um servidor»** (Interface 2.0, protótipo aprovado
// `AddServer.tsx`). O modal acima virou o segundo passo de três:
//
// - `escolha`: «Entrar com um convite» e «Criar um servidor». Criar leva ao
//   fluxo de hospedar que já existe (`abrirHospedagem`, em `tela-boot.js`); no
//   navegador e no celular, que não hospedam, diz onde se cria;
// - `convite`: o formulário de antes, com os mesmos ids e a mesma leitura
//   (`lerOQueFoiColado`). O botão agora é VER SERVIDOR: nada é discado ao colar;
// - `previa`: o que o app já sabe do convite sem discar — o tipo (link, código
//   do servidor, endereço, código de uma pessoa), o nome e a imagem quando já
//   se esteve lá (`conhecidos`), o convite de uso único — e o ENTRAR, que é o
//   caminho de sempre (`irParaOServidor` com os ganchos deste modal).
//
// **Fechar não perde o que se digitou** (pedido do dono). O texto do campo
// fica em `rascunhoDoConvite`, numa variável desta janela, e volta ao campo ao
// reabrir; o campo da página continua saindo vazio ao fechar, que é a regra do
// diálogo de cima para um link que pode levar o convite de uso único. O
// rascunho acaba quando o texto segue para uma tentativa — daí em diante ele
// vive só na tentativa, como antes — e quando a pessoa sai de todo servidor
// (`esquecerORascunhoDoConvite`, chamada pela saída para a entrada).
//
// **Com a ponte de uma sessão só** (o app de antes do contrato de várias
// sessões), entrar noutro servidor é sair deste: a janela é a mesma, e o
// ENTRAR da prévia pergunta antes, com o nome do servidor que fica para trás
// (`pedirTrocaDeServidor`), levando o convite junto. Criar, idem, pela
// confirmação do `pedirAEntrada`.

/** Para onde o teclado volta quando o modal fecha: o `+`. */
let focoAntesDeEntrarEmMaisUm = null;
/** A tentativa do modal em curso (os ganchos que o `conectar` chama), ou `null`. */
let entradaPeloModal = null;
/** O que foi digitado no campo do convite e ainda não seguiu para tentativa nenhuma. */
let rascunhoDoConvite = "";
/** O passo em que a janela fechou, para reabrir nele (a prévia volta ao convite). */
let passoGuardado = "escolha";
/** A leitura que a prévia mostra: o `lerOQueFoiColado` e o texto que a deu. */
let leituraDaPrevia = null;
/** Desde a última abertura, um texto seguiu para uma tentativa (e saiu do rascunho). */
let conviteSeguiu = false;

/**
 * Hospedar só existe no app do computador: nem a página, nem o celular. A casca
 * do celular se diz pelo `CELULAR` que ela põe de pé (como `onde`, em
 * `base.js`), e não pela marca no documento, que o desktop não lê.
 */
function podeHospedarAqui() {
  const naPagina = typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI;
  const noCelular = typeof CELULAR === "object" && CELULAR !== null;
  return !naPagina && !noCelular;
}

/** Os textos do modal, de `frases.js`, postos uma vez. */
function escreverEntrarEmMaisUm() {
  const frases = FRASES_DE_ENTRAR_EM_MAIS_UM;
  const f = FRASES_DE_ADICIONAR;
  $("entrar-mais-rotulo").textContent = frases.rotulo;
  $("entrar-mais-campo").placeholder = frases.exemplo;
  $("entrar-mais-entrar").textContent = f.verServidor;
  $("entrar-mais-cancelar").textContent = f.cancelar;
  $("adicionar-dica").textContent = f.dica;
  $("adicionar-convite-nome").textContent = f.convite;
  $("adicionar-convite-nota").textContent = f.conviteNota;
  $("adicionar-criar-nome").textContent = f.criar;
  $("adicionar-criar-nota").textContent = podeHospedarAqui() ? f.criarNota : f.criarNotaSoNoApp;
  $("adicionar-so-no-app-frase").textContent = f.soNoApp;
  $("adicionar-so-no-app-convite").textContent = f.convite;
  $("adicionar-fechar").setAttribute("aria-label", f.fechar);
  porOTitulo($("adicionar-fechar"), f.fechar);
  const mais = $("trilha-adicionar");
  mais.setAttribute("aria-label", f.botao);
}
escreverEntrarEmMaisUm();

/**
 * Mostra um passo da janela: o título, o subtítulo, o voltar e o corpo dele.
 * O foco vai ao título (o leitor de tela anuncia onde se está), menos no
 * convite, onde vai ao campo: é para colar.
 */
function mostrarPasso(passo, { focar = true } = {}) {
  const f = FRASES_DE_ADICIONAR;
  const caixa = $("entrar-mais");
  caixa.dataset.passo = passo;
  porOEscondido($("adicionar-escolha"), passo !== "escolha");
  porOEscondido($("adicionar-so-no-app"), passo !== "so-no-app");
  porOEscondido($("entrar-mais-forma"), passo !== "convite");
  porOEscondido($("adicionar-previa"), passo !== "previa");
  const titulos = {
    escolha: [f.titulo, f.sub],
    "so-no-app": [f.criar, f.criarNotaSoNoApp],
    convite: [f.convite, f.conviteSub],
    previa: [$("adicionar-previa-nome").textContent || f.convite, f.previaSub],
  };
  const [titulo, sub] = titulos[passo];
  $("entrar-mais-titulo").textContent = titulo;
  $("adicionar-sub").textContent = sub;
  const voltar = $("adicionar-voltar");
  porOEscondido(voltar, passo === "escolha");
  const rotuloDoVoltar = passo === "previa" ? f.voltarAoConvite : f.voltarAsEscolhas;
  voltar.setAttribute("aria-label", rotuloDoVoltar);
  porOTitulo(voltar, rotuloDoVoltar);
  if (!focar) return;
  if (passo === "convite") $("entrar-mais-campo").focus();
  else $("entrar-mais-titulo").focus();
}

/**
 * Abre a janela no passo em que ela fechou, com o rascunho de volta no campo.
 * A primeira vez (e depois de uma tentativa) abre nas duas escolhas.
 */
function abrirEntrarEmMaisUm(voltarPara = document.activeElement) {
  focoAntesDeEntrarEmMaisUm = voltarPara;
  conviteSeguiu = false;
  $("entrar-mais-erro").hidden = true;
  oferecerOTesteDeConexao($("entrar-mais-teste"), null);
  $("entrar-mais-campo").value = rascunhoDoConvite;
  mostrarQueEstaEntrando(false);
  $("entrar-mais").hidden = false;
  mostrarPasso(passoGuardado === "previa" ? "convite" : passoGuardado);
  anunciar(FRASES_DE_ADICIONAR.abriu);
}

/**
 * Fecha a janela. **O que estava escrito fica guardado** (`rascunhoDoConvite`),
 * e o campo da página sai vazio: um link colado pode levar o convite de uso
 * único, e não fica escrito numa página escondida (a regra do diálogo de cima).
 */
function fecharEntrarEmMaisUm(devolverOFoco = true) {
  if ($("entrar-mais").hidden) return;
  rascunhoDoConvite = $("entrar-mais-campo").value;
  // O passo em que se estava, menos depois de uma tentativa com o campo vazio:
  // aí o que se fez foi entrar (ou desistir de entrar), e a próxima abertura
  // começa nas escolhas.
  const passo = $("entrar-mais").dataset.passo || "escolha";
  passoGuardado = conviteSeguiu && rascunhoDoConvite === "" ? "escolha" : passo;
  $("entrar-mais").hidden = true;
  $("entrar-mais-campo").value = "";
  mostrarQueEstaEntrando(false);
  if (devolverOFoco && focavel(focoAntesDeEntrarEmMaisUm)) focoAntesDeEntrarEmMaisUm.focus();
  focoAntesDeEntrarEmMaisUm = null;
}

/**
 * O texto seguiu para uma tentativa: o rascunho acaba, e a próxima abertura é
 * nas duas escolhas. Daqui em diante o link vive só na tentativa.
 */
function consumirORascunhoDoConvite() {
  conviteSeguiu = true;
  rascunhoDoConvite = "";
  passoGuardado = "escolha";
  leituraDaPrevia = null;
  $("entrar-mais-campo").value = "";
}

/** A saída de todo servidor esquece o rascunho: ele era desta visita. */
function esquecerORascunhoDoConvite() {
  if (!$("entrar-mais").hidden) fecharEntrarEmMaisUm(false);
  consumirORascunhoDoConvite();
}

/** Enquanto a tentativa anda: o botão apagado, e a linha diz que está entrando. */
function mostrarQueEstaEntrando(sim) {
  $("entrar-mais-entrar").disabled = sim;
  $("adicionar-previa-entrar").disabled = sim;
  $("entrar-mais-campo").readOnly = sim;
  $("entrar-mais-estado").textContent = sim ? FRASES_DE_ENTRAR_EM_MAIS_UM.entrando : "";
}

/** A frase da recusa, dentro do modal, e o teclado de volta ao campo. */
function recusarNoModal(frase, motivo = null) {
  mostrarQueEstaEntrando(false);
  // A recusa do servidor chega com a prévia na tela: volta ao convite, que é
  // onde se cola outro.
  if ($("entrar-mais").dataset.passo !== "convite") mostrarPasso("convite", { focar: false });
  const erro = $("entrar-mais-erro");
  erro.hidden = false;
  erro.textContent = frase;
  // A falha de rede ganha o TESTAR A CONEXÃO, como na entrada.
  oferecerOTesteDeConexao($("entrar-mais-teste"), motivo);
  $("entrar-mais-campo").focus();
}

/**
 * **A recusa que tem tela própria**, e por isso não cabe no modal: a espera da
 * portaria (`levarParaAEspera`), a pergunta dos MODs (`levarParaOAceiteDeMods`),
 * o diálogo da senha de CREDENCIAL RECUSADA (`pedirASenhaNaEntrada`) e a outra
 * versão (`entrarPelaRecusa`). O modal fecha e leva à entrada, sem sair de
 * sessão nenhuma, e o diálogo da espera ou da senha abre por cima dela.
 */
function recusaTemTelaPropria(motivo) {
  const razao = motivo?.Refused?.reason;
  return Boolean(
    motivo?.ModsNaoAceitos || motivo?.OutraLinha?.servidor ||
      razao === "AdmissionPending" || razao === "CredentialRejected",
  );
}

/**
 * **O que a tela mostrava fica guardado com a sessão de antes**, como numa
 * troca pela trilha (`verSessao`). Quando o `connect` responde, `invoke` já pôs
 * a sessão nova na vista; por isso a guarda é feita com a vista de antes, posta
 * e tirada sem espera nenhuma no meio, para nada sair carimbado com a errada.
 */
function guardarAVistaDeAntes(antes) {
  if (antes.sessao === null || $("tela-sessao").hidden) return;
  const nova = { sessao: vistaDaJanela.sessao, geracao: vistaDaJanela.geracao };
  vistaDaJanela.sessao = antes.sessao;
  vistaDaJanela.geracao = antes.geracao;
  try {
    guardarOEstadoDaVista(antes.sessao);
    fecharOQueEDaSessao();
    esquecerOEstadoDaSessao();
  } finally {
    vistaDaJanela.sessao = nova.sessao;
    vistaDaJanela.geracao = nova.geracao;
  }
}

/**
 * Os ganchos de uma tentativa do modal, que o `conectar` chama no desfecho.
 *
 * `largada` é a tentativa que a pessoa deixou de esperar aqui (CANCELAR ou
 * Escape com ela no ar): ela não tem como ser desfeita, e o desfecho dela
 * aparece onde apareceria sem o modal — a sessão nova abre; a recusa, na entrada.
 */
function ganchosDoModal() {
  const tentativa = {
    antes: { sessao: vistaDaJanela.sessao, geracao: vistaDaJanela.geracao },
    largada: false,
    /** Entrou: o modal fecha e a tela é da sessão nova (`depoisDeConectar`). */
    entrou() {
      if (entradaPeloModal === tentativa) entradaPeloModal = null;
      if (!tentativa.largada) fecharEntrarEmMaisUm(false);
      guardarAVistaDeAntes(tentativa.antes);
    },
    /**
     * Recusou: diz no modal e responde `true`, ou leva à entrada e responde
     * `false`, para o `conectar` seguir pelo caminho de sempre.
     */
    recusou(motivo, frase) {
      if (entradaPeloModal === tentativa) entradaPeloModal = null;
      if (!tentativa.largada && !recusaTemTelaPropria(motivo)) {
        recusarNoModal(frase(), motivo);
        // O `connect` revogou a vista no Rust (os MODs dela param); a sessão de
        // antes volta a ela pelo mesmo caminho da trilha.
        if (tentativa.antes.sessao !== null && typeof verSessao === "function") {
          verSessao(tentativa.antes.sessao).catch((falha) => console.warn("ver sessão:", falha));
        }
        return true;
      }
      fecharEntrarEmMaisUm(false);
      irParaAEntradaSemSair();
      return false;
    },
  };
  return tentativa;
}

/** CANCELAR, Escape, o × e o clique no véu. */
function desistirDeEntrarEmMaisUm() {
  const emCurso = entradaPeloModal;
  if (emCurso) {
    emCurso.largada = true;
    entradaPeloModal = null;
  }
  fecharEntrarEmMaisUm();
}

/** O nome e a imagem de um servidor onde já se esteve, ou `null`. */
async function conhecidoPeloAlvo(alvo) {
  try {
    const lista = await invoke("conhecidos");
    return (Array.isArray(lista) ? lista : []).find((c) => c.alvo === alvo) ?? null;
  } catch (falha) {
    console.warn("conhecidos:", falha);
    return null;
  }
}

/**
 * **A prévia do convite**: o que o app sabe sem discar. Nada aqui inventa o
 * que o link não traz — o nome do servidor só aparece de quem já esteve lá, e
 * a regra da porta (aprovação, senha) é dita como o que se descobre ao bater.
 */
async function desenharAPrevia(lido) {
  const f = FRASES_DE_ADICIONAR;
  const fatos = [];
  let nome = "";
  let tipo = "";
  let icone = null;
  let botao = f.entrar;
  if (lido.ligar) {
    nome = lido.ligar.nome;
    tipo = f.tipo.pessoa;
    botao = f.ligar;
    fatos.push(f.pessoa(lido.ligar.nome));
  } else if (lido.outraLinha) {
    nome = lido.escrito;
    tipo = f.tipo.link;
    botao = f.continuar;
    fatos.push(f.outraVersao);
  } else {
    const { alvo, token, tipo: qual, nome: peloNome } = lido.entrar;
    const conhecido = await conhecidoPeloAlvo(alvo);
    nome = conhecido?.nome || peloNome?.nome || alvo;
    icone = conhecido?.icone ?? null;
    tipo = f.tipo[qual] ?? f.tipo.endereco;
    // O nome e o código a que ele leva, para quem quiser conferir com quem
    // mandou (emenda de 03/12/2026 ao ADR 0069).
    if (peloNome) fatos.push(f.nomeLevaAo(peloNome.nome, peloNome.codigo), f.nomeConferido);
    fatos.push(conhecido ? f.jaEsteve(quandoFoi(conhecido.visto_em)) : f.primeiraVez);
    if (token) fatos.push(f.usoUnico);
    fatos.push(f.porta);
    const varias = typeof variasSessoes === "function" && variasSessoes();
    if (!$("tela-sessao").hidden) fatos.push(varias ? f.continua : f.sai(nomeDesteServidor()));
  }
  const marca = $("adicionar-previa-marca");
  marca.textContent = icone ? "" : Array.from(siglaDoAlvo(nome)).slice(0, 2).join("");
  marca.style.backgroundImage = icone ? `url(${uriDeIcone(icone)})` : "";
  marca.dataset.comImagem = icone ? "sim" : "nao";
  $("adicionar-previa-nome").textContent = nome;
  $("adicionar-previa-tipo").textContent = tipo;
  // Como a prévia do protótipo (`AddServer.tsx`): a regra da porta vem primeiro,
  // com o escudo; os outros fatos, embaixo, mais discretos (`camada-servidores.css`).
  const ordem = [...fatos.filter((frase) => frase === f.porta), ...fatos.filter((frase) => frase !== f.porta)];
  repovoar($("adicionar-previa-fatos"), ordem.map((frase) => {
    const li = elemento("li", frase === f.porta ? "adicionar-previa-porta" : "", frase);
    if (frase === f.porta) li.prepend($("adicionar-previa-escudo").content.cloneNode(true));
    return li;
  }));
  $("adicionar-previa-entrar").textContent = botao;
}

$("entrar-mais-forma").addEventListener("submit", async (evento) => {
  evento.preventDefault();
  if (entradaPeloModal) return;
  const escrito = $("entrar-mais-campo").value.trim();
  if (escrito === "") return;
  $("entrar-mais-erro").hidden = true;
  oferecerOTesteDeConexao($("entrar-mais-teste"), null);
  mostrarQueEstaEntrando(true);
  // **Ler não é discar**: `ler_entrada` e `analisar_convite` só leem o texto
  // (o link fica guardado no Rust para o `connect` conferir a impressão
  // digital, como sempre que um link é colado). Quem disca é o ENTRAR da
  // prévia, logo abaixo.
  const lido = await lerOQueFoiColado(escrito);
  // Fechado enquanto lia: nada segue.
  if ($("entrar-mais").hidden) return;
  mostrarQueEstaEntrando(false);
  if (lido.recusa) {
    // O texto recusado fica, como no diálogo de cima: nada saiu com ele, e a
    // pessoa corrige em vez de colar de novo.
    recusarNoModal(lido.recusa);
    return;
  }
  leituraDaPrevia = { ...lido, escrito };
  await desenharAPrevia(leituraDaPrevia);
  if ($("entrar-mais").hidden) return;
  mostrarPasso("previa");
});

/** O ENTRAR da prévia: a tentativa, pelo caminho da tela inicial. */
async function entrarPelaPrevia() {
  const lido = leituraDaPrevia;
  if (!lido || entradaPeloModal) return;
  const { escrito } = lido;
  // Daqui em diante o texto segue para uma tentativa, e sai do rascunho.
  consumirORascunhoDoConvite();
  if (lido.ligar) {
    // O código de uma pessoa liga, e ligar já soma uma sessão pela entrada,
    // com o CHAMANDO e a recusa dela (`irParaOServidorNativo`).
    fecharEntrarEmMaisUm(false);
    irParaOServidor(lido.ligar.alvo, null, null, lido.ligar.nome, null, true);
    return;
  }
  if (lido.outraLinha) {
    // A pergunta da outra versão mora no diálogo de servidores.
    fecharEntrarEmMaisUm(false);
    await abrirServidores($("trilha-adicionar"));
    entrarPelaLinha(lido.outraLinha, lido.linkDaOutraLinha ?? escrito);
    return;
  }
  const { alvo, token, linkColado } = lido.entrar;
  const naSessao = !$("tela-sessao").hidden;
  const varias = typeof variasSessoes === "function" && variasSessoes();
  if (naSessao && !varias) {
    // **A ponte de uma sessão só**: entrar noutro é sair deste. A caixa de
    // sempre pergunta, com o nome do que fica para trás; confirmado, sai e
    // entra pelo caminho do link colado da tela inicial (`irParaOServidor`,
    // já fora da sessão), que é o que leva o convite de uso único. O token
    // vive só nesta closure até lá: cancelar a caixa o larga.
    fecharEntrarEmMaisUm(false);
    pedirTrocaDeServidor(alvo, undefined, $("adicionar-previa-nome").textContent, false,
      () => irParaOServidor(alvo, null, token, undefined, linkColado));
    return;
  }
  mostrarQueEstaEntrando(true);
  const tentativa = ganchosDoModal();
  entradaPeloModal = tentativa;
  await irParaOServidor(alvo, null, token, undefined, linkColado, false, tentativa);
  // Uma tentativa que nem chegou ao desfecho (outra a substituiu): o modal não
  // fica preso em «entrando».
  if (entradaPeloModal === tentativa) {
    entradaPeloModal = null;
    mostrarQueEstaEntrando(false);
  }
}

/**
 * «Criar um servidor»: o fluxo de hospedar que já existe (`abrirHospedagem`).
 * Com várias sessões, vai à entrada sem sair de nenhuma, que é onde a
 * hospedagem se desenha; com uma só, pergunta antes de sair desta.
 */
function criarUmServidor() {
  if (!podeHospedarAqui()) {
    mostrarPasso("so-no-app");
    return;
  }
  fecharEntrarEmMaisUm(false);
  const abrir = () => abrirHospedagem().catch((falha) => console.warn("hospedar:", falha));
  if ($("tela-sessao").hidden) {
    abrir();
    return;
  }
  if (typeof variasSessoes === "function" && variasSessoes()) {
    const sessao = vistaDaJanela.sessao;
    const aoVoltar = async () => {
      if (!sessoesAbertas().some((s) => s.carimbo.sessao === sessao)) return;
      await verSessao(sessao);
      if (vistaDaJanela.sessao !== sessao || $("tela-sessao").hidden) return;
      abrirEntrarEmMaisUm($("trilha-adicionar"));
      $("adicionar-criar").focus({ preventScroll: true });
    };
    irParaAEntradaSemSair();
    abrirHospedagem(CASCA.modaisDoServidor ? aoVoltar : null).catch((falha) => console.warn("hospedar:", falha));
    return;
  }
  pedirAEntrada(abrir);
}

$("adicionar-convite").addEventListener("click", () => mostrarPasso("convite"));
$("adicionar-so-no-app-convite").addEventListener("click", () => mostrarPasso("convite"));
$("adicionar-criar").addEventListener("click", criarUmServidor);
$("adicionar-previa-entrar").addEventListener("click", () => {
  entrarPelaPrevia().catch((falha) => console.warn("entrar pela prévia:", falha));
});
$("adicionar-voltar").addEventListener("click", () => {
  mostrarPasso($("entrar-mais").dataset.passo === "previa" ? "convite" : "escolha");
});
$("adicionar-fechar").addEventListener("click", desistirDeEntrarEmMaisUm);
$("entrar-mais-cancelar").addEventListener("click", desistirDeEntrarEmMaisUm);
fecharAoClicarFora("entrar-mais", desistirDeEntrarEmMaisUm);

window.addEventListener(
  "keydown",
  (evento) => {
    if ($("entrar-mais").hidden) return;
    if (evento.key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      desistirDeEntrarEmMaisUm();
      return;
    }
    // O Tab dá a volta dentro do modal: atrás dele está a sessão.
    if (evento.key !== "Tab") return;
    const caixa = $("entrar-mais");
    const lista = [...caixa.querySelectorAll("input, button")].filter((n) => !n.disabled && !n.hidden && n.offsetParent !== null);
    if (lista.length === 0) return;
    const primeiro = lista[0];
    const ultimo = lista[lista.length - 1];
    const ativo = document.activeElement;
    if (!caixa.contains(ativo) || (evento.shiftKey && ativo === primeiro) || (!evento.shiftKey && ativo === ultimo)) {
      evento.preventDefault();
      (evento.shiftKey ? ultimo : primeiro).focus();
    }
  },
  true,
);

/**
 * Vai para um servidor, venha-se de onde vier.
 *
 * Duas origens, e elas pedem coisas diferentes:
 *
 * - **da tela de entrada**, não há sessão a largar: preenche os campos que o
 *   `conectar` lê e conecta;
 * - **de dentro de uma sessão**, há: o `trocarDeServidor` pergunta antes, com a
 *   consequência escrita, porque sair de um servidor é largar a sala e a
 *   conversa. Perguntar é a regra desta janela para o que não se desfaz.
 *
 * O apelido vem junto quando se sabe — é o daquela visita, gravado com o
 * servidor. Sem ele, o campo da entrada decide.
 *
 * `linkColado` é o `seele://` colado, quando houve um, para a recusa por versão o
 * levar à outra (`entrarPelaRecusa`). De dentro de uma sessão ele não segue: a
 * troca pergunta antes, e volta pelo alvo.
 *
 * `pelaJanela` é a terceira origem: o modal do `+` da trilha
 * (`entrarEmMaisUm`, logo abaixo), que soma uma sessão **por cima** da que está
 * na vista. Ele traz os ganchos que o `conectar` chama no desfecho, e a resposta
 * é a promessa da tentativa.
 */
function irParaOServidor(alvo, apelido, token, nome, linkColado = null, ligar = false, pelaJanela = null) {
  // **`@CÓDIGO` disca a sala pessoal primeiro, nas duas cascas** (ADR 0068). A
  // conversa direta vinha antes, e entre dois apps ela sempre respondia: a sala,
  // que é o caminho com o motor nativo e com até seis pessoas, nunca era usada.
  // No app e na página o código passa pelo `conectar` de sempre: o app disca a
  // sala, e a página entra nela como convidada (`ponte-web.js`). A direta ficou
  // só na página, como recuo de um código sem sala
  // (`recuarParaAConversaDireta`), e quem a chama é o `catch` do `conectar`,
  // com o motivo na mão.
  return irParaOServidorNativo(alvo, apelido, token, nome, linkColado, ligar, pelaJanela);
}

/** A conversa direta não chegou a começar: a frase, na linha de erro da entrada. */
function dizerQueALigacaoNaoComecou() {
  const erro = $("boot-erro");
  erro.hidden = false;
  erro.textContent = "Não foi possível iniciar a ligação. Tente novamente.";
}

/**
 * **O recuo de um código sem sala** (ADR 0068): o ponto de encontro disse que a
 * sala de `@CÓDIGO` não mora lá (`NaoLocalizou`), e a pessoa pode ter só a
 * página, que não hospeda. Tenta a conversa direta, a dois.
 *
 * Devolve se assumiu a falha: aí o `conectar` não escreve a linha vermelha. Se a
 * direta também não acha ninguém (`ausente`), `dizer` escreve a frase da sala,
 * que é a que orienta.
 *
 * **Só na página.** O app não tem conversa direta: entre apps a conversa
 * pessoal é a sala, e para quem só tem a página o caminho é essa pessoa ligar
 * para o código de quem tem o app. A frase de «não está disponível» do app diz
 * isso (`fraseDaLigacao`).
 */
function recuarParaAConversaDireta(alvo, apelido, motivo, dizer) {
  const pessoal = PONTE_NO_LUGAR_DO_TAURI ? window.seelePessoalWeb : null;
  const semSala = typeof alvo === "string" && alvo.startsWith("@") && Boolean(motivo?.NaoLocalizou);
  if (!semSala || !pessoal?.chamarCodigo) return false;
  Promise.resolve(pessoal.chamarCodigo({ codigo: alvo, apelido: apelido || undefined }))
    .then((resultado) => {
      if (resultado?.ausente) dizer();
    })
    .catch(dizerQueALigacaoNaoComecou);
  return true;
}

function irParaOServidorNativo(alvo, apelido, token, nome, linkColado = null, ligar = false, pelaJanela = null) {
  const naSessao = !$("tela-sessao").hidden;
  if (pelaJanela) {
    // **O modal do `+` soma por cima da sessão** (desenho de 01/12): nem a
    // entrada, nem a caixa da troca. A sessão da vista fica na tela enquanto a
    // tentativa anda; o desfecho é do `conectar`, pelos ganchos do modal — a
    // sessão nova abre, a recusa simples fica no modal, e o que tem tela própria
    // (a espera da portaria, a pergunta dos MODs, a senha) leva à entrada sem
    // sair de nenhuma, como o `+` levava antes.
  } else if (naSessao && ligar && typeof variasSessoes === "function" && variasSessoes()) {
    // Ligar soma uma sessão (E3 da 0.17): as abertas continuam, e não há o que
    // confirmar. A entrada mostra o CHAMANDO e a recusa.
    irParaAEntradaSemSair();
  } else if (naSessao) {
    // O nome junto: a caixa de confirmação fala por nome, e quem clicou numa
    // linha desta lista acabou de ler o nome nela. E se é uma ligação: aí a
    // caixa diz «ligar sai de», e não «trocar de servidor».
    pedirTrocaDeServidor(alvo, apelido || undefined, nome, ligar);
    return;
  }
  // O apelido daquela visita quando se sabe; senão nenhum, e `conectar` lê o
  // desta máquina.
  //
  // Esta leitura morava aqui, e era a **única** porta que a fazia: quem
  // hospedava não passava por ela e conectava sem nome. Ela desceu para o
  // `conectar`, que é por onde toda conexão passa.
  // **Quem liga entra na chamada direto depois do atendimento** (pedido do
  // dono), e no navegador o áudio só abre dentro de um gesto: é este clique de
  // LIGAR que o abre, antes de qualquer espera (`abrirOAudioDaLigacaoNoGesto`,
  // em `ponte-web.js`). A entrada na sala, depois, o reaproveita; se ele não
  // abriu, a vista diz por quê e oferece o ENTRAR NA SALA. No app, nada: o
  // áudio nativo não pede gesto. A ligação que não abre sessão solta o que
  // abriu; a que abre o entrega à sessão dela, que o solta se acabar fora da
  // sala.
  const audio = ligar && typeof abrirOAudioDaLigacaoNoGesto === "function" ? abrirOAudioDaLigacaoNoGesto(alvo) : null;
  // **Só o LIGAR (e o ATENDER) pedem a entrada sozinha na sala**: a ligação
  // aberta por uma linha da lista, ou pela trilha, não. Ver
  // `armarAEntradaSozinha`, em `camada-sessoes.js`.
  const armada = ligar && typeof armarAEntradaSozinha === "function" ? armarAEntradaSozinha(alvo) : null;
  const antes = typeof vistaDaJanela === "object" ? vistaDaJanela.sessao : null;
  if (audio) avisarDoMicrofoneDaLigacao(audio);
  // Numa ligação, o nome de quem é chamado vai junto: é dele que saem o
  // CHAMANDO e as frases de quem liga (tarefa 28 da F7).
  // O que vem de um link é convite, e não a senha que o diálogo ia lembrar.
  lembrarASenha = null;
  return conectar(alvo, apelido || undefined, token, linkColado ?? null, ligar ? { nome } : null, pelaJanela)
    .catch((falha) => console.warn("conectar:", falha))
    .finally(() => {
      if (audio) {
        avisarDoMicrofoneDaLigacao(null);
        soltarOAudioDaLigacao(audio);
      }
      // Sem sessão nova na vista, a tentativa não abriu nada: o pedido cai.
      if (armada && (typeof vistaDaJanela !== "object" || vistaDaJanela.sessao === antes)) desarmarAEntradaSozinha(armada);
    });
}

/**
 * **A pessoa sabe que o microfone abre no LIGAR** (na página): na tela
 * CHAMANDO, uma linha diz que o navegador pede o microfone agora e que ele só
 * é usado depois que atenderem. Se o navegador negar ali mesmo, a linha diz
 * na hora o que fazer, em vez de a pessoa só descobrir depois do atendimento.
 * `null` apaga a linha.
 */
let pedidoDoMicrofoneAvisado = null;
function avisarDoMicrofoneDaLigacao(audio) {
  const linha = $("boot-ligacao-microfone");
  if (!linha) return;
  const pedido = audio?.pedido ?? null;
  pedidoDoMicrofoneAvisado = pedido;
  linha.hidden = pedido === null;
  linha.textContent = pedido === null ? "" : FRASES_DAS_SESSOES.microfoneNoLigar.pedido;
  if (pedido === null) return;
  // Só a linha deste LIGAR: a de um LIGAR mais novo não é reescrita pela recusa de um velho.
  pedido.catch((falha) => {
    if (pedidoDoMicrofoneAvisado !== pedido || falha?.etapaDaVoz !== "microfone") return;
    linha.textContent = FRASES_DAS_SESSOES.microfoneNoLigar.negado;
  });
}

// --------------------------------------------------------------------------
// O caminho entre pares — §5 da spec de tela
// --------------------------------------------------------------------------
//
// **O opt-in que faltava.** O núcleo, o protocolo e o servidor traziam a malha
// inteira desde a v0.11.0, e nada nesta casca declarava o consentimento — o
// `enlace.rs` registrava isso por escrito («nada em `apps/` nem no `seele-ffi`
// chama...») e o roteiro de duas máquinas marcava o passo como bloqueado. Sem
// um lugar para clicar, `emprestando` era sempre falso em produção e a tela
// vinha sempre do servidor.
//
// São dois interruptores, e o `control.rs` é explícito em não juntá-los: eles
// respondem perguntas diferentes, e quem aceita uma não aceita a outra por
// tabela.


/** O que está guardado agora, para os dois botões lerem sem perguntar de novo. */
let malhaEmMaos = { pares_que_atende: 0, assiste_por_par: false, teto_desta_versao: 1 };

/** Lê o que está guardado e desenha as duas escolhas. */
async function desenharMalha() {
  try {
    malhaEmMaos = await invoke("caminho_entre_pares");
  } catch (falha) {
    console.warn("malha:", falha);
    return;
  }
  const empresta = malhaEmMaos.pares_que_atende > 0;
  const assiste = malhaEmMaos.assiste_por_par;

  // **Estado escrito por extenso, e não um botão que muda de cor.** É a regra
  // desta tela, e o comentário de APARÊNCIA a diz inteira: uma linha que
  // informa vale mais que um controle que promete.
  $("malha-assiste-estado").textContent = assiste
    ? "Sim: posso receber telas repassadas por outra pessoa"
    : "Não: recebo as telas só do servidor";
  $("malha-empresta-estado").textContent = empresta
    ? "Sim: uso minha internet para repassar a tela a outra pessoa"
    : "Não: não uso minha internet para repassar telas";
  $("malha-assiste").textContent = assiste ? "Desativar" : "Ativar";
  $("malha-empresta").textContent = empresta ? "Desativar" : "Ativar";

  // O teto vem do núcleo, e não escrito aqui: duas cópias do mesmo número
  // divergem no dia em que ele subir, e a tela passaria a prometer o que o
  // cliente não cumpre.
  $("malha-teto").textContent =
    malhaEmMaos.teto_desta_versao === 1
      ? "Você repassa a tela para no máximo 1 pessoa por vez."
      : `Você repassa a tela para no máximo ${malhaEmMaos.teto_desta_versao} pessoas ao mesmo tempo.`;
}

/** Guarda a escolha, e a declara na sessão se houver uma. */
async function guardarMalha(empresta, assiste) {
  const estado = $("malha-estado");
  try {
    await invoke("consentir_no_caminho_entre_pares", {
      paresQueAtende: empresta ? malhaEmMaos.teto_desta_versao : 0,
      assistePorPar: assiste,
    });
    // **Dito, e não suposto.** A retirada alcança o que já está no ar: o núcleo
    // derruba os caminhos de par abertos antes de a declaração nova sair, e
    // quem estava sendo servido volta a ser servido pelo servidor. Quem acabou
    // de desligar precisa saber que isso já aconteceu.
    estado.textContent =
      empresta || assiste
        ? "Salvo. Vale agora e nas próximas vezes."
        : "Salvo. Você não repassa telas e recebe tudo do servidor.";
  } catch (falha) {
    estado.textContent = fraseDeErro(falha);
  }
  await desenharMalha();
}

$("malha-assiste").addEventListener("click", () => {
  guardarMalha(malhaEmMaos.pares_que_atende > 0, !malhaEmMaos.assiste_por_par).catch((falha) =>
    console.warn("malha:", falha),
  );
});

$("malha-empresta").addEventListener("click", () => {
  guardarMalha(malhaEmMaos.pares_que_atende === 0, malhaEmMaos.assiste_por_par).catch((falha) =>
    console.warn("malha:", falha),
  );
});

// REDE-RELAY-INICIO — a exceção revisada do guarda «a ui/ não oferece TURN»
// (desenho de alcance, §2): o relay é da conta de quem usa, e só no app.
// ------------------------------------------------------------------ REDE
//
// O relay da Cloudflare de cada um (desenho de alcance, §2). A regra é do
// núcleo (`seele_core::relay_cloudflare`): a chave, o aceite, o teto e o uso do
// mês moram lá, e cada comando devolve o estado novo, que esta tela só desenha.
// O token entra pelo campo de senha, vai ao Rust e o campo se esvazia: ele
// nunca volta à tela.

/** O último estado que o Rust mandou (`EstadoDoRelay`). */
let relayEmMaos = null;

/** A frase de uma recusa do Rust, pelo código; nunca o texto colado. */
function fraseDoRelayRecusado(codigo) {
  return FRASES_DO_RELAY.recusas[codigo] ?? FRASES_DO_RELAY.desconhecida;
}

/** O mês `AAAA-MM` por extenso: «dezembro de 2026». */
function mesDoRelay(mes) {
  const [ano, numero] = String(mes ?? "").split("-");
  const nome = FRASES_DO_RELAY.meses[Number(numero) - 1];
  return nome && ano ? `${nome} de ${ano}` : String(mes ?? "");
}

/** Bytes em GB, como a Cloudflare conta (decimal), com uma casa. */
function gbDoRelay(bytes) {
  return (Number(bytes || 0) / 1e9).toLocaleString("pt-BR", { maximumFractionDigits: 1 });
}

/** O aceite, com as palavras entre `*` em destaque, montado por DOM. */
function desenharAceiteDoRelay() {
  const alvo = $("rede-relay-aceite");
  if (alvo.childNodes.length) return;
  FRASES_DO_RELAY.aceite.split("*").forEach((pedaco, i) => {
    if (i % 2 === 1) {
      const forte = document.createElement("strong");
      forte.textContent = pedaco;
      alvo.append(forte);
    } else {
      alvo.append(document.createTextNode(pedaco));
    }
  });
}

/**
 * **A nuvem de voz e tela fica fora do app na 2.0** (decisão do coordenador,
 * a confirmar pelo dono): o interruptor único. Desligado, os blocos
 * `[data-nuvem-no-app]` de REDE ficam escondidos e `desenharNuvem` não pergunta
 * nada ao Rust. A hospedagem do app já passa sempre `nuvem: None`
 * (`seele_server::hospedagem`); a nuvem só liga no `seeled --nuvem <arquivo>`,
 * para quem quiser testar. O código e o aceite ficam: para voltar, `true`.
 */
const NUVEM_NO_APP = false;

for (const bloco of document.querySelectorAll("[data-nuvem-no-app]")) bloco.hidden = !NUVEM_NO_APP;

/**
 * Se a conta SEELE está aberta: com ela, a configuração da Cloudflare vai
 * junto com a conta (desde a 2.0.6, `seele_core::relay_cloudflare`, «Na
 * conta»), e apagar a chave aqui a apaga dos outros computadores também.
 */
let contaAbertaNaRede = false;

/** Diz se a chave vai junto com a conta ou fica só neste computador. */
async function desenharContaDoRelay() {
  try {
    const tela = await invoke("conta_estado");
    contaAbertaNaRede = Boolean(tela?.estado?.entrou);
  } catch {
    contaAbertaNaRede = false;
  }
  $("rede-relay-conta").textContent = contaAbertaNaRede ? FRASES_DO_RELAY.naConta : FRASES_DO_RELAY.soAqui;
}

/** Desenha a seção REDE a partir do estado do Rust. */
async function desenharRede() {
  desenharPonteDeAmigo().catch((falha) => console.warn("ponte de amigo:", falha));
  desenharNuvem().catch((falha) => console.warn("nuvem:", falha));
  desenharContaDoRelay().catch((falha) => console.warn("rede:", falha));
  desenharAceiteDoRelay();
  $("rede-relay-onde").textContent = FRASES_DO_RELAY.onde;
  $("rede-relay-por-app").textContent = FRASES_DO_RELAY.porApp;
  try {
    relayEmMaos = await invoke("relay_cloudflare");
  } catch (falha) {
    $("rede-relay-status").textContent = fraseDoRelayRecusado(falha);
    return;
  }
  pintarRede(relayEmMaos);
}

function pintarRede(estado) {
  if (!estado) return;
  relayEmMaos = estado;
  $("rede-relay-estado").textContent = estado.configurado
    ? FRASES_DO_RELAY.comChave(estado.final_da_chave ?? "")
    : FRASES_DO_RELAY.semChave;
  $("rede-relay-esquecer").hidden = !estado.configurado;
  $("rede-relay-aceite-estado").textContent = estado.aceito ? FRASES_DO_RELAY.aceito : FRASES_DO_RELAY.naoAceito;
  $("rede-relay-aceitar").textContent = estado.aceito ? FRASES_DO_RELAY.botaoRetirar : FRASES_DO_RELAY.botaoAceitar;
  // O campo do limite só é reescrito quando ninguém está digitando nele.
  if (document.activeElement !== $("rede-relay-teto")) $("rede-relay-teto").value = String(estado.teto_gb);
  const mes = mesDoRelay(estado.mes);
  const noTeto = Number(estado.usados_no_mes) >= Number(estado.teto_gb) * 1e9;
  $("rede-relay-uso").textContent = noTeto
    ? FRASES_DO_RELAY.noTeto({ mes, teto: estado.teto_gb.toLocaleString("pt-BR") })
    : FRASES_DO_RELAY.uso({ mes, usados: gbDoRelay(estado.usados_no_mes), teto: estado.teto_gb.toLocaleString("pt-BR") });
}

/** Faz um pedido ao relay, desenha o estado que volta e escreve a frase. */
async function mexerNoRelay(pedido, frase) {
  const status = $("rede-relay-status");
  try {
    const estado = await pedido();
    pintarRede(estado);
    status.textContent = typeof frase === "function" ? frase(estado) : frase;
    return true;
  } catch (falha) {
    status.textContent = fraseDoRelayRecusado(falha);
    return false;
  }
}

$("rede-relay-guardar").addEventListener("click", async () => {
  const id = $("rede-relay-id").value;
  const token = $("rede-relay-token").value;
  // O token sai do campo já, guardado ou não: um segredo esquecido num campo é
  // um segredo à vista de quem passar pela tela.
  $("rede-relay-token").value = "";
  const guardou = await mexerNoRelay(
    () => invoke("configurar_relay_cloudflare", { id, token }),
    FRASES_DO_RELAY.guardada,
  );
  if (guardou) $("rede-relay-id").value = "";
});

$("rede-relay-esquecer").addEventListener("click", () => {
  mexerNoRelay(
    () => invoke("esquecer_relay_cloudflare"),
    contaAbertaNaRede ? FRASES_DO_RELAY.esquecidaDaConta : FRASES_DO_RELAY.esquecida,
  ).catch((falha) => console.warn("rede:", falha));
});

// **A configuração chegou da conta** (outro computador a guardou, trocou ou
// apagou): a seção se redesenha com o estado novo, e diz de onde veio.
listen("seele://cloudflare-da-conta", () => {
  desenharRede()
    .then(() => {
      $("rede-relay-status").textContent = FRASES_DO_RELAY.chegouDaConta;
    })
    .catch((falha) => console.warn("rede:", falha));
});

$("rede-relay-aceitar").addEventListener("click", () => {
  const aceito = !relayEmMaos?.aceito;
  mexerNoRelay(
    () => invoke("aceitar_relay_cloudflare", { aceito }),
    aceito ? FRASES_DO_RELAY.aceiteGuardado : FRASES_DO_RELAY.aceiteRetirado,
  ).catch((falha) => console.warn("rede:", falha));
});

$("rede-relay-teto-guardar").addEventListener("click", () => {
  const gb = Number($("rede-relay-teto").value);
  if (!Number.isInteger(gb) || gb < 1 || gb > 100000) {
    $("rede-relay-status").textContent = FRASES_DO_RELAY.tetoInvalido;
    return;
  }
  mexerNoRelay(
    () => invoke("teto_do_relay_cloudflare", { gb }),
    (estado) => FRASES_DO_RELAY.tetoGuardado(estado.teto_gb.toLocaleString("pt-BR")),
  )
    // O limite é um só: a nuvem de voz e tela redesenha o uso com ele.
    .then(() => desenharNuvem())
    .catch((falha) => console.warn("rede:", falha));
});

$("rede-relay-testar").addEventListener("click", () => {
  $("rede-relay-status").textContent = FRASES_DO_RELAY.testando;
  mexerNoRelay(() => invoke("testar_relay_cloudflare"), FRASES_DO_RELAY.testeOk).catch((falha) =>
    console.warn("rede:", falha),
  );
});

// NUVEM-REDE-INICIO — a nuvem de voz e tela de quem hospeda (plano «a voz e a
// tela pela nuvem», N4). A regra é do núcleo (`seele_core::nuvem`): o App ID e
// o segredo do SFU, o aceite e o uso moram no arquivo do relay, com o mesmo
// limite; cada comando devolve o estado novo (`EstadoDaNuvem`), que esta tela
// só desenha. O token e o segredo saem dos campos na hora e nunca voltam.

/** O último estado da nuvem que o Rust mandou. */
let nuvemEmMaos = null;

/** A frase de uma recusa do Rust, pelo código; nunca o texto colado. */
function fraseDaNuvemRecusada(codigo) {
  return RECUSAS_DA_NUVEM_NA_REDE[codigo] ?? FRASES_DA_NUVEM_NA_REDE.desconhecida;
}

/** Um texto com as palavras entre `*` em destaque, montado por DOM, uma vez. */
function escreverComDestaque(alvo, texto) {
  if (alvo.childNodes.length) return;
  texto.split("*").forEach((pedaco, i) => {
    if (i % 2 === 1) {
      const forte = document.createElement("strong");
      forte.textContent = pedaco;
      alvo.append(forte);
    } else {
      alvo.append(document.createTextNode(pedaco));
    }
  });
}

/** Desenha a nuvem de voz e tela a partir do estado do Rust. */
async function desenharNuvem() {
  if (!NUVEM_NO_APP) return;
  escreverComDestaque($("rede-nuvem-explicacao"), FRASES_DA_NUVEM_NA_REDE.explicacao);
  escreverComDestaque($("rede-nuvem-aceite"), FRASES_DA_NUVEM_NA_REDE.aceite);
  $("rede-nuvem-onde-token").textContent = FRASES_DA_NUVEM_NA_REDE.ondeToken;
  $("rede-nuvem-onde-app").textContent = FRASES_DA_NUVEM_NA_REDE.ondeApp;
  try {
    pintarNuvem(await invoke("nuvem_cloudflare"));
  } catch (falha) {
    $("rede-nuvem-status").textContent = fraseDaNuvemRecusada(falha);
  }
}

function pintarNuvem(estado) {
  if (!estado) return;
  nuvemEmMaos = estado;
  $("rede-nuvem-estado").textContent = estado.configurado
    ? FRASES_DA_NUVEM_NA_REDE.comApp(estado.final_do_app ?? "")
    : FRASES_DA_NUVEM_NA_REDE.semApp;
  $("rede-nuvem-esquecer").hidden = !estado.configurado;
  $("rede-nuvem-aceite-estado").textContent = estado.aceito
    ? FRASES_DA_NUVEM_NA_REDE.aceito
    : FRASES_DA_NUVEM_NA_REDE.naoAceito;
  $("rede-nuvem-aceitar").textContent = estado.aceito
    ? FRASES_DA_NUVEM_NA_REDE.botaoRetirar
    : FRASES_DA_NUVEM_NA_REDE.botaoAceitar;
  const mes = mesDoRelay(estado.mes);
  const teto = Number(estado.teto_gb).toLocaleString("pt-BR");
  $("rede-nuvem-uso").textContent =
    estado.motivo === "na_cota"
      ? FRASES_DA_NUVEM_NA_REDE.naCota({ mes, teto })
      : FRASES_DA_NUVEM_NA_REDE.uso({
          mes,
          nuvem: gbDoRelay(estado.usados_pela_nuvem),
          relay: gbDoRelay(estado.usados_pelo_relay),
          total: gbDoRelay(estado.usados_no_mes),
          teto,
        });
}

/** Faz um pedido à nuvem, desenha o estado que volta e escreve a frase. */
async function mexerNaNuvem(pedido, frase) {
  const status = $("rede-nuvem-status");
  try {
    const estado = await pedido();
    pintarNuvem(estado);
    status.textContent = frase;
    // O uso do mês aparece também no limite do relay: ele redesenha.
    desenharRede().catch((falha) => console.warn("rede:", falha));
    return true;
  } catch (falha) {
    status.textContent = fraseDaNuvemRecusada(falha);
    return false;
  }
}

$("rede-nuvem-criar").addEventListener("click", async () => {
  const conta = $("rede-nuvem-conta").value;
  const token = $("rede-nuvem-token").value;
  // O token sai do campo já, criado ou não: ele serve uma vez e não fica.
  $("rede-nuvem-token").value = "";
  $("rede-nuvem-status").textContent = FRASES_DA_NUVEM_NA_REDE.criando;
  const criou = await mexerNaNuvem(
    () => invoke("criar_nuvem_cloudflare", { conta, token }),
    FRASES_DA_NUVEM_NA_REDE.criada,
  );
  if (criou) $("rede-nuvem-conta").value = "";
});

$("rede-nuvem-guardar").addEventListener("click", async () => {
  const id = $("rede-nuvem-id").value;
  const segredo = $("rede-nuvem-segredo").value;
  // O segredo sai do campo já, guardado ou não.
  $("rede-nuvem-segredo").value = "";
  const guardou = await mexerNaNuvem(
    () => invoke("configurar_nuvem_cloudflare", { id, segredo }),
    FRASES_DA_NUVEM_NA_REDE.guardada,
  );
  if (guardou) $("rede-nuvem-id").value = "";
});

$("rede-nuvem-esquecer").addEventListener("click", () => {
  mexerNaNuvem(() => invoke("esquecer_nuvem_cloudflare"), FRASES_DA_NUVEM_NA_REDE.esquecida).catch((falha) =>
    console.warn("nuvem:", falha),
  );
});

$("rede-nuvem-aceitar").addEventListener("click", () => {
  const aceito = !nuvemEmMaos?.aceito;
  mexerNaNuvem(
    () => invoke("aceitar_nuvem_cloudflare", { aceito }),
    aceito ? FRASES_DA_NUVEM_NA_REDE.aceiteGuardado : FRASES_DA_NUVEM_NA_REDE.aceiteRetirado,
  ).catch((falha) => console.warn("nuvem:", falha));
});

$("rede-nuvem-testar").addEventListener("click", () => {
  $("rede-nuvem-status").textContent = FRASES_DA_NUVEM_NA_REDE.testando;
  mexerNaNuvem(() => invoke("testar_nuvem_cloudflare"), FRASES_DA_NUVEM_NA_REDE.testeOk).catch((falha) =>
    console.warn("nuvem:", falha),
  );
});
// NUVEM-REDE-FIM
// REDE-RELAY-FIM

// REDE-RELAY-INICIO — a ponte de um amigo divide com o relay o mês e os GB do
// desenho (`mesDoRelay`, `gbDoRelay`); a regra do guarda vale aqui igual.
// ------------------------------------------------------------------ PONTE
//
// «Deixar meus amigos usarem este PC como ponte» (desenho de alcance, §3), na
// mesma seção REDE. A regra é do núcleo (`seele_core::repasse_de_amigo`): a
// opção, o limite e o uso do mês moram lá, e cada comando devolve o estado
// novo (`EstadoDaPonteNaTela`), que esta tela só desenha.

/** O último estado que o Rust mandou. */
let ponteDeAmigoEmMaos = null;

async function desenharPonteDeAmigo() {
  $("ponte-amigo-explicacao").textContent = FRASES_DA_PONTE_DE_AMIGO.explicacao;
  try {
    pintarPonteDeAmigo(await invoke("ponte_de_amigo"));
  } catch {
    // No navegador a ponte recusa: a página não empresta o PC.
    $("ponte-amigo-status").textContent = FRASES_DA_PONTE_DE_AMIGO.naPagina;
    $("ponte-amigo-ligar").disabled = true;
    $("ponte-amigo-teto-guardar").disabled = true;
  }
}

function pintarPonteDeAmigo(estado) {
  if (!estado) return;
  ponteDeAmigoEmMaos = estado;
  const frases = FRASES_DA_PONTE_DE_AMIGO;
  $("ponte-amigo-estado").textContent = estado.ligada ? frases.ligada : frases.desligada;
  $("ponte-amigo-ligar").textContent = estado.ligada ? frases.botaoDesligar : frases.botaoLigar;
  $("ponte-amigo-agora").textContent = !estado.ligada
    ? ""
    : estado.agora_nao
      ? frases.agoraNao[estado.agora_nao] ?? ""
      : frases.pronta;
  if (document.activeElement !== $("ponte-amigo-teto")) $("ponte-amigo-teto").value = String(estado.teto_gb);
  $("ponte-amigo-uso").textContent = frases.uso({
    mes: mesDoRelay(estado.mes),
    usados: gbDoRelay(estado.usados_no_mes),
    teto: estado.teto_gb.toLocaleString("pt-BR"),
  });
}

async function mexerNaPonteDeAmigo(pedido, frase) {
  const status = $("ponte-amigo-status");
  try {
    const estado = await pedido();
    pintarPonteDeAmigo(estado);
    status.textContent = typeof frase === "function" ? frase(estado) : frase;
  } catch {
    status.textContent = FRASES_DA_PONTE_DE_AMIGO.disco;
  }
}

$("ponte-amigo-ligar").addEventListener("click", () => {
  const ligada = !ponteDeAmigoEmMaos?.ligada;
  mexerNaPonteDeAmigo(() => invoke("ligar_ponte_de_amigo", { ligada }), "").catch((falha) =>
    console.warn("ponte de amigo:", falha),
  );
});

$("ponte-amigo-teto-guardar").addEventListener("click", () => {
  const gb = Number($("ponte-amigo-teto").value);
  if (!Number.isInteger(gb) || gb < 1 || gb > 10000) {
    $("ponte-amigo-status").textContent = FRASES_DA_PONTE_DE_AMIGO.tetoInvalido;
    return;
  }
  mexerNaPonteDeAmigo(
    () => invoke("teto_da_ponte_de_amigo", { gb }),
    (estado) => FRASES_DA_PONTE_DE_AMIGO.tetoGuardado(estado.teto_gb.toLocaleString("pt-BR")),
  ).catch((falha) => console.warn("ponte de amigo:", falha));
});
// REDE-RELAY-FIM
