// **Configurações num lugar só, com duas portas** (Interface 2.0, protótipo
// aprovado `ServerMenu.tsx`; `menu-servidor.js` e `tela-server.js`).
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// (`telas.cjs`), a sessão desenhada como quem hospeda (o link da porta posto):
//
// 1. **o botão Ajustes da barra abre a porta pessoal**: «Configurações», com
//    os grupos deste dispositivo, dos MODs e do aplicativo, e sem ESTE SERVIDOR;
// 2. **o nome do servidor abre o menu**, com os itens de quem hospeda
//    (configurações do servidor, convidar, pedidos, cargos, MODs, sair), o foco no primeiro, as setas andando e o Escape
//    fechando e devolvendo o foco;
// 3. **«Configurações do servidor» abre a porta do servidor**: o título dela,
//    ESTE SERVIDOR à vista, e nada de microfone, atalhos ou conta;
// 4. **«Convidar pessoas» abre A PORTA**, onde está o link;
// 5. **nenhuma seção se perdeu**: a soma das duas portas é a lista inteira;
// 6. **abrir direto uma seção da outra porta troca de porta** (o caminho da
//    portaria, `abrirSecao("secao-porta")`);
// 7a. **«Moderação» e «Pessoas banidas» no menu**, para quem pode moderar e
//    banir: cada um abre a sua caixa (a escolha, a lista dos banidos);
// 7. **sem hospedar e sem permissão**, o menu não oferece o que não se pode
//    usar: só «Meus servidores» e «Sair do servidor»;
// 7c. **num servidor cego** (ADR 0076), quem pode convidar e não hospeda (o
//    dono numa VPS) vê «Convidar pessoas» nos membros e no menu, e os dois
//    abrem o «Convidar com a chave» do selo; quem hospeda também cai nele, e
//    nunca em A PORTA (cujo link não leva a chave); sem a permissão, nada;
// 8. **nunca duas engrenagens lado a lado**: um botão de configuração no pé da
//    trilha (2.0.7; antes, no rodapé da coluna), e nenhum no cabeçalho;
// 9. **os ícones do protótipo** (`Icon.tsx`): cada item do menu com o dele, em
//    SVG de traço, e o símbolo do Ramal v5 em Ajustes;
// 10. **o cabeçalho da coluna**: a sigla (ou a imagem) à esquerda do nome, e a
//    linha de apoio sem IP à vista (pedido do dono de 04/12, a80045d3; a regra
//    está em `apoioDoServidor`, camada-servidores.js) — «Seu servidor» quando
//    `onde_estou` diz `Guardado`; noutro, o `seele://nome` conferido
//    (`nomes_dos_servidores`), senão o código do servidor
//    (`codigo_do_servidor_da_sessao`), e nunca o endereço discado; sem código,
//    nada (nem o endereço, nem o convite, que pode levar token);
// 11. **o estado da pessoa**: «Disponível» fora de sala; «Na chamada»,
//    «Falando», «Microfone desligado» e «Som desligado» dentro (2.0.7: no
//    Ramal a linha não fica à vista sob o nome; confere-se o texto).
//
//   node apps/seele-app/bancada/configuracoes-em-duas-portas.cjs [pasta-de-saida]
//
// Retratos em `<pasta>/configuracoes-*.png`. Sai com 0 só se todos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "configuracoes-"));
fs.mkdirSync(saida, { recursive: true });

function ponte({ fixas, retrato1 }) {
  window.__chamadas = [];
  window.__retrato = retrato1;
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        window.__chamadas.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) });
        if (cmd === "snapshot") return window.__retrato;
        if (cmd === "onde_estou") return window.__onde ?? "Outro";
        if (cmd === "codigo_do_servidor_da_sessao") return window.__codigo ?? null;
        if (cmd === "nomes_dos_servidores") {
          const nomes = window.__nomes ?? {};
          return Object.fromEntries((args?.codigos ?? []).filter((c) => nomes[c]).map((c) => [c, nomes[c]]));
        }
        if (cmd === "microfones" || cmd === "saidas") return [];
        return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

