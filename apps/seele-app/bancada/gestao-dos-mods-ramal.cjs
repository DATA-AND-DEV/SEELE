// **A gestão de MODs no modal do Ramal, no desenho de 18/12.**
//
// A UI é a real (`ui/` como está); a ponte é a da mesa de texto, com os MODs,
// o catálogo e a instalação respondidos aqui. O editor do Multiplayer é o
// mesmo dublê de `modais-do-ramal.cjs`: a superfície que o MOD registra hoje
// (`superficiesDoMod`, tela «multiplayer» do tipo diálogo), com os sete campos
// do exemplo de servidor de jogo.
//
// # O que ela prende (WebKit e Chromium, 1440×900 e 720×480)
//
//  1. Os estados do desenho: a lista de instalados com abas e busca fora da
//     rolagem, o fim da lista, a configuração do MOD dentro da moldura, as
//     permissões, instalando, erro com «Tentar novamente» e o vazio.
//  2. O catálogo só vai à rede quando a pessoa pede (ADR 0026): abrir o modal
//     e trocar de aba não chamam `catalogo_de_mods`.
//  3. A chave muda o rascunho, o rodapé diz o que está pendente, Descartar
//     volta ao conjunto de pé e Salvar chama o SALVAR que já existe.
//  4. Voltar da configuração devolve a lista na mesma posição e o foco ao
//     «Configurar» de onde se saiu.
//  5. Teclado e leitor de tela: nomes acessíveis, abas com setas, foco
//     visível, Esc limpa a busca e depois fecha, e o foco volta a quem abriu.
//  6. Claro, Escuro e «Mais contraste»: o texto e as ações têm contraste com a
//     caixa em cada um, e nenhuma ação fica fora de alcance em 720×480.
//  7. **Os vazios no mesmo eixo** (2.1.0; «modal bugado», 20/12): em
//     «Instalados» vazio, na busca sem resultado e no catálogo não
//     consultado, buscando e com erro, o título, cada linha de texto e o botão
//     têm o mesmo centro horizontal (1 px), o texto cabe na área, o bloco
//     não fica colado no topo, e a busca não cobre as abas; nos temas Claro e
//     Escuro, a 1440×900 e a 390×844.
//
//   PLAYWRIGHT=<playwright-core> node apps/seele-app/bancada/gestao-dos-mods-ramal.cjs
//
// Com `SEELE_PREVIEW_DIR`, grava as capturas de cada estado (Chromium).
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { abrir } = require("./mesa-de-texto.cjs");
const { servir } = require("./telas.cjs");
const motores = require("./playwright.cjs");

const PASTA = process.env.SEELE_PREVIEW_DIR || null;

