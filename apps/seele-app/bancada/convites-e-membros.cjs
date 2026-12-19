// **Convites e membros** (pedidos do dono de 04/12, no teste da 2.0.2):
// «não consigo pegar o link, só criar um convite», «o código do servidor não
// aparece em lugar nenhum», «o painel do servidor cego está feio», «clicar no
// ícone de alguém com a barra da direita encolhida deveria abrir o perfil» e
// «a casinha tem de voltar à tela inicial».
//
// # O que esta bancada prende
//
// 1. **Servidor cego (a VPS do SEELE)**: o selo abre a seção CONVITES E
//    SEGURANÇA das Configurações do servidor (e não um popover solto); o
//    código do servidor aparece com COPIAR CÓDIGO; CRIAR LINK manda o pedido,
//    e o link que volta (`ConviteCegoCriado`) aparece no campo LINK DE
//    CONVITE e na lista dos criados agora, cada um com o seu COPIAR.
//    Ao lado do link do app, o **link do navegador** do mesmo convite
//    (`https://<origem do navegador>/#…`), também na lista; no alto, «Você é o dono deste
//    servidor» quando o servidor diz, e o **link do servidor** (`seele://`
//    com o código, sem nome conferido). Relato do dono de 05/12.
// 2. **O aviso ao dono não abre a seção por cima da tela de entrada**: só
//    com a sessão à vista.
// 3. **Portaria (servidor no PC)**: o convite criado aparece logo abaixo do
//    CRIAR CONVITE, com COPIAR, e cada convite que vale mostra o link.
// 4. **Membros recolhidos**: cada quadrado é um botão que abre a ficha.
// 5. **A casinha** volta à tela de boas-vindas sem encerrar a sessão.
//
// Rodar:  node apps/seele-app/bancada/convites-e-membros.cjs [pasta] [--antes] [--webkit]
//
// Com `--webkit`, no motor do Safari e do WKWebView do macOS (o padrão é o
// Chromium).
//
// Com `--antes`, só tira as capturas (para rodar contra a árvore anterior).

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
// A origem da página do navegador vem do produto (`seele_proto::uri::ORIGEM_DO_NAVEGADOR`),
// lida do `uri.rs` como em `link-do-navegador.cjs`: escrita aqui, ela seria a segunda
// cópia que o guarda `a_origem_do_web_app_e_escrita_num_lugar_so` recusa.
const ORIGEM_DO_NAVEGADOR = /pub const ORIGEM_DO_NAVEGADOR: &str = "([^"]+)";/.exec(
  fs.readFileSync(path.join(__dirname, "../../../crates/seele-proto/src/uri.rs"), "utf8"),
)?.[1];
if (!ORIGEM_DO_NAVEGADOR) throw new Error("a ORIGEM_DO_NAVEGADOR não foi achada no uri.rs: a leitura desta bancada quebrou");
const NAVEGADOR = `https://${ORIGEM_DO_NAVEGADOR}/#`;

const argumentos = process.argv.slice(2);
const so_capturas = argumentos.includes("--antes");
const saida = argumentos.find((a) => !a.startsWith("--")) ?? fs.mkdtempSync(path.join(os.tmpdir(), "convites-e-membros-"));
fs.mkdirSync(saida, { recursive: true });
const no_webkit = argumentos.includes("--webkit");
const sufixo = `${so_capturas ? "antes" : "depois"}${no_webkit ? "-webkit" : ""}`;

const CODIGO = "7QK2M-9XH4T-PB3NV-C8RJ5";