function lerATela() {
  const visivel = (no) => Boolean(no) && !no.hidden && no.checkVisibility();
  const tela = document.getElementById("tela-server");
  const secoes = [...document.querySelectorAll("#tela-server .server-secao")];
  return {
    aberta: visivel(tela),
    porta: tela.dataset.porta,
    titulo: document.getElementById("server-marca-titulo").textContent,
    secoesVisiveis: secoes.filter(visivel).map((b) => b.id),
    todas: secoes.map((b) => b.id),
    gruposVisiveis: [...document.querySelectorAll("#tela-server .server-grupo")].filter(visivel).map((p) => p.id),
    atual: document.querySelector('.server-secao[aria-current="true"]')?.id ?? null,
    menu: visivel(document.getElementById("menu-servidor")),
    expandido: document.getElementById("menu-servidor-abrir").getAttribute("aria-expanded"),
    itens: [...document.querySelectorAll("#menu-servidor .menu-servidor-item")].filter((b) => !b.hidden).map((b) => b.id),
    rotuloDoMenu: document.getElementById("menu-servidor-abrir").getAttribute("aria-label"),
    foco: document.activeElement?.id ?? null,
    engrenagens: [...document.querySelectorAll('[data-glifo="engrenagem"], [data-icone="ajustes"]')].filter(visivel).map((b) => b.id),
  };
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await chromium.launch({ headless: true });
  const aba = await navegador.newPage({ viewport: { width: 1280, height: 860 } });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  // Protocolo 13: um servidor que conhece a lista de banidos («Pessoas banidas»).
  const R = retrato({ server: "Casa do Lago", protocolo: 13 });
  await aba.addInitScript(ponte, { fixas: respostas(), retrato1: R });
  await aba.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await aba.waitForTimeout(700);
  await aba.evaluate((r) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    desenhar(r);
    // Quem hospeda: o link da porta posto, como o `atualizarPorta` faz.
    guardarOLinkDaPorta("seele://127.0.0.1:8383?fp=00&convite=AAA");
  }, R);
  await aba.waitForTimeout(400);

  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };
  const F = await aba.evaluate(() => ({ c: FRASES_DO_RAMAL.preferencias, m: FRASES_DO_MENU_DO_SERVIDOR, menuDe: FRASES_DO_MENU_DO_SERVIDOR.abrir("Casa do Lago") }));

  // 8. uma engrenagem só, no rodapé
  let tela = await aba.evaluate(lerATela);
  confere("uma engrenagem só, na barra de navegação, e nenhuma no cabeçalho",
    tela.engrenagens.length === 1 && tela.engrenagens[0] === "trilha-configuracoes", tela);
  confere("o botão do menu fala pelo nome do servidor", tela.rotuloDoMenu === F.menuDe, tela);

  // 1. a engrenagem: porta pessoal
  await aba.click("#trilha-configuracoes");
  await aba.waitForTimeout(400);
  tela = await aba.evaluate(lerATela);
  const pessoais = tela.secoesVisiveis;
  confere("a engrenagem abre a porta pessoal, sem ESTE SERVIDOR",
    tela.aberta && tela.porta === "pessoal" && tela.titulo === F.c.pessoal &&
      pessoais.includes("secao-audio") && pessoais.includes("secao-atalhos") && pessoais.includes("secao-conta") &&
      !pessoais.includes("secao-porta") && !pessoais.includes("secao-servidor") &&
      !tela.gruposVisiveis.includes("server-grupo-servidor"), tela);
  await aba.screenshot({ path: path.join(saida, "configuracoes-pessoal.png") });
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 1b. o foco na seção ABERTA, e o anel só com o teclado (2.0.7, revisão das
  //     capturas: com CONTA aberta, o anel laranja ficava em MICROFONE E SOM).
  const lerOFoco = () => aba.evaluate(() => ({
    foco: document.activeElement?.id ?? null,
    anel: document.activeElement?.matches(":focus-visible") ?? false,
    atual: document.querySelector('.server-secao[aria-current="true"]')?.id ?? null,
  }));
  await aba.click("#trilha-configuracoes");
  await aba.waitForTimeout(400);
  await aba.click("#secao-conta");
  await aba.waitForTimeout(200);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);
  await aba.mouse.click(5, 5);
  await aba.click("#trilha-configuracoes");
  await aba.waitForTimeout(600);
  let foco = await lerOFoco();
  confere("reaberta com o ponteiro, o foco vai para a seção aberta (CONTA), sem o anel do teclado",
    foco.atual === "secao-conta" && foco.foco === "secao-conta" && !foco.anel, foco);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);
  await aba.focus("#trilha-configuracoes");
  await aba.keyboard.press("Tab");
  await aba.keyboard.press("Shift+Tab");
  await aba.keyboard.press("Enter");
  await aba.waitForTimeout(600);
  foco = await lerOFoco();
  confere("aberta pelo teclado, o foco vai para a seção aberta, e com o anel",
    foco.atual === "secao-conta" && foco.foco === "secao-conta" && foco.anel, foco);
  // Entrar pela CONTA antes de a lista de aparelhos chegar não devolve o foco
  // à primeira seção.
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);
  await aba.evaluate(() => { abrirServer("tela-sessao"); abrirSecao("secao-audio"); });
  await aba.waitForTimeout(600);
  foco = await lerOFoco();
  confere("aberta já numa seção, o foco fica nela", foco.atual === "secao-audio" && foco.foco === "secao-audio", foco);
  // A faixa de contexto não repete a palavra: a sala é «Sala principal».
  const contexto = await aba.evaluate(() => document.getElementById("server-contexto").textContent);
  confere("a faixa diz «Na Sala principal», e não «Na sala Sala principal»",
    contexto.startsWith("Na Sala principal ·") && !/Na sala Sala/i.test(contexto), contexto);
  const outras = await aba.evaluate(() => [naSala("Jogos"), naSala("SALA 1"), naSala("Salão")]);
  confere("uma sala que não começa pela palavra continua «Na sala …»",
    JSON.stringify(outras) === JSON.stringify(["Na sala Jogos", "Na SALA 1", "Na sala Salão"]), outras);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 2. o menu
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  tela = await aba.evaluate(lerATela);
  confere("o nome do servidor abre o menu de quem hospeda, com o foco no primeiro item",
    tela.menu && tela.expandido === "true" && tela.foco === "menu-servidor-configuracoes" &&
      ["menu-servidor-configuracoes", "menu-servidor-convidar", "menu-servidor-pedidos", "menu-servidor-cargos",
        "menu-servidor-moderacao", "menu-servidor-banidos", "menu-servidor-mods", "menu-servidor-sair"].every((id) => tela.itens.includes(id)), tela);
  await aba.screenshot({ path: path.join(saida, "configuracoes-menu.png") });

  // 9. os ícones do protótipo
  const SLIDERS = "M3 6h6m4 0h8 M3 12h10m4 0h4 M3 18h3m4 0h11 M9 3v6 M16 9v6 M7 15v6";
  const icones = await aba.evaluate(() => ({
    itens: [...document.querySelectorAll("#menu-servidor .menu-servidor-item")].filter((b) => !b.hidden).map((b) => ({
      id: b.id,
      svgs: b.querySelectorAll("svg.icone-ui path").length,
      traco: b.querySelector("svg.icone-ui")?.getAttribute("stroke"),
      oculto: b.querySelector("svg.icone-ui")?.getAttribute("aria-hidden"),
      texto: b.querySelector(".menu-servidor-texto")?.textContent,
      nome: b.textContent.trim(),
    })),
    ajustes: document.querySelector(".ramal-trilha-pe #trilha-configuracoes svg.ramal-icone path")?.getAttribute("d"),
    configuracoes: document.querySelector("#menu-servidor-configuracoes svg.icone-ui path")?.getAttribute("d"),
  }));
  confere("cada item do menu tem o ícone do protótipo (traço, currentColor, escondido do leitor) e o texto",
    icones.itens.length >= 6 && icones.itens.every((i) => i.svgs === 1 && i.traco === "currentColor" && i.oculto === "true" && i.texto && i.nome === i.texto),
    icones);
  const AJUSTES_RAMAL = "M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6";
  confere("Ajustes na coluna usa o símbolo do Ramal v5 e o menu do servidor mantém o seu",
    icones.ajustes === AJUSTES_RAMAL && icones.configuracoes === SLIDERS, icones);
  await aba.keyboard.press("ArrowDown");
  tela = await aba.evaluate(lerATela);
  confere("as setas andam pelo menu", tela.foco === "menu-servidor-convidar", tela);
  await aba.keyboard.press("End");
  tela = await aba.evaluate(lerATela);
  confere("End vai ao último item (sair)", tela.foco === "menu-servidor-sair", tela);
  await aba.keyboard.press("Escape");
  await aba.waitForTimeout(100);
  tela = await aba.evaluate(lerATela);
  confere("Escape fecha o menu e devolve o foco ao botão",
    !tela.menu && tela.expandido === "false" && tela.foco === "menu-servidor-abrir", tela);

  // 3. configurações do servidor
  await aba.click("#menu-servidor-abrir");
  await aba.click("#menu-servidor-configuracoes");
  await aba.waitForTimeout(400);
  tela = await aba.evaluate(lerATela);
  const doServidor = tela.secoesVisiveis;
  confere("«Configurações do servidor» abre a porta do servidor, sem os ajustes pessoais",
    tela.aberta && !tela.menu && tela.porta === "servidor" && tela.titulo === F.c.gerenciar &&
      doServidor.includes("secao-porta") && doServidor.includes("secao-servidor") &&
      !doServidor.includes("secao-audio") && !doServidor.includes("secao-atalhos") && !doServidor.includes("secao-conta") &&
      tela.gruposVisiveis.includes("server-grupo-servidor") && !tela.gruposVisiveis.includes("server-grupo-dispositivo") &&
      ["secao-porta", "secao-servidor"].includes(tela.atual), tela);
  await aba.screenshot({ path: path.join(saida, "configuracoes-servidor.png") });

  // 5. nenhuma seção se perdeu (as escondidas por regra, como a conta da página, ficam de fora das duas)
  const escondidasPorRegra = await aba.evaluate(() =>
    [...document.querySelectorAll("#tela-server .server-secao")].filter((b) => b.closest("li")?.hidden).map((b) => b.id));
  const soma = new Set([...pessoais, ...doServidor, ...escondidasPorRegra]);
  confere("a soma das duas portas é a lista inteira de seções",
    tela.todas.every((id) => soma.has(id)), { faltam: tela.todas.filter((id) => !soma.has(id)) });
  // Os editores do servidor são seções. Uma saída por vez, sem perder a navegação.
  await aba.click("#secao-porta");
  await aba.click("#portaria-abrir");
  await aba.waitForSelector("#portaria");
  await aba.keyboard.press("Escape");
  tela = await aba.evaluate(lerATela);
  confere("Esc fecha só as regras de entrada e devolve o foco ao controle que as abriu",
    tela.aberta && tela.atual === "secao-porta" && tela.foco === "portaria-abrir" &&
    await aba.isHidden("#portaria"), tela);
  await aba.click("#secao-servidor");
  await aba.click("#secao-cargos");
  for (const nome of ["cargos", "pessoas", "explicar"]) {
    await aba.click("#cargos-aba-" + nome);
    tela = await aba.evaluate(lerATela);
    confere("Cargos na mesma janela com a aba " + nome, tela.aberta && tela.atual === "secao-cargos" &&
      await aba.isVisible("#tela-server #cargos[data-embutido] #cargos-painel-" + nome) &&
      await aba.isVisible(".ramal-ajustes-voltar") && await aba.isVisible("#server-fechar") &&
      await aba.isHidden("#cargos-fechar"), tela);
  }
  await aba.click(".ramal-ajustes-voltar");
  tela = await aba.evaluate(lerATela);
  confere("Voltar de Cargos recupera a seção anterior, inclusive o foco",
    tela.aberta && tela.atual === "secao-servidor" && tela.foco === "secao-servidor" &&
    await aba.isHidden("#cargos"), tela);
  await aba.click("#secao-cargos");
  await aba.click("#secao-conexao");
  confere("é possível sair de Cargos diretamente pela coluna",
    await aba.isVisible("#painel-conexao") && await aba.isHidden("#cargos"), null);
  await aba.click("#server-fechar");
  await aba.click("#menu-servidor-abrir");
  await aba.click("#menu-servidor-cargos");
  await aba.waitForSelector("#tela-server #cargos");
  await aba.keyboard.press("Escape");
  tela = await aba.evaluate(lerATela);
  confere("o atalho de Cargos também volta à administração", tela.aberta && tela.porta === "servidor" &&
    tela.atual !== "secao-cargos" && await aba.isHidden("#cargos"), tela);
  await aba.keyboard.press("Escape");
  await aba.waitForTimeout(250);
  tela = await aba.evaluate(lerATela);
  confere("o segundo Esc devolve o foco ao menu no servidor",
    !tela.aberta && tela.foco === "menu-servidor-abrir", tela);
  await aba.click("#trilha-inicio");
  await aba.click("#botao-server");
  await aba.waitForTimeout(650);
  tela = await aba.evaluate(lerATela);
  confere("Início só abre ajustes pessoais mesmo com o servidor conectado",
    tela.aberta && tela.porta === "pessoal" && tela.titulo === F.c.pessoal &&
    !tela.gruposVisiveis.includes("server-grupo-servidor") && !tela.secoesVisiveis.includes("secao-cargos") &&
    !tela.secoesVisiveis.includes("secao-porta") && !tela.secoesVisiveis.includes("secao-servidor") &&
    !tela.secoesVisiveis.includes("secao-conexao") && tela.secoesVisiveis.includes(tela.atual), tela);
  await aba.click("#server-fechar");
  confere("ao fechar, o foco volta para Ajustes da Início", (await aba.evaluate(lerATela)).foco === "botao-server", null);
  await aba.evaluate((r) => {
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
    guardarOLinkDaPorta("seele://127.0.0.1:8383?fp=00&convite=AAA");
  }, R);

  await aba.waitForTimeout(250);

  // 4. convidar
  await aba.click("#menu-servidor-abrir");
  await aba.click("#menu-servidor-convidar");
  await aba.waitForTimeout(500);
  tela = await aba.evaluate(lerATela);
  confere("«Convidar pessoas» abre A PORTA, onde está o link",
    tela.aberta && tela.porta === "servidor" && tela.atual === "secao-porta", tela);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  await aba.click(".ramal-trilha-convidar");
  await aba.waitForSelector('#secao-porta[aria-current="true"]');
  tela = await aba.evaluate(lerATela);
  confere("o atalho convidar abre a porta de quem hospeda",
    tela.aberta && tela.porta === "servidor" && tela.atual === "secao-porta", tela);
  await aba.click("#server-fechar");
  await aba.waitForSelector("#tela-server", { state: "hidden" });

  async function conferirMods(origem, pessoa) {
    await aba.click(origem);
    await aba.waitForSelector('#ramal-mods[aria-modal="true"] #painel-mods');
    const estado = await aba.evaluate(() => ({
      ajustes: !$("tela-server").hidden,
      dentro: $("tela-server").querySelectorAll("#painel-mods, #server-grupo-mods, #secao-mods").length,
      paineis: document.querySelectorAll("#painel-mods").length,
    }));
    confere(pessoa + " abre apenas Mods pelo " + origem,
      !estado.ajustes && estado.dentro === 0 && estado.paineis === 1, estado);
    await aba.click("#ramal-mods .ramal-modal-fechar");
    await aba.waitForSelector("#ramal-mods", { state: "hidden" });
  }
  await conferirMods(".ramal-trilha-mods", "quem hospeda");
  await aba.click("#menu-servidor-abrir");
  await conferirMods("#menu-servidor-mods", "quem hospeda");

  // 4b. «Convidar pessoas» sob a lista de membros (protótipo, `desktop-conversa`):
  // à vista para quem hospeda, e abre o mesmo caminho do item do menu.
  await aba.evaluate((r) => desenhar(r), R);
  await aba.waitForTimeout(200);
  // Na moldura do Ramal (2.0.7) a coluna fixa de membros saiu, como no
  // protótipo: o painel de pessoas abre pela porta «Pessoas» da trilha.
  await aba.click(".ramal-trilha-pessoas");
  await aba.waitForTimeout(150);
  const convidarNosMembros = await aba.evaluate(() => {
    const botao = document.getElementById("pessoas-convidar");
    const lista = document.getElementById("lista-roster").getBoundingClientRect();
    return {
      visivel: !botao.hidden && botao.checkVisibility(), texto: botao.textContent.trim(), dentro: Boolean(botao.closest(".painel-pessoas")),
      // Logo abaixo da lista, como no protótipo, e não no pé da coluna.
      distancia: Math.round(botao.getBoundingClientRect().top - lista.bottom),
    };
  });
  confere("quem hospeda vê «Convidar pessoas» no painel de membros, logo abaixo da lista",
    convidarNosMembros.visivel && convidarNosMembros.texto === F.m.convidar && convidarNosMembros.dentro &&
      convidarNosMembros.distancia >= 0 && convidarNosMembros.distancia <= 40, convidarNosMembros);
  await aba.click("#pessoas-convidar");
  await aba.waitForTimeout(500);
  tela = await aba.evaluate(lerATela);
  confere("«Convidar pessoas» dos membros abre A PORTA, como o do menu",
    tela.aberta && tela.porta === "servidor" && tela.atual === "secao-porta", tela);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 6. abrir direto uma seção da outra porta
  await aba.evaluate(async () => {
    // Como a portaria faz (`camada-portaria.js`). A lista de aparelhos não tem
    // resposta nesta ponte, e a recusa dela não é o que se prova aqui.
    await abrirServer("tela-sessao", "pessoal").catch(() => {});
    abrirSecao("secao-porta");
  });
  await aba.waitForTimeout(300);
  tela = await aba.evaluate(lerATela);
  confere("abrir direto A PORTA pela porta pessoal troca para a do servidor",
    tela.porta === "servidor" && tela.atual === "secao-porta" && tela.secoesVisiveis.includes("secao-porta"), tela);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 7a. «Pessoas banidas» abre a lista dos banidos (o mesmo `abrirBanidos` que
  // a porta do pé do painel de pessoas chamava), e «Moderação» a escolha.
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  await aba.click("#menu-servidor-banidos");
  await aba.waitForTimeout(300);
  const banidos = await aba.evaluate(() => ({
    caixa: !document.getElementById("moderar").hidden,
    lista: !document.getElementById("moderar-banidos").hidden,
    titulo: document.getElementById("moderar-titulo").textContent,
    esperado: FRASES_DOS_BANIDOS.titulo,
    menu: !document.getElementById("menu-servidor").hidden,
  }));
  confere("«Pessoas banidas», no menu do servidor, abre a lista dos banidos",
    banidos.caixa && banidos.lista && banidos.titulo === banidos.esperado && !banidos.menu, banidos);
  await aba.click("#moderar-fechar");
  await aba.waitForTimeout(200);
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  await aba.click("#menu-servidor-moderacao");
  await aba.waitForTimeout(300);
  const moderar = await aba.evaluate(() => ({
    caixa: !document.getElementById("moderar").hidden,
    escolha: !document.getElementById("moderar-escolha").hidden,
    lista: !document.getElementById("moderar-banidos").hidden,
  }));
  confere("«Moderação», no menu do servidor, abre a escolha de quem moderar",
    moderar.caixa && moderar.escolha && !moderar.lista, moderar);
  await aba.click("#moderar-fechar");
  await aba.waitForTimeout(200);

  // 7. sem hospedar e sem permissão
  await aba.evaluate((r) => {
    esquecerOLinkDaPorta();
    // Na fonte: o próximo quadro da ponte diz o mesmo.
    window.__retrato = { ...r, may_customise_server: false, may_ban: false, may_kick: false, may_move_person: false };
    desenhar(window.__retrato);
  }, R);
  await aba.waitForTimeout(300);
  await aba.click(".ramal-trilha-pessoas");
  confere("sem hospedar, o painel de membros não oferece «Convidar pessoas»",
    await aba.evaluate(() => !document.getElementById("pessoas-convidar").checkVisibility()), null);
  await aba.keyboard.press("Escape");
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  tela = await aba.evaluate(lerATela);
  confere("sem hospedar nem permissão, o menu só oferece o que se pode usar",
    tela.menu && !tela.itens.includes("menu-servidor-configuracoes") && !tela.itens.includes("menu-servidor-convidar") &&
      !tela.itens.includes("menu-servidor-pedidos") && !tela.itens.includes("menu-servidor-mods") &&
      !tela.itens.includes("menu-servidor-moderacao") && !tela.itens.includes("menu-servidor-banidos") &&
      !tela.itens.includes("menu-servidor-meus") && tela.itens.includes("menu-servidor-sair"), tela);
  await aba.keyboard.press("Escape");

  confere("a coluna também esconde o convite sem permissão",
    !(await aba.isVisible(".ramal-trilha-convidar")), null);
  await conferirMods(".ramal-trilha-mods", "quem entrou");

  // 7c. o servidor cego: o convite com a chave, para quem pode convidar
  const cego = { tem_a_chave: true, esperando: false, aviso_ao_dono: false, recusa: null };
  const lerOConviteCego = () => aba.evaluate(() => {
    const visivel = (no) => Boolean(no) && !no.hidden && no.checkVisibility();
    return {
      botao: visivel(document.getElementById("pessoas-convidar")),
      painel: visivel(document.getElementById("cego-painel")),
      convite: visivel(document.getElementById("cego-convite")),
      foco: document.activeElement?.id ?? null,
      // Desde 04/12 o convite com a chave é uma seção das Configurações
      // (CONVITES E SEGURANÇA): o que não pode abrir é A PORTA.
      porta: visivel(document.getElementById("painel-porta")),
    };
  });
  const fecharOPainelCego = () => aba.evaluate(() => abrirPainelCego(false));
  await aba.evaluate(([r, cego]) => {
    window.__retrato = { ...r, may_customise_server: true, may_ban: false, may_kick: false, may_move_person: false, cego };
    desenhar(window.__retrato);
  }, [R, cego]);
  await aba.waitForTimeout(300);
  await aba.click(".ramal-trilha-pessoas");
  let cegoLido = await lerOConviteCego();
  confere("num servidor cego, quem pode convidar e não hospeda vê «Convidar pessoas» nos membros",
    cegoLido.botao && !cegoLido.painel, cegoLido);
  await aba.click("#pessoas-convidar");
  await aba.waitForTimeout(300);
  cegoLido = await lerOConviteCego();
  confere("«Convidar pessoas» dos membros, num servidor cego, abre o convite com a chave (e não A PORTA)",
    cegoLido.painel && cegoLido.convite && cegoLido.foco === "cego-convite-para-quem" && !cegoLido.porta, cegoLido);
  await fecharOPainelCego();
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  tela = await aba.evaluate(lerATela);
  confere("num servidor cego, o menu oferece «Convidar pessoas» a quem pode convidar sem hospedar",
    tela.menu && tela.itens.includes("menu-servidor-convidar") && !tela.itens.includes("menu-servidor-pedidos"), tela);
  await aba.click("#menu-servidor-convidar");
  await aba.waitForTimeout(300);
  cegoLido = await lerOConviteCego();
  confere("«Convidar pessoas» do menu, num servidor cego, abre o convite com a chave",
    cegoLido.painel && cegoLido.convite && !cegoLido.porta, cegoLido);
  await fecharOPainelCego();
  await aba.click(".ramal-trilha-convidar");
  await aba.waitForSelector("#cego-convite");
  cegoLido = await lerOConviteCego();
  confere("o convite da coluna também respeita a chave do servidor",
    cegoLido.painel && cegoLido.convite && !cegoLido.porta, cegoLido);
  await fecharOPainelCego();

  // Quem hospeda um servidor cego: o mesmo convite com a chave, nunca A PORTA.
  await aba.evaluate(() => {
    guardarOLinkDaPorta("seele://127.0.0.1:8383?fp=00&convite=AAA");
    desenhar(window.__retrato);
  });
  await aba.waitForTimeout(300);
  await aba.click(".ramal-trilha-pessoas");
  await aba.click("#pessoas-convidar");
  await aba.waitForTimeout(300);
  cegoLido = await lerOConviteCego();
  confere("quem hospeda um servidor cego também cai no convite com a chave, e não em A PORTA",
    cegoLido.painel && cegoLido.convite && !cegoLido.porta, cegoLido);
  await fecharOPainelCego();
  // Sem a permissão e sem hospedar: nenhum convite.
  await aba.evaluate(() => {
    esquecerOLinkDaPorta();
    window.__retrato = { ...window.__retrato, may_customise_server: false };
    desenhar(window.__retrato);
  });
  await aba.waitForTimeout(300);
  await aba.click(".ramal-trilha-pessoas");
  cegoLido = await lerOConviteCego();
  await aba.keyboard.press("Escape");
  confere("num servidor cego, sem a permissão de convidar, «Convidar pessoas» não aparece", !cegoLido.botao, cegoLido);
  // De volta ao servidor comum dos passos seguintes.
  await aba.evaluate(() => {
    const { cego: _cego, ...semCego } = window.__retrato;
    window.__retrato = semCego;
    desenhar(window.__retrato);
  });
  await aba.waitForTimeout(200);

  // 10. o cabeçalho da coluna
  const cabeca = (onde, alvo, codigo = null, nomes = {}) => aba.evaluate(async ([onde, alvo, codigo, nomes]) => {
    window.__onde = onde;
    window.__codigo = codigo;
    window.__nomes = nomes;
    guardarAlvoDoServer(alvo);
    desenhar(window.__retrato);
    await new Promise((pronto) => setTimeout(pronto, 60));
    desenhar(window.__retrato);
    const apoio = document.getElementById("canais-servidor-apoio");
    const marca = document.getElementById("canais-servidor-marca").getBoundingClientRect();
    const nome = document.getElementById("canais-servidor-nome").getBoundingClientRect();
    return {
      apoio: !apoio.hidden ? apoio.textContent : null,
      sigla: document.getElementById("canais-servidor-sigla").textContent,
      semCabecalho: !marca.width && !nome.width && !apoio.checkVisibility(),
      menuVisivel: document.querySelector(".ramal-voz #menu-servidor-abrir")?.checkVisibility(),
    };
  }, [onde, alvo, codigo, nomes]);
  let c = await cabeca("Guardado", "127.0.0.1:7777");
  confere("o servidor local conserva a identificação e o menu, sem repetir o cabeçalho",
    c.apoio === "Seu servidor" && c.sigla === "CDL" && c.semCabecalho && c.menuVisivel, c);
  await aba.screenshot({ path: path.join(saida, "configuracoes-cabeca.png"), clip: { x: 0, y: 0, width: 400, height: 120 } });
  // Sem IP à vista: o endereço discado nunca aparece, nem inteiro nem curto.
  const semEndereco = (apoio) => apoio === null || !/casa\.exemplo\.net|7777|203\.0\.113\.9/.test(apoio);
  c = await cabeca("Outro", "casa.exemplo.net:7777", "7JYFP-0GJV9-SRZ2E-1AVFY");
  confere("o de outra máquina, sem nome conferido, diz o código do servidor, e não o endereço",
    c.apoio === "7JYFP-0GJV9-SRZ2E-1AVFY" && semEndereco(c.apoio), c);
  c = await cabeca("Outro", "203.0.113.9:7777", "K3QZM-1WXR8-PL0DA-9TNEH", { "K3QZM-1WXR8-PL0DA-9TNEH": "casadolago" });
  confere("com o nome conferido, diz o seele://nome, e não o código nem o endereço",
    c.apoio === "seele://casadolago" && semEndereco(c.apoio), c);
  c = await cabeca("Outro", "casa.exemplo.net:7778");
  confere("sem o código do servidor, nada embaixo do nome (nunca o endereço)", c.apoio === null, c);
  c = await cabeca("Outro", "seele://entrar?convite=AB12#token-de-uso-unico");
  confere("um convite não vira linha de apoio (pode levar token)", c.apoio === null, c);

  // 11. o estado sob o nome
  const estado = (mudancas) => aba.evaluate(([r, mudancas]) => {
    const salas = r.voice_rooms.map((sala, i) => ({ ...sala, occupied_by_us: mudancas.naSala && i === 0 }));
    window.__retrato = { ...r, ...mudancas.retrato, voice_rooms: salas };
    desenhar(window.__retrato);
    // 2.0.7: no Ramal o canto do usuário é o do protótipo («lia / Seu
    // perfil», no pé da coluna) e a linha do estado não está à vista; o que
    // se confere é o vocabulário que ela escreve.
    const linha = document.getElementById("operador-estado");
    return { texto: linha.textContent, embaixo: true };
  }, [R, mudancas]);
  const vistos = {
    fora: await estado({ naSala: false, retrato: { muted: true } }),
    sala: await estado({ naSala: true, retrato: { muted: false, speaking: false, total_isolation: false } }),
    falando: await estado({ naSala: true, retrato: { muted: false, speaking: true, total_isolation: false } }),
    mudo: await estado({ naSala: true, retrato: { muted: true, speaking: false, total_isolation: false } }),
    surdo: await estado({ naSala: true, retrato: { muted: true, speaking: false, total_isolation: true } }),
  };
  confere("o estado sob o nome diz o que o retrato diz, no vocabulário do glossário",
    vistos.fora.texto === "Disponível" && vistos.sala.texto === "Na chamada" && vistos.falando.texto === "Falando" &&
      vistos.mudo.texto === "Microfone desligado" && vistos.surdo.texto === "Som desligado" &&
      Object.values(vistos).every((v) => v.embaixo), vistos);

  await navegador.close();
  servidor.close();
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok).map(([nome]) => nome);
  console.log(JSON.stringify({ casos, erros_de_pagina: erros, retratos: saida }, null, 2));
  process.exit(reprovados.length === 0 && erros.length === 0 ? 0 : 1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