/** Os MODs desta bancada. Nomes e resumos são ilustrativos, como no protótipo. */
function preparar({ semNada }) {
  const hash = (n) => n.toString(16).padStart(2, "0").repeat(32);
  const instaladosDoExemplo = [
    ["seele/multiplayer", "Multiplayer", "Crie servidores de jogo e entre em partidas.", "1.1.0", true],
    ["oficina/agenda", "Agenda", "Marque encontros e reserve horários.", "1.1.0", true],
    ["oficina/pulso", "Pulso", "Acompanhe a atividade das salas.", "1.2.0", false],
    ["oficina/enquetes", "Enquetes", "Crie votações nos canais de texto.", "1.3.0", true],
    ["oficina/camadas", "Camadas", "Agrupe recursos do servidor.", "1.4.0", true],
    ["oficina/favoritos", "Favoritos", "Guarde mensagens para consultar depois.", "1.0.0", true],
    ["oficina/arcade", "Arcade", "Organize partidas no servidor.", "1.1.0", true],
    ["oficina/murais", "Murais", "Fixe avisos no alto dos canais.", "1.2.0", true],
    ["oficina/placar", "Placar", "Some pontos de cada partida.", "1.3.0", false],
    ["oficina/colecoes", "Coleções", "Agrupe recursos do servidor.", "1.0.0", false],
    ["oficina/leituras", "Leituras", "Guarde mensagens para consultar depois.", "1.1.0", true],
    ["oficina/partidas", "Partidas", "Organize partidas no servidor.", "1.2.0", true],
    ["oficina/eventos", "Eventos", "Marque encontros e reserve horários.", "1.3.0", true],
    ["oficina/sorteios", "Sorteios", "Sorteie quem começa a rodada.", "1.0.0", true],
  ];
  const disponiveisDoExemplo = [
    ["oficina/ondas", "Ondas", "Acompanhe a atividade das salas.", "1.4.0"],
    ["oficina/debates", "Debates", "Crie votações nos canais de texto.", "1.0.0"],
    ["oficina/pacotes", "Pacotes", "Agrupe recursos do servidor.", "1.1.0"],
    ["oficina/marcadores", "Marcadores", "Guarde mensagens para consultar depois.", "1.2.0"],
    ["oficina/desafios", "Desafios", "Organize partidas no servidor.", "1.3.0"],
    ["oficina/lembretes", "Lembretes", "Marque encontros e reserve horários.", "1.4.0"],
    ["oficina/quadros", "Quadros", "Desenhe junto num quadro do canal.", "1.0.0"],
    ["oficina/trilhas", "Trilhas", "Toque uma trilha na sala de voz.", "1.1.0"],
    ["oficina/votos", "Votos", "Decida em grupo com prazo.", "1.2.0"],
    ["oficina/mapas", "Mapas", "Marque lugares num mapa do servidor.", "1.3.0"],
    ["oficina/recados", "Recados", "Deixe recados para quem chega.", "1.0.0"],
    ["oficina/diario", "Diário", "Escreva o resumo de cada encontro.", "1.1.0"],
    ["oficina/turnos", "Turnos", "Revezem a vez de falar.", "1.2.0"],
    ["oficina/galeria", "Galeria", "Junte as imagens de um canal.", "1.3.0"],
    ["oficina/cronometro", "Cronômetro", "Marque o tempo da rodada.", "1.0.0"],
    ["oficina/estante", "Estante", "Guarde links e arquivos do grupo.", "1.1.0"],
  ];
  const instalados = semNada ? [] : instaladosDoExemplo.map(([id, , , version, enabled], i) => ({
    id, version, api: 8, hash: hash(i + 1), client: null, arquivos: [],
    repo: id === "seele/multiplayer" ? "https://github.com/DATA-AND-DEV/SEELE-MOD-MULTIPLAYER" : "",
    reach: id === "seele/multiplayer" ? [
      "servidores de jogo na máquina de quem aceita", "baixar e rodar o servidor do jogo",
      "túnel de jogo até localhost", "entrada na navegação do servidor", "nomes de quem está no servidor",
    ] : ["mensagens do canal aberto"],
    server: id === "seele/multiplayer", tema: false, plataformas: ["app"],
    poderes: id === "seele/multiplayer" ? ["porta", "programa"] : [],
    maquina: id === "seele/multiplayer", refused: null, enabled, pinta: false, exigencia_vale_na_rede: true,
  }));
  const versao = (v, n) => ({ versao: v, hash: hash(n), api: 8, nivel: "comunidade", alcanca: [] });
  const catalogo = {
    mods: [
      ...instaladosDoExemplo.map(([id, titulo, resumo, v], i) => ({ id, titulo, resumo, versoes: [versao(v, i + 1)] })),
      ...disponiveisDoExemplo.map(([id, titulo, resumo, v], i) => ({ id, titulo, resumo, versoes: [versao(v, 100 + i)] })),
    ],
  };
  // A ponte da mesa não responde `apis_de_mod_aceitas`, pedida na carga.
  apisDeModAceitas = [6, 7, 8];
  mesa.pedidos = [];
  mesa.instalacao = null;
  mesa.instalados = instalados;
  const ligados = () => mesa.instalados.filter((m) => m.enabled);
  const conjunto = "c".repeat(64);
  const respostas = {
    mods_instalados: () => mesa.instalados,
    catalogo_de_mods: () => catalogo,
    estou_hospedando: () => true,
    conjunto_exigido_agora: () => conjunto,
    pacotes_no_cache: () => [],
    aceites_de_mods: () => [],
    // O aceite tem bancada própria (`mod-so-com-aceite.cjs`): sem ele, o MOD para
    // e a tela de configuração, que é dele, fecha junto.
    conferir_aceite_dos_mods: () => ({ aceito: true, conjunto }),
    maquinas_aceitas: () => [],
    servidor_hospedado: () => null,
    instalar_mod_do_catalogo: ({ id, versao: v }) => new Promise((ok, falha) => {
      mesa.instalacao = {
        id,
        concluir() {
          const doCatalogo = catalogo.mods.find((m) => m.id === id);
          const n = 100 + disponiveisDoExemplo.findIndex(([qual]) => qual === id);
          mesa.instalados.push({
            ...mesa.instalados[1], id, version: v, hash: doCatalogo.versoes[0].hash ?? hash(n), enabled: false,
          });
          mesa.instalacao = null;
          ok(false);
        },
        falhar() {
          mesa.instalacao = null;
          falha({ NaoRespondeu: "o download parou no meio" });
        },
      };
    }),
  };
  const chamar = invoke;
  invoke = async (cmd, args) => {
    mesa.pedidos.push(cmd);
    return Object.hasOwn(respostas, cmd) ? structuredClone(await respostas[cmd](args ?? {})) : chamar(cmd, args);
  };
  pedirAoServidor = async () => ({
    ok: true, conjunto,
    mods: ligados().map((m) => ({ id: m.id, hash: m.hash, plataformas: ["app"] })),
  });
  window.salvamentos = 0;
  salvarAlteracoes = async () => { window.salvamentos += 1; };
  return carregarMods();
}

async function nomearOServidor() {
  mesa.retrato.server = "Oficina Aurora";
  await atualizar();
}