function ponte({ fixas, retrato1, celular, codigo, navegador }) {
  window.__retrato = retrato1;
  window.chamadas = [];
  window.ouvintes = [];
  if (celular) {
    new MutationObserver((_, o) => {
      if (!document.documentElement) return;
      document.documentElement.dataset.casca = "celular";
      o.disconnect();
    }).observe(document, { childList: true });
  }
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        window.chamadas.push({ cmd, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
        if (cmd === "snapshot") return window.__retrato;
        if (cmd === "onde_estou") return "Outro";
        if (cmd === "microfones" || cmd === "saidas") return [];
        if (cmd === "codigo_do_servidor_da_sessao") return codigo;
        if (cmd === "link_do_convite_cego") return `seele://203.0.113.10:9000?fp=4a1c…77d0&convite=${args.token}&cego=SEGREDO${args.token}`;
        // A escrita de verdade é do Rust (`seele_proto::uri::link_do_navegador_do_convite`,
        // com testes lá): aqui só a forma, para a tela.
        if (cmd === "link_do_navegador_do_convite_cego") return `${navegador}${String(args.link).slice("seele://".length)}`;
        // O que o servidor diz a esta pessoa: a dona (`window.__dono`, sim por padrão).
        if (cmd === "pedir_cargos") return { quadro: null, suas: { proprietario: window.__dono ?? true, permissoes: [] }, apelidos: {}, ultima_recusa: null };
        return Object.hasOwn(fixas, cmd) ? structuredClone(fixas[cmd]) : null;
      },
    },
    event: {
      listen: async (nome, ouvinte) => {
        window.ouvintes.push({ nome, ouvinte });
        return () => {};
      },
    },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
  window.emitir = (payload) => {
    for (const { nome, ouvinte } of window.ouvintes) if (nome === "seele://event") ouvinte({ payload });
  };
}

const agora = Math.floor(Date.now() / 1000);
const estadoDaPorta = {
  hospedando: true, aberto: false, tem_senha: false, aceita_convites: true, portaria_ligada: true,
  pendentes: 0, alcance: "Internet", hospedagem: { servidor: "A", geracao: 3, nome: "Casa do Lago" },
};
const convites = [
  {
    token: "TURMA", link: "seele://198.51.100.7:8385?fp=c3d9…&convite=TURMA", observacao: "para a turma",
    entra_direto: true, usos_gastos: 1, usos_maximos: 5, criado_em: agora - 60, expira_em: agora + 86400 * 6,
    revogado_em: null, estado: "valendo", quem_entrou: [],
  },
  {
    token: "VAZOU", link: "seele://198.51.100.7:8385?fp=c3d9…&convite=VAZOU", observacao: "vazou",
    entra_direto: true, usos_gastos: 1, usos_maximos: 1, criado_em: agora - 999, expira_em: null,
    revogado_em: agora - 10, estado: "revogado", quem_entrou: [],
  },
];

async function abrirSessao(navegador, { viewport, celular, extra = {} }) {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const aba = await navegador.newPage({ viewport, hasTouch: celular, isMobile: celular });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  const R = retrato({ server: "Casa do Lago", ...extra });
  await aba.addInitScript(ponte, {
    fixas: respostas({
      meu_servidor: { nome: "Casa do Lago", alvo: "127.0.0.1:8383" },
      estado_da_porta: estadoDaPorta,
      pedidos_da_portaria: [],
      convites_do_server: convites,
      criar_convite_do_server: "seele://198.51.100.7:8385?fp=c3d9…&convite=NOVO",
    }),
    retrato1: R,
    celular,
    codigo: CODIGO,
    navegador: NAVEGADOR,
  });
  await aba.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await aba.waitForTimeout(700);
  await aba.evaluate((r) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    if (typeof vistaDaJanela === "object") vistaDaJanela.sessao = 1;
    desenhar(r);
  }, R);
  await aba.waitForTimeout(300);
  // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
  // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
  // trilha. Abre-se antes de ler; as afirmações são as mesmas.
  return { aba, erros, servidor, R };
}

const CEGO = { tem_a_chave: true, epoca: 1, epocas: [1], esperando: false, aviso_ao_dono: false, recusa: null, marca_das_chaves: 1, lista: null };