/** O editor que o Multiplayer registra hoje, como em `modais-do-ramal.cjs`, com os campos do exemplo. */
function instalarEditor() {
  const mod = { id: "seele/multiplayer", api: 8 };
  const instancia = new InstanciaDeMod(mod.id, "teste", geracaoDaSessao, {
    entregar(evento) {
      if (evento.nome !== "acao" || evento.acao !== "abrir-multiplayer") return;
      const telas = superficiesDoMod(mod, instancia);
      telas.criar({ id: "multiplayer", tipo: "dialogo", titulo: "Multiplayer" });
      const editor = telas.de("multiplayer");
      editor.montar([
        { forma: "titulo", dentro: "Servidor de jogo" },
        { forma: "texto", dentro: "Minecraft · Java Edition / Oficina Aurora" },
        { forma: "titulo", dentro: "Geral" },
        { forma: "numero", chave: "maximo", rotulo: "Máx. jogadores", valor: 10, minimo: 1, maximo: 100 },
        { forma: "escolha", chave: "dificuldade", rotulo: "Dificuldade", valor: "normal", opcoes: [
          { valor: "peaceful", dentro: "Pacífica" }, { valor: "easy", dentro: "Fácil" },
          { valor: "normal", dentro: "Normal" }, { valor: "hard", dentro: "Difícil" },
        ] },
        { forma: "escolha", chave: "modo", rotulo: "Modo", valor: "survival", opcoes: [
          { valor: "survival", dentro: "Sobrevivência" }, { valor: "creative", dentro: "Criativo" },
          { valor: "adventure", dentro: "Aventura" }, { valor: "spectator", dentro: "Espectador" },
        ] },
        { forma: "interruptor", chave: "pvp", rotulo: "PvP", valor: true },
        { forma: "titulo", dentro: "Jogadores" },
        { forma: "interruptor", chave: "hardcore", rotulo: "Hardcore", valor: false },
        { forma: "numero", chave: "protecao", rotulo: "Proteção em volta do nascimento", valor: 16, minimo: 0, maximo: 64 },
        { forma: "numero", chave: "inativo", rotulo: "Tirar quem fica parado", valor: 0, minimo: 0, maximo: 60 },
      ]);
      editor.marcarSuja(false);
    },
  });
  instancia.estado = ESTADOS_DE_MOD.ativa;
  modsCarregados.set(mod.id, instancia);
  contribuicoesDosMods.registrar(mod, instancia, {
    ponto: "servidor.navegacao", modo: "adicionar", rotulo: "Multiplayer", acaoPrincipal: "abrir-multiplayer",
  });
  redesenharAsEntradasDeMod();
}

/** A razão de contraste entre o texto (ou a ação) e o fundo opaco mais próximo, pela tinta de fato pintada. */
function contrastes(alvos) {
  return alvos.map(([seletor, propriedade]) => {
  const no = document.querySelector(seletor);
  if (!no) return { seletor, falta: true };
  const tinta = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgba = (cor) => {
    tinta.clearRect(0, 0, 1, 1);
    tinta.fillStyle = "#000";
    tinta.fillStyle = cor;
    tinta.fillRect(0, 0, 1, 1);
    return [...tinta.getImageData(0, 0, 1, 1).data];
  };
  // «botao»: o pino da chave contra o trilho dela, que é o que diz ligada ou não.
  let fundo = propriedade === "botao" ? rgba(getComputedStyle(no).backgroundColor) : null;
  for (let el = propriedade === "color" ? no : no.parentElement; !fundo && el; el = el.parentElement) {
    const c = rgba(getComputedStyle(el).backgroundColor);
    if (c[3] > 200) { fundo = c; break; }
  }
  const frente = propriedade === "botao"
    ? rgba(getComputedStyle(no, "::after").backgroundColor)
    : rgba(getComputedStyle(no)[propriedade]);
  const luz = ([r, g, b]) => [r, g, b].map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }).reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
  const [a, b] = [luz(frente), luz(fundo)].sort((x, y) => y - x);
  return { seletor, razao: Math.round(((a + 0.05) / (b + 0.05)) * 100) / 100 };
  });
}

async function capturar(pagina, motor, largura, nome) {
  if (!PASTA || motor !== "chromium") return;
  await pagina.waitForTimeout(120);
  await pagina.screenshot({ path: path.join(PASTA, `${nome}-${largura}.png`) });
}

/** Nenhuma ação à vista fica fora da janela ou coberta. */
async function tudoAoAlcance(pagina) {
  return pagina.evaluate(() => [...document.querySelectorAll(
    "#ramal-mods button:not([hidden]), #ramal-mods input:not([hidden]), #ramal-mods [role=switch]",
  )].filter((no) => no.getClientRects().length && !no.closest("[hidden]")
    && !no.closest(".ramal-configuracoes")).flatMap((no) => {
    const area = no.closest("#painel-mods, .ramal-configuracao [role=region]");
    const caixa = no.getBoundingClientRect();
    // O que está dentro da rolagem só precisa estar ao alcance depois de rolar.
    if (area && (caixa.bottom > area.getBoundingClientRect().bottom || caixa.top < area.getBoundingClientRect().top)) return [];
    const dentro = caixa.left >= 0 && caixa.top >= 0 && caixa.right <= innerWidth && caixa.bottom <= innerHeight;
    const topo = document.elementFromPoint(caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
    return dentro && (no === topo || no.contains(topo)) ? [] : [no.getAttribute("aria-label") || no.textContent.trim() || no.className];
  }));
}

async function conferir(navegador, servidor, motor, largura, altura) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura, altura });
  try {
    await pagina.evaluate(nomearOServidor);
    await pagina.evaluate(preparar, { semNada: false });
    await pagina.evaluate(instalarEditor);
    // O nome do diálogo acompanha o título: «MODs» na lista, o do MOD no detalhe.
    const modal = pagina.locator("#ramal-mods");
    const trilha = pagina.locator(".ramal-trilha-mods");
    await trilha.focus();
    await pagina.keyboard.press("Enter");
    await pagina.getByRole("dialog", { name: "MODs", exact: true }).waitFor();
    await pagina.waitForSelector("#ramal-mods-lista > li:nth-child(14)");
    const pedidos = () => pagina.evaluate(() => mesa.pedidos);
    assert.ok(!(await pedidos()).includes("catalogo_de_mods"), "abrir o modal foi à rede buscar o catálogo");
    assert.equal(await pagina.locator("#ramal-mods .ramal-mods-sub").textContent(), "Oficina Aurora");
    // O modal fica no meio da janela, como no desenho, e não da área de conteúdo.
    const centro = await pagina.locator("#ramal-mods .ramal-modal-caixa").boundingBox();
    assert.ok(Math.abs(centro.x + centro.width / 2 - largura / 2) <= 1, `modal fora do centro: ${JSON.stringify(centro)}`);
    const abaInstalados = modal.getByRole("tab", { name: /Instalados/ });
    const abaDisponiveis = modal.getByRole("tab", { name: /Disponíveis/ });
    assert.equal(await abaInstalados.getAttribute("aria-selected"), "true");
    assert.match(await abaInstalados.textContent(), /14/);
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "11 MODs ativos neste servidor");
    // Sem o catálogo, o nome é o identificador; a linha não inventa título.
    assert.ok(await modal.getByRole("switch", { name: "Ativar oficina/agenda" }).isVisible());

    // ---- Disponíveis: o catálogo só vem quando a pessoa pede.
    await abaInstalados.focus();
    await pagina.keyboard.press("ArrowRight");
    assert.ok(await abaDisponiveis.evaluate((no) => no === document.activeElement), "a seta não andou entre as abas");
    await pagina.keyboard.press("Enter");
    await modal.getByRole("button", { name: "Buscar no catálogo" }).waitFor();
    assert.ok(!(await pedidos()).includes("catalogo_de_mods"), "trocar de aba foi à rede buscar o catálogo");
    await modal.getByRole("button", { name: "Buscar no catálogo" }).click();
    await pagina.waitForSelector("#ramal-mods-lista > li:nth-child(16)");
    assert.match(await abaDisponiveis.textContent(), /16/);

    // ---- a lista, o fim dela, e nada fora de alcance (14 instalados, 16 no catálogo).
    await abaInstalados.click();
    await modal.getByRole("switch", { name: "Ativar Agenda" }).waitFor();
    await pagina.evaluate(() => { $("painel-mods").scrollTop = 0; document.activeElement.blur(); });
    assert.deepEqual(await tudoAoAlcance(pagina), []);
    await capturar(pagina, motor, largura, "lista");
    const topo = await pagina.locator("#ramal-mods .ramal-mods-barra").boundingBox();
    await pagina.evaluate(() => { $("painel-mods").scrollTop = $("painel-mods").scrollHeight; });
    await pagina.waitForTimeout(80);
    assert.deepEqual(await pagina.locator("#ramal-mods .ramal-mods-barra").boundingBox(), topo, "a barra rolou junto");
    assert.deepEqual(await tudoAoAlcance(pagina), []);
    await capturar(pagina, motor, largura, "fim");
    await abaDisponiveis.click();
    await pagina.waitForSelector("#ramal-mods-lista > li:nth-child(16)");

    // ---- instalando, erro e a nova tentativa, na linha do próprio MOD.
    const ondas = pagina.locator('#ramal-mods-lista > li[data-mod="oficina/ondas"]');
    await ondas.getByRole("button", { name: "Instalar" }).click();
    await pagina.waitForFunction(() => mesa.instalacao?.id === "oficina/ondas");
    await ondas.getByRole("button", { name: "Instalando…" }).waitFor();
    assert.ok(await ondas.getByRole("button", { name: "Instalando…" }).isDisabled());
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "Instalando Ondas…");
    await capturar(pagina, motor, largura, "instalando");
    // Fechar no meio não perde a instalação: ao reabrir, ela continua à vista,
    // e o desfecho aparece quando chega.
    const situacao = () => pagina.textContent("#ramal-mods .ramal-mods-situacao");
    const fecharEReabrir = async (noMeio = async () => {}) => {
      await pagina.keyboard.press("Escape");
      await modal.waitFor({ state: "hidden" });
      await noMeio();
      await trilha.focus();
      await pagina.keyboard.press("Enter");
      await pagina.getByRole("dialog", { name: "MODs", exact: true }).waitFor();
    };
    await fecharEReabrir();
    await ondas.getByRole("button", { name: "Instalando…" }).waitFor();
    assert.equal(await abaDisponiveis.getAttribute("aria-selected"), "true", "reabriu longe da instalação em curso");
    assert.equal(await situacao(), "Instalando Ondas…", "ao reabrir, o rodapé perdeu a instalação em curso");
    // A falha chega com o modal fechado: a reabertura a mostra na linha e no rodapé.
    await fecharEReabrir(() => pagina.evaluate(() => mesa.instalacao.falhar()));
    assert.equal(await abaDisponiveis.getAttribute("aria-selected"), "true", "reabriu longe da falha");
    await ondas.getByRole("button", { name: "Tentar novamente" }).waitFor();
    assert.ok(await ondas.getByRole("alert").isVisible(), "a falha não está na linha do MOD");
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "Não foi possível instalar Ondas.");
    assert.equal(await pagina.locator("#ramal-mods-lista > li").first().getAttribute("data-mod"), "oficina/ondas");
    await capturar(pagina, motor, largura, "erro");
    await ondas.getByRole("button", { name: "Tentar novamente" }).click();
    await pagina.waitForFunction(() => mesa.instalacao?.id === "oficina/ondas");
    // O desfecho que chega com o modal fechado é dito na reabertura.
    await fecharEReabrir(() => pagina.evaluate(() => mesa.instalacao.concluir()));
    assert.equal(await situacao(), await pagina.evaluate(() => FRASES_DO_CATALOGO.naoLigadoAqui("oficina/ondas", "1.4.0")),
      "o fim da instalação, chegado com o modal fechado, não apareceu ao reabrir");
    await abaDisponiveis.click();
    await ondas.waitFor({ state: "detached" });
    assert.match(await abaDisponiveis.textContent(), /15/);
    assert.match(await abaInstalados.textContent(), /15/);

    // ---- de volta a Instalados: os nomes do catálogo, e a busca.
    await abaInstalados.click();
    await modal.getByRole("switch", { name: "Ativar Agenda" }).waitFor();
    const ondasInstalado = pagina.locator('#ramal-mods-lista > li[data-mod="oficina/ondas"]');
    assert.equal(await ondasInstalado.getByRole("switch").getAttribute("aria-checked"), "false", "o pacote novo entrou ligado");
    const busca = modal.getByRole("searchbox", { name: "Buscar MODs" });
    await busca.fill("zzz");
    await modal.getByRole("heading", { name: "Nenhum resultado" }).waitFor();
    await busca.press("Escape");
    assert.equal(await busca.inputValue(), "");
    assert.ok(await modal.isVisible(), "Esc na busca preenchida fechou o modal");
    await busca.fill("pulso");
    assert.equal(await pagina.locator("#ramal-mods-lista > li").count(), 1);
    await busca.fill("");

    // ---- a chave muda o rascunho; o rodapé diz o que está pendente.
    const pulso = modal.getByRole("switch", { name: "Ativar Pulso" });
    await pulso.focus();
    await pagina.keyboard.press("Space");
    await pagina.waitForFunction(() => document.querySelector('[data-mod="oficina/pulso"] [role=switch]').getAttribute("aria-checked") === "true");
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "1 alteração pendente");
    assert.ok(await pulso.evaluate((no) => no === document.activeElement), "a chave perdeu o foco ao redesenhar");
    assert.ok(await pagina.evaluate(() => getComputedStyle(document.activeElement).outlineStyle !== "none"), "sem foco visível na chave");
    assert.equal(await pagina.locator('[data-mod="oficina/pulso"] .ramal-mods-estado').textContent(), "Ativa ao salvar");
    await modal.getByRole("button", { name: "Salvar alterações" }).click();
    assert.equal(await pagina.evaluate(() => window.salvamentos), 1);
    await modal.getByRole("button", { name: "Descartar" }).click();
    await pagina.waitForFunction(() => document.querySelector('[data-mod="oficina/pulso"] [role=switch]').getAttribute("aria-checked") === "false");
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "11 MODs ativos neste servidor");


    // ---- Configurar: a tela que o MOD já tem, dentro da moldura nova.
    await pagina.evaluate(() => { $("painel-mods").scrollTop = 0; });
    const configurar = modal.getByRole("button", { name: "Configurar Multiplayer" });
    // Rolada até onde o «Configurar» ainda aparece inteiro.
    await pagina.evaluate(() => {
      const painel = $("painel-mods");
      const botao = document.querySelector('#ramal-mods-lista [data-mod-da-acao="seele/multiplayer"]');
      painel.scrollTop = Math.floor(botao.getBoundingClientRect().top - painel.getBoundingClientRect().top) - 2;
    });
    const posicao = await pagina.evaluate(() => $("painel-mods").scrollTop);
    await configurar.focus();
    await pagina.keyboard.press("Enter");
    const editor = pagina.locator('#ramal-mods .ramal-configuracao [role="region"]');
    await editor.getByRole("heading", { name: "Servidor de jogo" }).waitFor();
    assert.equal(await pagina.locator('[role="dialog"]:visible').count(), 1);
    assert.equal(await pagina.textContent("#ramal-mods .ramal-modal-titulo"), "Multiplayer");
    assert.ok(await pagina.getByRole("dialog", { name: "Multiplayer", exact: true }).isVisible());
    // O identificador é do produto, no topo da moldura.
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-sub"), "seele/multiplayer · 1.1.0 · API 8");
    assert.equal(await modal.getByRole("tab", { name: "Configuração" }).getAttribute("aria-selected"), "true");
    assert.ok(await editor.getByRole("spinbutton", { name: "Máx. jogadores" }).isVisible());
    // Um título e um caminho de volta: o cabeçalho do editor não se repete na moldura.
    assert.equal(await modal.getByRole("heading", { name: "Multiplayer", exact: true }).count(), 1, "título repetido");
    assert.equal(await modal.getByRole("button", { name: "Voltar aos mods" }).count(), 1, "mais de um caminho de volta");
    assert.equal(await editor.locator(".superficie-de-mod-titulo:visible, .superficie-de-mod-origem:visible, .superficie-de-mod-sair:visible").count(), 0, "o cabeçalho do editor apareceu");
    assert.deepEqual(await tudoAoAlcance(pagina), []);
    await pagina.evaluate(() => document.activeElement.blur());
    await capturar(pagina, motor, largura, "jogo");
    // E pelo teclado: a volta aparece uma vez só na volta inteira do Tab.
    const paradas = [];
    await editor.getByRole("spinbutton", { name: "Máx. jogadores" }).focus();
    const inicio = await pagina.evaluate(() => { window.inicioDoTab = document.activeElement; return true; });
    for (let i = 0; i < 40 && inicio; i += 1) {
      await pagina.keyboard.press("Tab");
      const parada = await pagina.evaluate(() => ({
        volta: document.activeElement === window.inicioDoTab,
        nome: document.activeElement.getAttribute("aria-label") || document.activeElement.textContent.trim().slice(0, 40),
        dentro: Boolean(document.activeElement.closest("#ramal-mods")),
      }));
      assert.ok(parada.dentro, "o Tab saiu do modal");
      if (parada.volta) break;
      paradas.push(parada.nome);
    }
    assert.equal(paradas.filter((nome) => nome === "Voltar aos mods").length, 1, "paradas do Tab: " + paradas.join(" | "));

    // ---- Permissões: o que o MOD declara, sem inventar o que ele não diz.
    await modal.getByRole("tab", { name: "Permissões e acesso" }).click();
    await modal.getByRole("heading", { name: "O que o MOD declara" }).waitFor();
    assert.ok(await editor.count() === 0 || await editor.isHidden());
    for (const frase of ["túnel de jogo até localhost", "Abre a porta do jogo", "Executa um programa na máquina"]) {
      assert.ok(await modal.getByText(frase).first().isVisible(), "falta nas permissões: " + frase);
    }
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "seele/multiplayer");
    assert.deepEqual(await tudoAoAlcance(pagina), []);
    await capturar(pagina, motor, largura, "permissoes");
    await modal.getByRole("tab", { name: "Configuração" }).click();
    await editor.getByRole("heading", { name: "Servidor de jogo" }).waitFor();

    // ---- voltar pelo «‹ MODs», no teclado: a lista na mesma posição, e o foco no «Configurar».
    await modal.getByRole("button", { name: "Voltar aos mods" }).focus();
    await pagina.keyboard.press("Enter");
    await configurar.waitFor();
    assert.ok(await configurar.evaluate((no) => no === document.activeElement), "o foco não voltou ao Configurar");
    const volta = await pagina.evaluate(() => $("painel-mods").scrollTop);
    assert.ok(posicao > 0 && Math.abs(volta - posicao) <= 1, `a lista não voltou à mesma posição (${volta} e não ${posicao})`);
    assert.ok(await configurar.evaluate((no) => {
      const caixa = no.getBoundingClientRect();
      const area = $("painel-mods").getBoundingClientRect();
      return caixa.top >= area.top - 1 && caixa.bottom <= area.bottom + 1;
    }), "o Configurar com foco ficou fora da vista: " + JSON.stringify(await configurar.evaluate((no) => [no.getBoundingClientRect().toJSON(), $("painel-mods").getBoundingClientRect().toJSON(), $("painel-mods").scrollTop])));

    // ---- os temas e o «Mais contraste».
    const alvos = [
      ["#ramal-mods .ramal-modal-titulo", "color"],
      ["#ramal-mods .ramal-mods-sub", "color"],
      ['#ramal-mods-lista > li[data-mod="oficina/agenda"] .ramal-mods-nome strong', "color"],
      ['#ramal-mods-lista > li[data-mod="oficina/agenda"] .ramal-mods-resumo', "color"],
      ['#ramal-mods-lista > li[data-mod="oficina/agenda"] .ramal-mods-estado', "color"],
      ['#ramal-mods-lista > li[data-mod="oficina/pulso"] .ramal-mods-estado', "color"],
      ["#ramal-mods .ramal-configurar", "color"],
      ["#ramal-mods .ramal-mods-aba[aria-selected=true]", "color"],
      ["#ramal-mods .ramal-mods-situacao", "color"],
      ['#ramal-mods-lista > li[data-mod="oficina/agenda"] .ramal-mods-chave', "backgroundColor"],
      ['#ramal-mods-lista > li[data-mod="oficina/agenda"] .ramal-mods-chave', "botao"],
      ['#ramal-mods-lista > li[data-mod="oficina/pulso"] .ramal-mods-chave', "botao"],
      ["#ramal-mods .ramal-mods-busca", "borderTopColor"],
    ];
    for (const [tema, contrasteMais] of [["escuro", false], ["claro", false], ["escuro", true], ["claro", true]]) {
      await pagina.emulateMedia({ contrast: contrasteMais ? "more" : "no-preference" });
      await pagina.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
      await pagina.waitForTimeout(60);
      const medidas = await pagina.evaluate(contrastes, alvos);
      for (const [i, m] of medidas.entries()) {
        assert.ok(!m.falta, `${tema}: falta ${m.seletor}`);
        const minimo = alvos[i][1] === "color" ? 4.5 : 3;
        assert.ok(m.razao >= minimo, `${tema}${contrasteMais ? " + contraste" : ""}: ${m.seletor} tem ${m.razao}:1`);
      }
      if (contrasteMais) {
        assert.ok(await pagina.evaluate(() => matchMedia("(prefers-contrast: more)").matches));
      }
      await pagina.evaluate(() => { $("painel-mods").scrollTop = 0; document.activeElement.blur(); });
      await capturar(pagina, motor, largura, `lista-${tema}${contrasteMais ? "-contraste" : ""}`);
    }
    await pagina.emulateMedia({ contrast: "no-preference" });
    await pagina.evaluate(() => { document.documentElement.dataset.tema = "escuro"; });

    // ---- Avançado: a gestão antiga inteira, com os mesmos ids.
    await modal.getByRole("button", { name: "Avançado" }).click();
    await pagina.click("#mods-aba-catalogo");
    assert.ok(await pagina.isVisible("#catalogo-buscar"), "o catálogo antigo sumiu do Avançado");
    await capturar(pagina, motor, largura, "avancado");
    await modal.getByRole("button", { name: "Voltar aos mods" }).first().click();
    await modal.getByRole("switch", { name: "Ativar Agenda" }).waitFor();

    // ---- Esc fecha, e o foco volta a quem abriu.
    await busca.focus();
    await pagina.keyboard.press("Escape");
    await modal.waitFor({ state: "hidden" });
    assert.ok(await trilha.evaluate((no) => no === document.activeElement), "o foco não voltou ao botão de MODs");
    assert.deepEqual(erros, []);
  } finally { await contexto.close(); }
}