(async () => {
  const motor = no_webkit ? require("./playwright.cjs").webkit() : require("./playwright.cjs").chromium();
  const navegador = await motor.launch({ headless: true });
  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok && !so_capturas) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };
  const tentar = async (nome, fazer) => {
    try {
      await fazer();
    } catch (falha) {
      confere(nome, false, String(falha?.message ?? falha).slice(0, 300));
    }
  };

  // ------------------------------------------------- 1 e 2: o servidor cego
  for (const [largura, altura, celular] of [[1440, 900, false], [390, 844, true]]) {
    const { aba, erros, servidor, R } = await abrirSessao(navegador, {
      viewport: { width: largura, height: altura },
      celular,
      extra: { may_customise_server: true, cego: CEGO },
    });
    await tentar(`cego ${largura}`, async () => {
      // O selo abre a seção das Configurações, e não um popover.
      await aba.evaluate(() => abrirPainelCego(true));
      await aba.waitForTimeout(500);
      const aberto = await aba.evaluate(() => {
        const painel = document.getElementById("cego-painel");
        return {
          naConfiguracao: Boolean(painel?.closest("#tela-server")),
          telaServer: !document.getElementById("tela-server").hidden,
          visivel: Boolean(painel && painel.checkVisibility()),
          codigo: document.getElementById("cego-codigo")?.value ?? null,
          codigoVisivel: Boolean(document.getElementById("cego-codigo-linha")?.checkVisibility()),
          servidor: document.getElementById("cego-servidor-link")?.value ?? null,
          servidorVisivel: Boolean(document.getElementById("cego-servidor-linha")?.checkVisibility()),
          dono: Boolean(document.getElementById("cego-dono")?.checkVisibility()),
        };
      });
      confere(`${largura}: o selo abre a seção CONVITES E SEGURANÇA nas Configurações`,
        aberto.naConfiguracao && aberto.telaServer && aberto.visivel, aberto);
      confere(`${largura}: o código do servidor aparece`, aberto.codigoVisivel && aberto.codigo === CODIGO, aberto);
      confere(`${largura}: o link do servidor aparece, seele:// com o código`,
        aberto.servidorVisivel && aberto.servidor === `seele://${CODIGO}`, aberto);
      confere(`${largura}: a seção diz ao dono que ele é o dono`, aberto.dono, aberto);
      await aba.screenshot({ path: path.join(saida, `cego-secao-${largura}-${sufixo}.png`) });

      // CRIAR LINK duas vezes; o link que volta aparece e fica listado.
      for (const [para, token] of [["Ana", "T1"], ["Bruno", "T2"]]) {
        await aba.fill("#cego-convite-para-quem", para);
        await aba.click("#cego-convite-criar");
        await aba.waitForTimeout(100);
        await aba.evaluate((token) => emitir({ ConviteCegoCriado: { token, segredo: `S${token}` } }), token);
        await aba.waitForTimeout(250);
      }
      const criado = await aba.evaluate(() => ({
        pedidos: chamadas.filter((c) => c.cmd === "criar_convite_cego").map((c) => c.args),
        link: document.getElementById("cego-convite-link")?.value ?? null,
        linkVisivel: Boolean(document.getElementById("cego-convite-link")?.checkVisibility()),
        copiar: Boolean(document.getElementById("cego-convite-link-copiar")?.checkVisibility()),
        navegador: document.getElementById("cego-convite-navegador")?.value ?? null,
        navegadorVisivel: Boolean(document.getElementById("cego-convite-navegador")?.checkVisibility()),
        copiarNavegador: Boolean(document.getElementById("cego-convite-navegador-copiar")?.checkVisibility()),
        lista: [...document.querySelectorAll("#cego-criados-lista .cego-criado")].map((li) => ({
          rotulo: li.querySelector(".rotulo")?.textContent,
          link: li.querySelector("input")?.value,
          navegador: li.querySelector("input.cego-criado-navegador")?.value ?? null,
          copiar: li.querySelector("button")?.textContent,
        })),
        situacao: document.getElementById("cego-convite-situacao")?.textContent ?? "",
      }));
      confere(`${largura}: CRIAR LINK pede o convite com a chave, com o «para quem»`,
        criado.pedidos.length === 2 && criado.pedidos[0].observacao === "Ana" && criado.pedidos[0].entraDireto === true, criado.pedidos);
      confere(`${largura}: o link criado aparece no campo, com COPIAR`,
        criado.linkVisivel && criado.copiar && /convite=T2&cego=SEGREDOT2/.test(criado.link), criado);
      confere(`${largura}: ao lado do link do app, o link do navegador do mesmo convite, com COPIAR`,
        criado.navegadorVisivel && criado.copiarNavegador &&
        criado.navegador === NAVEGADOR + "203.0.113.10:9000?fp=4a1c…77d0&convite=T2&cego=SEGREDOT2", criado);
      confere(`${largura}: cada convite da lista leva também o link do navegador`,
        criado.lista.length === 2 && criado.lista.every((i) => i.navegador?.startsWith(NAVEGADOR) && i.navegador.endsWith(i.link.slice("seele://".length))),
        criado.lista);
      confere(`${largura}: os links criados agora ficam listados, o mais novo primeiro, cada um com COPIAR`,
        criado.lista.length === 2 && criado.lista[0].rotulo === "Bruno" && /convite=T2/.test(criado.lista[0].link) &&
        criado.lista[1].rotulo === "Ana" && /convite=T1/.test(criado.lista[1].link) && criado.lista.every((i) => /Copiar/.test(i.copiar)), criado.lista);
      await aba.evaluate(() => document.getElementById("cego-criados")?.scrollIntoView({ block: "center" }));
      await aba.waitForTimeout(150);
      await aba.screenshot({ path: path.join(saida, `cego-link-${largura}-${sufixo}.png`) });

      // Quem administra e não é dono não lê «Você é o dono».
      const naoDono = await aba.evaluate(async () => {
        window.__dono = false;
        donoDoServidorCego = { sessao: undefined, dono: false, tentativas: 0, noAr: false };
        desenharPainelCego(retratoCego);
        await new Promise((ok) => setTimeout(ok, 300));
        const visivel = Boolean(document.getElementById("cego-dono")?.checkVisibility());
        window.__dono = true;
        donoDoServidorCego = { sessao: undefined, dono: false, tentativas: 0, noAr: false };
        desenharPainelCego(retratoCego);
        return visivel;
      });
      confere(`${largura}: quem não é dono não lê que é o dono`, !naoDono, naoDono);

      // SAIBA MAIS aberto: o texto longo continua lá.
      await aba.evaluate(() => {
        const d = document.getElementById("cego-saiba-mais");
        if (d) { d.open = true; d.scrollIntoView({ block: "center" }); }
      });
      await aba.waitForTimeout(150);
      await aba.screenshot({ path: path.join(saida, `cego-saiba-mais-${largura}-${sufixo}.png`) });

      // 2. O aviso ao dono, com a tela de entrada à vista: a seção não abre.
      await aba.evaluate(() => abrirPainelCego(false));
      await aba.waitForTimeout(200);
      await aba.evaluate(([r, cego]) => {
        document.getElementById("tela-sessao").hidden = true;
        document.getElementById("tela-auth").hidden = false;
        window.__retrato = { ...r, may_customise_server: true, cego: { ...cego, aviso_ao_dono: true } };
        desenharServidorCego(window.__retrato);
      }, [R, CEGO]);
      await aba.waitForTimeout(300);
      const porCima = await aba.evaluate(() => !document.getElementById("tela-server").hidden);
      confere(`${largura}: o aviso ao dono não abre nada por cima da tela de entrada`, !porCima, porCima);
      await aba.evaluate(() => {
        document.getElementById("tela-auth").hidden = true;
        document.getElementById("tela-sessao").hidden = false;
        desenharServidorCego(window.__retrato);
      });
      await aba.waitForTimeout(500);
      const depois = await aba.evaluate(() => ({
        aberta: Boolean(document.getElementById("cego-painel")?.checkVisibility()),
        aviso: Boolean(document.getElementById("cego-aviso-ao-dono")?.checkVisibility()),
      }));
      confere(`${largura}: com a sessão à vista, o aviso ao dono abre a seção, uma vez`, depois.aberta && depois.aviso, depois);
      await aba.screenshot({ path: path.join(saida, `cego-aviso-${largura}-${sufixo}.png`) });
    });
    confere(`${largura}: nenhum erro na página (cego)`, erros.length === 0, erros);
    await aba.close();
    servidor.close();
  }

  // ------------------------------------------------------- 3: a portaria
  for (const [largura, altura, celular] of [[1440, 900, false], [390, 844, true]]) {
    const { aba, erros, servidor } = await abrirSessao(navegador, { viewport: { width: largura, height: altura }, celular });
    await tentar(`portaria ${largura}`, async () => {
      await aba.evaluate(() => abrirPortaria());
      await aba.waitForFunction(() => document.querySelectorAll("#portaria-convites > li").length === 2, null, { timeout: 5000 });
      await aba.fill("#portaria-observacao", "Iria");
      await aba.click("#portaria-gerar");
      await aba.waitForTimeout(400);
      const lido = await aba.evaluate(() => ({
        criado: document.getElementById("portaria-convite-criado-link")?.value ?? null,
        criadoVisivel: Boolean(document.getElementById("portaria-convite-criado-link")?.checkVisibility()),
        copiar: document.getElementById("portaria-convite-criado-copiar")?.textContent ?? null,
        links: [...document.querySelectorAll("#portaria-convites > li")].map((li) => li.querySelector(".portaria-convite-link")?.value ?? null),
      }));
      confere(`${largura}: o convite criado na portaria aparece logo abaixo, com COPIAR`,
        lido.criadoVisivel && /convite=NOVO/.test(lido.criado) && /Copiar/.test(lido.copiar), lido);
      confere(`${largura}: cada convite que vale mostra o link; o desativado não`,
        /convite=TURMA/.test(lido.links[0] ?? "") && lido.links[1] === null, lido.links);
      await aba.screenshot({ path: path.join(saida, `portaria-${largura}-${sufixo}.png`) });
      await aba.evaluate(() => document.getElementById("portaria-convites")?.scrollIntoView({ block: "start" }));
      await aba.waitForTimeout(150);
      await aba.screenshot({ path: path.join(saida, `portaria-lista-${largura}-${sufixo}.png`) });
    });
    confere(`${largura}: nenhum erro na página (portaria)`, erros.length === 0, erros);
    await aba.close();
    servidor.close();
  }

  // ------------------------------------- 4 e 5: membros recolhidos e a casinha
  {
    const { aba, erros, servidor } = await abrirSessao(navegador, { viewport: { width: 1440, height: 900 }, celular: false });
    await tentar("membros", async () => {
      await aba.click(".ramal-trilha-pessoas");
      await aba.waitForSelector("#ramal-pessoas #lista-roster");
      await aba.screenshot({ path: path.join(saida, `membros-1440-${sufixo}.png`) });
      const membros = aba.locator("#ramal-pessoas #lista-roster button[data-ficha-pessoa]");
      confere("cada pessoa tem um único botão de ficha", await membros.count() === 3, await membros.allTextContents());
      confere("a lista reduzida saiu da lateral", await aba.locator(".pessoas-mini").count() === 0);
      // O avatar das mensagens também abre a ficha (perfis-no-chat); aqui é a linha de Pessoas.
      await aba.locator("#ramal-pessoas #lista-roster").getByRole("button", { name: /Abrir a ficha de Lia/i }).click();
      await aba.waitForSelector("#ficha-pessoa");
      const ficha = await aba.evaluate(() => ({
        aberta: !document.getElementById("ficha-pessoa")?.hidden,
        titulo: document.getElementById("ficha-pessoa-titulo")?.textContent ?? "",
      }));
      confere("clicar na linha de Lia abre a ficha dela", ficha.aberta && /Lia/.test(ficha.titulo), ficha);
      await aba.screenshot({ path: path.join(saida, `membros-ficha-1440-${sufixo}.png`) });
      await aba.keyboard.press("Escape");
      confere("sair da ficha volta à linha da pessoa dentro de Pessoas", await aba.isHidden("#ficha-pessoa")
        && await aba.isVisible("#ramal-pessoas") && await aba.isVisible("#lista-roster button[data-ficha-pessoa]:focus"));
      await aba.keyboard.press("Escape");
      confere("sair de Pessoas volta ao botão da coluna", await aba.isHidden("#ramal-pessoas")
        && await aba.isVisible(".ramal-trilha-pessoas:focus"));
      await aba.waitForTimeout(150);

      // A casinha: a entrada, sem `encerrar_sessao` nem `disconnect`.
      await aba.evaluate(() => { chamadas.length = 0; });
      await aba.click("#trilha-inicio");
      await aba.waitForTimeout(400);
      const inicio = await aba.evaluate(() => ({
        boot: !document.getElementById("tela-boot").hidden,
        sessao: !document.getElementById("tela-sessao").hidden,
        servidores: Boolean(document.querySelector("#servidores:not([hidden]), .camada-servidores:not([hidden])")),
        saiu: chamadas.filter((c) => /encerrar_sessao|disconnect|sair/.test(c.cmd)).map((c) => c.cmd),
        rotulo: document.getElementById("trilha-inicio").getAttribute("aria-label"),
      }));
      confere("a casinha volta à tela de boas-vindas, sem sair da sessão",
        inicio.boot && !inicio.sessao && inicio.saiu.length === 0 && inicio.rotulo === "Início", inicio);
      await aba.screenshot({ path: path.join(saida, `casinha-1440-${sufixo}.png`) });
    });
    confere("nenhum erro na página (membros e casinha)", erros.length === 0, erros);
    await aba.close();
    servidor.close();
  }

  await navegador.close();
  console.log(JSON.stringify(casos, null, 2));
  console.log(`capturas em ${saida}`);
  if (!so_capturas && Object.values(casos).some((ok) => !ok)) process.exit(1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