/** O vazio: nada instalado, nada exigido. */
async function conferirVazio(navegador, servidor, motor, largura, altura) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura, altura });
  try {
    await pagina.evaluate(nomearOServidor);
    await pagina.evaluate(preparar, { semNada: true });
    await pagina.click(".ramal-trilha-mods");
    const modal = pagina.getByRole("dialog", { name: "MODs", exact: true });
    await modal.getByRole("heading", { name: "Nenhum MOD instalado" }).waitFor();
    assert.equal(await pagina.textContent("#ramal-mods .ramal-mods-situacao"), "0 MODs ativos neste servidor");
    assert.deepEqual(await tudoAoAlcance(pagina), []);
    await capturar(pagina, motor, largura, "vazio");
    await modal.getByRole("button", { name: "Ver disponíveis" }).click();
    await modal.getByRole("button", { name: "Buscar no catálogo" }).waitFor();
    assert.equal(await modal.getByRole("tab", { name: /Disponíveis/ }).getAttribute("aria-selected"), "true");
    assert.deepEqual(erros, []);
  } finally { await contexto.close(); }
}

/**
 * O bloco vazio à vista: o centro de cada peça (título, textos, botão), as
 * bordas do texto mais largo contra as da área, e a distância do topo.
 */
function medirOVazio() {
  const bloco = document.querySelector("#ramal-mods .ramal-mods-vazio");
  if (!bloco) return null;
  const centro = (no) => {
    const r = no.getBoundingClientRect();
    return Math.round((r.left + r.width / 2) * 10) / 10;
  };
  // A área do conteúdo (a vista dentro da rolagem), e não a rolagem com o
  // respiro desigual dela e o vão da barra.
  const area = bloco.parentElement.getBoundingClientRect();
  const rolagem = bloco.closest("#painel-mods").getBoundingClientRect();
  const textos = [...bloco.querySelectorAll("p")];
  const caixas = textos.map((p) => p.getBoundingClientRect());
  return {
    titulo: bloco.querySelector("h3")?.textContent ?? null,
    centros: [bloco.querySelector("h3"), ...textos, bloco.querySelector("button")].filter(Boolean).map(centro),
    eixoDaArea: Math.round((area.left + area.width / 2) * 10) / 10,
    textoCabe: caixas.every((c) => c.left >= area.left - 0.5 && c.right <= area.right + 0.5),
    pecas: { textos: textos.length, botao: Boolean(bloco.querySelector("button")) },
    doTopo: Math.round(bloco.getBoundingClientRect().top - rolagem.top),
    // As abas e a busca, lado a lado ou uma embaixo da outra, sem se cobrir.
    abasCobertas: (() => {
      const busca = document.querySelector("#ramal-mods .ramal-mods-busca").getBoundingClientRect();
      return [...document.querySelectorAll("#ramal-mods .ramal-mods-aba")].filter((aba) => {
        const r = aba.getBoundingClientRect();
        return r.right > busca.left + 0.5 && r.left < busca.right - 0.5 && r.bottom > busca.top + 0.5 && r.top < busca.bottom - 0.5;
      }).map((aba) => aba.textContent.trim());
    })(),
  };
}

/** Um estado vazio, nos temas Escuro e Claro: o mesmo eixo, dentro da área, fora do topo. */
async function conferirOVazio(pagina, motor, largura, altura, nome, pecas) {
  for (const tema of ["escuro", "claro"]) {
    await pagina.evaluate((t) => { document.documentElement.dataset.tema = t; document.activeElement?.blur(); }, tema);
    await pagina.waitForTimeout(60);
    const m = await pagina.evaluate(medirOVazio);
    const onde = `${motor} ${largura}×${altura} ${tema}, ${nome}`;
    assert.ok(m, `${onde}: o vazio não está à vista`);
    assert.deepEqual(m.pecas, pecas, `${onde}: as peças do vazio`);
    const [primeiro, ...outros] = m.centros;
    assert.ok(outros.every((c) => Math.abs(c - primeiro) <= 1), `${onde}: título, texto e botão fora do mesmo eixo: ${JSON.stringify(m)}`);
    assert.ok(Math.abs(primeiro - m.eixoDaArea) <= 1, `${onde}: o vazio fora do centro da área: ${JSON.stringify(m)}`);
    assert.ok(m.textoCabe, `${onde}: o texto passa da área: ${JSON.stringify(m)}`);
    assert.ok(m.doTopo >= 20, `${onde}: o vazio colado no topo: ${JSON.stringify(m)}`);
    assert.deepEqual(m.abasCobertas, [], `${onde}: a busca cobre as abas`);
    await capturar(pagina, motor, largura, `vazio-${nome}-${tema}`);
  }
  await pagina.evaluate(() => { document.documentElement.dataset.tema = "escuro"; });
}

/** Os vazios do modal no mesmo eixo, nos dois temas. */
async function conferirOEixoDosVazios(navegador, servidor, motor, largura, altura) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura, altura });
  try {
    await pagina.evaluate(nomearOServidor);
    await pagina.evaluate(preparar, { semNada: true });
    // A resposta do catálogo, presa ou recusada quando o caso pede.
    await pagina.evaluate(() => {
      const antes = invoke;
      window.catalogoDaBancada = null;
      invoke = async (cmd, args) => (cmd === "catalogo_de_mods" && window.catalogoDaBancada ? window.catalogoDaBancada() : antes(cmd, args));
    });
    await pagina.click(".ramal-trilha-mods");
    const modal = pagina.getByRole("dialog", { name: "MODs", exact: true });
    const conferirOEstado = (nome, pecas) => conferirOVazio(pagina, motor, largura, altura, nome, pecas);
    await modal.getByRole("heading", { name: "Nenhum MOD instalado" }).waitFor();
    await conferirOEstado("instalados", { textos: 0, botao: true });
    await modal.getByRole("tab", { name: /Disponíveis/ }).click();
    await modal.getByRole("heading", { name: "O catálogo ainda não foi consultado" }).waitFor();
    await conferirOEstado("catalogo-fechado", { textos: 1, botao: true });
    // Buscando: a resposta não chega.
    await pagina.evaluate(() => { window.catalogoDaBancada = () => new Promise(() => {}); });
    await modal.getByRole("button", { name: "Buscar no catálogo" }).click();
    await modal.getByRole("button", { name: "Buscando…" }).waitFor();
    await conferirOEstado("catalogo-buscando", { textos: 1, botao: true });
    await contexto.close();
  } catch (falha) {
    await contexto.close();
    throw falha;
  }
  // O erro e a busca sem resultado, numa página nova (a busca presa não volta).
  const outra = await abrir(navegador, servidor, { largura, altura });
  try {
    const { pagina } = outra;
    await pagina.evaluate(nomearOServidor);
    await pagina.evaluate(preparar, { semNada: false });
    await pagina.evaluate(() => {
      const antes = invoke;
      invoke = async (cmd, args) => (cmd === "catalogo_de_mods" ? Promise.reject({ NaoRespondeu: "o catálogo não respondeu" }) : antes(cmd, args));
    });
    await pagina.click(".ramal-trilha-mods");
    const modal = pagina.getByRole("dialog", { name: "MODs", exact: true });
    await modal.waitFor();
    const conferir = (nome, pecas) => conferirOVazio(pagina, motor, largura, altura, nome, pecas);
    await pagina.fill("#ramal-mods .ramal-mods-busca", "nada-com-este-nome");
    await modal.getByRole("heading", { name: "Nenhum resultado" }).waitFor();
    await conferir("busca-sem-resultado", { textos: 0, botao: true });
    await modal.getByRole("button", { name: "Limpar busca" }).click();
    await modal.getByRole("tab", { name: /Disponíveis/ }).click();
    await modal.getByRole("button", { name: "Buscar no catálogo" }).click();
    await modal.locator(".ramal-mods-vazio .ramal-mods-erro").waitFor();
    await conferir("catalogo-erro", { textos: 2, botao: true });
    assert.deepEqual(outra.erros, []);
  } finally { await outra.contexto.close(); }
}

module.exports = { preparar, nomearOServidor, instalarEditor };

if (require.main === module) (async () => {
  if (PASTA) fs.mkdirSync(PASTA, { recursive: true });
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["webkit", "chromium"]) {
      const navegador = await motores[motor]().launch({ headless: true });
      try {
        for (const [largura, altura] of [[1440, 900], [720, 480]]) {
          await conferir(navegador, servidor, motor, largura, altura);
          await conferirVazio(navegador, servidor, motor, largura, altura);
          console.log(motor, `${largura}×${altura}`,
            "lista, fim, jogo, permissões, instalando, erro, vazio, rascunho, temas, contraste, teclado e Esc OK");
        }
        for (const [largura, altura] of [[1440, 900], [390, 844]]) {
          await conferirOEixoDosVazios(navegador, servidor, motor, largura, altura);
          console.log(motor, `${largura}×${altura}`, "os vazios no mesmo eixo, Claro e Escuro, OK");
        }
      } finally { await navegador.close(); }
    }
  } finally { servidor.close(); }
})().catch((erro) => { console.error(erro); process.exitCode = 1; });
