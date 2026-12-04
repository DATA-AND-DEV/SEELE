// **«Na VPS do SEELE», na tela de preparar** (desenho de hospedagem, nomes e
// Premium, 03/12/2026, pedaço F). Com o HTML e os scripts reais; a ponte do
// Tauri é um duble. Não há Rust do outro lado: que a credencial só sai com a
// chave geral ligada, e que a frota só é chamada com direito, é de
// `conta::premium` e de `premium.rs` (`cargo test -p seele-core -p seele-app`).
//
// # O que ela mede, em 720×480, 900×600 e 1600×919
//
// 1. **A opção existe e nasce desabilitada.** ONDE O SERVIDOR RODA é um grupo
//    de opções de verdade (um `radiogroup` com nome, dois rádios nativos do
//    mesmo grupo); NESTE COMPUTADOR vem marcado, e a VPS do SEELE está à
//    vista, desabilitada, com o selo «Premium · em breve» lido junto dela
//    (`aria-describedby`) e uma linha que diz por quê.
// 2. **Sem direito, continua desabilitada**, cada caso com a sua linha: sem
//    resposta do Rust, a chave geral desligada (mesmo com uma credencial que
//    dá servidores), sem conta, e com a conta mas sem cota.
// 3. **Nada fora da janela**, e o clique na opção desabilitada não a escolhe.
// 4. **HOSPEDAR desabilitada é o de sempre**: `criar_servidor` e `hospedar`, e
//    a frota nunca é chamada.
// 5. **Com direito**, a opção se acende com o selo «Premium»; escolhida, a
//    versão e a porta deste computador saem de cena, e HOSPEDAR pede o
//    servidor à frota (`hospedar_na_vps_do_seele`) com o nome, sem criar nada
//    aqui; uma recusa da frota tem frase, e nada sobe.
// 6. **A frota desligada (`403 frota_desligada`) é o «em breve»**: a opção
//    volta a se apagar, com o selo «Premium · em breve», e NESTE COMPUTADOR
//    volta marcado.
// 7. **Com a frota respondendo, o nome, a imagem e o banner chegam ao
//    servidor** (o teste do dono em 04/12: os dois servidores dele ficaram
//    «Casa» e sem imagem). A imagem e o banner passam pelo recorte das
//    Configurações (`#recorte`, quadrado e 3:1) já no setup. A frota recebe só
//    o nome, como rótulo; quem os aplica é esta janela, depois de entrar como
//    dono: `renomear_server`, `aplicar_icone_do_server`, a versão animada do
//    mesmo PNG (`enviar_icone_animado_do_novo`, que só sobe de um GIF e só
//    num servidor 18) e `enviar_banner_do_novo`, antes de
//    `lembrar_aparencia_do_servidor`, para a
//    lista não guardar «Casa». E a entrada não para na tela «Entrar no
//    servidor»: `#tela-auth` nunca aparece, e a sessão abre direto.
//
// Rodar:  node apps/seele-app/bancada/vps-do-seele-ao-hospedar.cjs [pasta-das-capturas]

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const JANELAS = [
  { width: 720, height: 480 },
  { width: 900, height: 600 },
  { width: 1600, height: 919 },
];

const ANFITRIAO = {
  aqui: "127.0.0.1:8383",
  convite: "seele://casa.exemplo:8383#bancada",
  alcance: "PortaNoRoteador",
  porta_recusada: null,
  encontro_recusado: null,
  firewall: null,
  porta_nao_canonica: null,
};

const LINHAS = [
  { linha: "2", servidor: "2.0", apis: [7, 6], app: null, esta: true, instalada: true, tem_pacote: true, perde_conversas: false },
];

/** O `TelaDoPremium` de `premium.rs`, com tudo desligado. */
const DESLIGADO = {
  premium_ligado: false,
  com_conta: false,
  servidores_na_vps: 0,
  chamadas_pela_vps: false,
  frota_configurada: false,
  pode_hospedar_na_vps: false,
};

const CASOS_SEM_DIREITO = [
  { nome: "sem resposta do Rust", premium: null, linha: /Chega com o Premium/ },
  {
    nome: "chave geral desligada, mesmo com servidores na credencial",
    premium: { ...DESLIGADO, com_conta: true, servidores_na_vps: 2, frota_configurada: true },
    linha: /Chega com o Premium/,
  },
  { nome: "sem conta", premium: { ...DESLIGADO, premium_ligado: true }, linha: /Entre na sua conta/ },
  {
    nome: "com conta, sem cota",
    premium: { ...DESLIGADO, premium_ligado: true, com_conta: true, frota_configurada: true },
    linha: /não inclui servidores/,
  },
];

const COM_DIREITO = {
  premium_ligado: true,
  com_conta: true,
  servidores_na_vps: 1,
  chamadas_pela_vps: true,
  frota_configurada: true,
  pode_hospedar_na_vps: true,
};

const pasta = process.argv[2] && !process.argv[2].startsWith("--") ? process.argv[2] : null;
if (pasta) fs.mkdirSync(pasta, { recursive: true });

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  try {
    /** Abre a casca com o duble, e devolve a página e o que ela disse. */
    const abrir = async (viewport, premium, falhas = {}, extra = {}) => {
      const page = await browser.newPage({ viewport });
      const erros = [];
      page.on("pageerror", (e) => erros.push(e.message));
      await page.addInitScript(({ tabela, falhas }) => {
        window.chamadas = [];
        window.__TAURI__ = {
          core: { invoke: async (cmd, args) => {
            chamadas.push({ cmd, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
            if (cmd in falhas) throw falhas[cmd];
            if (cmd === "connect" && !("connect" in tabela)) return new Promise(() => {});
            return tabela[cmd] ?? null;
          } },
          event: { listen: async () => () => {} },
          window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
        };
      }, { tabela: respostas({
        linhas_para_hospedar: LINHAS,
        regras_do_icone_do_server: { limite_bytes: 8192, lado: 256 },
        regras_da_senha_do_server: { minimo: 8, maximo_em_bytes: 128 },
        criar_servidor: { id: "srv-novo", nome: "", versao: "2.0.2", caminho: "servidores/srv-novo" },
        hospedar: ANFITRIAO,
        estado_do_premium: premium,
        ...extra,
      }), falhas });
      await page.goto(`http://127.0.0.1:${server.address().port}`);
      await page.waitForTimeout(300);
      return { page, erros };
    };

    /** HOSPEDAR AQUI, sem servidor guardado, até o Premium ser perguntado. */
    const preparar = async (page) => {
      await page.click("#botao-hospedar");
      await page.waitForFunction(() => !$("tela-preparar").hidden
        && $("preparar-onde-vps-nota").textContent !== ""
        && chamadas.some((c) => c.cmd === "estado_do_premium"));
      await page.waitForTimeout(150);
    };

    /** A opção da VPS como a tela e o leitor de tela a veem. */
    const aVps = (page) => page.evaluate(() => {
      const grupo = document.querySelector("#tela-preparar .preparar-onde [role=radiogroup]");
      const radios = [...grupo.querySelectorAll("input[type=radio]")];
      const vps = $("preparar-onde-vps");
      const caixa = vps.closest("label").getBoundingClientRect();
      return {
        nomeDoGrupo: $(grupo.getAttribute("aria-labelledby"))?.textContent.trim(),
        radios: radios.map((r) => [r.id, r.name, r.checked, r.disabled]),
        descrita: vps.getAttribute("aria-describedby").split(" ").map((id) => $(id)?.textContent.trim()),
        visivel: caixa.width > 0 && caixa.height > 0,
        onde: $("tela-preparar").dataset.onde,
        porta: document.querySelector("#tela-preparar .preparar-porta").getBoundingClientRect().height > 0,
      };
    });

    const retratar = async (page, nome, viewport) => {
      if (!pasta) return;
      await page.screenshot({ path: path.join(pasta, `vps-do-seele-${nome}-${viewport.width}x${viewport.height}.png`) });
    };

    // 1, 2 e 3. Desabilitada, em cada caso sem direito, com a linha do caso.
    for (const viewport of JANELAS) {
      for (const caso of CASOS_SEM_DIREITO) {
        const { page, erros } = await abrir(viewport, caso.premium);
        await preparar(page);
        const vista = await aVps(page);
        assert.equal(vista.nomeDoGrupo, "Onde o servidor roda", `${caso.nome}: o grupo perdeu o nome`);
        assert.deepEqual(vista.radios, [
          ["preparar-onde-aqui", "preparar-onde", true, false],
          ["preparar-onde-vps", "preparar-onde", false, true],
        ], `${caso.nome}: a VPS do SEELE não nasceu desabilitada, com NESTE COMPUTADOR marcado`);
        assert.ok(vista.visivel, `${caso.nome}: a VPS do SEELE sumiu em vez de ficar à vista`);
        assert.equal(vista.descrita[0], "Premium · em breve", `${caso.nome}: o selo não é lido com a opção`);
        assert.match(vista.descrita[1], caso.linha, `${caso.nome}: a linha não diz por quê`);
        assert.equal(vista.onde, "aqui");
        assert.ok(vista.porta, `${caso.nome}: a porta deste computador sumiu`);

        // O clique na opção desabilitada não a escolhe.
        await page.click("#preparar-onde-vps", { force: true });
        assert.equal(await page.evaluate(() => $("preparar-onde-vps").checked), false, `${caso.nome}: a opção desabilitada foi escolhida`);

        // Nada fora da janela, com o cartão rolado à vista.
        await page.evaluate(() => document.querySelector("#tela-preparar .preparar-onde").scrollIntoView({ block: "start" }));
        const fora = await page.evaluate(() => {
          const problemas = [];
          const doc = document.documentElement;
          if (doc.scrollWidth > window.innerWidth) problemas.push(`a página rola de lado (${doc.scrollWidth})`);
          const rolagem = document.querySelector("#tela-preparar .area-conteudo");
          if (rolagem.scrollWidth > rolagem.clientWidth + 1) problemas.push("o conteúdo rola de lado");
          for (const el of document.querySelectorAll("#tela-preparar .preparar-onde *")) {
            const c = el.getBoundingClientRect();
            if (c.width === 0 || c.height === 0) continue;
            if (c.left < -0.5 || c.right > window.innerWidth + 0.5) problemas.push(`${el.id || el.className} passa da borda lateral`);
          }
          return problemas;
        });
        assert.deepEqual(fora, [], `${caso.nome} em ${viewport.width}×${viewport.height}`);
        if (caso === CASOS_SEM_DIREITO[0]) await retratar(page, "em-breve", viewport);

        assert.deepEqual(erros, []);
        await page.close();
      }
    }

    // 4. HOSPEDAR com a VPS desabilitada é o de sempre, e a frota não é chamada.
    {
      const { page, erros } = await abrir(JANELAS[2], null);
      await preparar(page);
      await page.fill("#preparar-nome", "Clube do Vale");
      await page.click("#preparar-confirmar");
      await page.waitForFunction(() => chamadas.some((c) => c.cmd === "hospedar"));
      const pedidos = await page.evaluate(() => chamadas.map((c) => c.cmd));
      assert.ok(pedidos.includes("criar_servidor"), "o HOSPEDAR de sempre não criou o servidor");
      assert.ok(!pedidos.includes("hospedar_na_vps_do_seele"), "a frota foi chamada sem direito");
      assert.deepEqual(erros, []);
      await page.close();
    }

    // 5. Com direito: o selo «Premium»; a versão e quem pode entrar continuam à
    //    vista (o mesmo setup nos dois lugares, teste do dono de 04/12/2026), e
    //    HOSPEDAR pede à frota com a versão e o portão, sem criar nada aqui. A
    //    recusa tem frase.
    for (const viewport of JANELAS) {
      const { page, erros } = await abrir(viewport, COM_DIREITO, { hospedar_na_vps_do_seele: "sem_cota" });
      await preparar(page);
      let vista = await aVps(page);
      assert.deepEqual(vista.radios[1], ["preparar-onde-vps", "preparar-onde", false, false], "com direito, a VPS do SEELE não se acendeu");
      assert.equal(vista.descrita[0], "Premium");
      assert.match(vista.descrita[1], /você entra como dono/);
      await page.click("#preparar-onde-vps");
      vista = await aVps(page);
      assert.equal(vista.onde, "vps");
      assert.equal(vista.porta, true, "com a VPS escolhida, «Quem pode entrar» saiu de cena");
      const versoes = await page.evaluate(() => ({
        altura: $("preparar-versoes").getBoundingClientRect().height,
        texto: $("preparar-lista-versoes").textContent,
      }));
      assert.ok(versoes.altura > 0, "com a VPS escolhida, a versão saiu de cena");
      assert.match(versoes.texto, /roda na VPS do SEELE/, `a lista de versões não diz o que a VPS hospeda: ${versoes.texto}`);
      await retratar(page, "com-direito", viewport);

      await page.fill("#preparar-nome", "Clube do Vale");
      await page.click("#preparar-confirmar");
      await page.waitForFunction(() => !$("preparar-erro").hidden);
      const depois = await page.evaluate(() => ({
        pedidos: chamadas.filter((c) => ["criar_servidor", "hospedar", "hospedar_na_vps_do_seele"].includes(c.cmd)),
        erro: $("preparar-erro").textContent,
      }));
      assert.deepEqual(depois.pedidos, [{ cmd: "hospedar_na_vps_do_seele", args: { nome: "Clube do Vale", linha: "2", senha: null } }]);
      assert.match(depois.erro, /todos os servidores na VPS em uso/, `a recusa da frota ficou sem frase: ${depois.erro}`);
      assert.deepEqual(erros, []);
      await page.close();
    }

    // 6. A frota desligada apaga a opção de novo, com o selo do «em breve».
    {
      const { page, erros } = await abrir(JANELAS[2], COM_DIREITO, { hospedar_na_vps_do_seele: "frota_desligada" });
      await preparar(page);
      await page.click("#preparar-onde-vps");
      await page.click("#preparar-confirmar");
      await page.waitForFunction(() => !$("preparar-erro").hidden);
      const vista = await aVps(page);
      assert.deepEqual(vista.radios, [
        ["preparar-onde-aqui", "preparar-onde", true, false],
        ["preparar-onde-vps", "preparar-onde", false, true],
      ], "com a frota desligada, a VPS do SEELE não voltou a se apagar");
      assert.equal(vista.descrita[0], "Premium · em breve");
      assert.equal(vista.onde, "aqui");
      assert.match(await page.evaluate(() => $("preparar-erro").textContent), /Premium · em breve/);
      assert.deepEqual(erros, []);
      await page.close();
    }

    // 7. A frota responde: entra como dono, sem a tela «Entrar no servidor», e
    //    aplica o nome e a imagem escolhidos.
    for (const viewport of [JANELAS[2]]) {
      const ICONE = [137, 80, 78, 71, 13, 10, 26, 10];
      const PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
      const { page, erros } = await abrir(viewport, COM_DIREITO, {}, {
        escolher_imagem_do_server_para_recortar: { escolheu: true, alca: 1, previa: PNG, largura: 600, altura: 600, animada: false },
        escolher_banner_para_recortar: { escolheu: true, alca: 2, previa: PNG, largura: 1500, altura: 500, animada: false },
        recortar_icone_para_o_novo: ICONE,
        recortar_banner_para_o_novo: PNG,
        hospedar_na_vps_do_seele: "seele://216.238.100.11:9001#dono",
        ler_entrada: { Convite: {} },
        analisar_convite: { alvo: "216.238.100.11:9001", token: "convite-de-dono", para_entrar: null },
        connect: { snapshot: retrato({ server: "Casa" }), veredito: "FirstContactVerified", geracao: 1 },
        snapshot: retrato({ server: "Clube do Vale" }),
      });
      await page.evaluate(() => {
        window.aTelaDeEntrarApareceu = false;
        new MutationObserver(() => {
          if (!$("tela-auth").hidden && $("tela-auth").dataset.modo === "aperto") window.aTelaDeEntrarApareceu = true;
        }).observe($("tela-auth"), { attributes: true, attributeFilter: ["hidden", "data-modo"] });
      });
      await preparar(page);
      await page.click("#preparar-onde-vps");
      await page.fill("#preparar-nome", "Clube do Vale");
      for (const [botao, lado] of [["#preparar-icone-escolher", "Servidor"], ["#preparar-banner-escolher", "Banner"]]) {
        await page.click(botao);
        await page.waitForFunction(() => !$("recorte").hidden);
        await page.click("#recorte-confirmar");
        await page.waitForFunction((lado) => (lado === "Servidor" ? iconePreparado !== null : bannerPreparado !== null), lado);
      }
      const noSetup = await page.evaluate(() => ({
        icone: !$("preparar-icone-previa").hidden,
        banner: !$("preparar-banner-previa").hidden,
        recortes: chamadas.filter((c) => c.cmd.startsWith("recortar_")).map((c) => [c.cmd, c.args.alca, Object.keys(c.args.recorte).sort().join()]),
      }));
      assert.deepEqual(noSetup.recortes, [
        ["recortar_icone_para_o_novo", 1, "altura,largura,x,y"],
        ["recortar_banner_para_o_novo", 2, "altura,largura,x,y"],
      ], "o setup não recortou a imagem e o banner pelo recorte das Configurações");
      assert.ok(noSetup.icone && noSetup.banner, "o setup não mostra a imagem e o banner recortados");
      await retratar(page, "setup-com-recortes", viewport);
      await page.click("#preparar-confirmar");
      await page.waitForFunction(() => !$("tela-sessao").hidden && chamadas.some((c) => c.cmd === "lembrar_aparencia_do_servidor"), null, { timeout: 5_000 })
        .catch(() => {});
      const depois = await page.evaluate(() => ({
        pedidos: chamadas
          .filter((c) => ["hospedar_na_vps_do_seele", "connect", "renomear_server", "aplicar_icone_do_server", "enviar_icone_animado_do_novo", "enviar_banner_do_novo", "lembrar_aparencia_do_servidor"].includes(c.cmd))
          .map((c) => (c.cmd === "connect" ? { cmd: c.cmd, server: c.args.server, joinSecret: c.args.joinSecret } : c)),
        sessao: !$("tela-sessao").hidden,
        auth: !$("tela-auth").hidden,
        apareceu: window.aTelaDeEntrarApareceu,
      }));
      assert.deepEqual(depois.pedidos, [
        { cmd: "hospedar_na_vps_do_seele", args: { nome: "Clube do Vale", linha: "2", senha: null } },
        { cmd: "connect", server: "216.238.100.11:9001", joinSecret: "convite-de-dono" },
        { cmd: "renomear_server", args: { name: "Clube do Vale" } },
        { cmd: "aplicar_icone_do_server", args: { icone: ICONE } },
        { cmd: "enviar_icone_animado_do_novo", args: { icone: ICONE } },
        { cmd: "enviar_banner_do_novo", args: undefined },
        { cmd: "lembrar_aparencia_do_servidor", args: undefined },
      ], "o nome e a imagem escolhidos não chegaram ao servidor da VPS do SEELE, ou chegaram depois de a lista guardar a aparência");
      assert.equal(depois.apareceu, false, "a entrada parou na tela «Entrar no servidor»");
      assert.equal(depois.auth, false, "a tela «Entrar no servidor» ficou na frente");
      assert.equal(depois.sessao, true, "a sessão não abriu depois de entrar como dono");
      await retratar(page, "entrou-como-dono", viewport);
      assert.deepEqual(erros, []);
      await page.close();
    }

    // 8. «Com senha» na VPS do SEELE, e uma versão que a VPS ainda não
    //    hospeda: a senha é conferida aqui antes de pedir, vai só ao Rust (que
    //    manda à frota o hash), a versão de fora fica apagada e explicada, e a
    //    recusa da frota tem frase.
    const SENHA = "pao-de-queijo-9";
    for (const viewport of JANELAS) {
      const { page, erros } = await abrir(
        viewport,
        { ...COM_DIREITO, linhas_na_vps: ["2"] },
        { hospedar_na_vps_do_seele: "linha_indisponivel" },
        { linhas_para_hospedar: [...LINHAS, { linha: "3", servidor: "3.0", apis: [8], app: null, esta: false, instalada: false, tem_pacote: true, perde_conversas: false }] },
      );
      await preparar(page);
      await page.click("#preparar-onde-vps");
      await page.waitForFunction(() => $("preparar-lista-versoes").children.length === 2);
      const lista = await page.evaluate(() => [...$("preparar-lista-versoes").children].map((li) => ({
        texto: li.querySelector(".server-dispositivo-nome").textContent,
        botao: li.querySelector("button").textContent,
        apagado: li.querySelector("button").disabled,
      })));
      assert.match(lista[0].texto, /roda na VPS do SEELE/);
      assert.equal(lista[0].botao, "Escolhida", "a versão desta janela, que a VPS hospeda, não veio escolhida");
      assert.match(lista[1].texto, /ainda não roda na VPS do SEELE/, `a versão de fora não foi explicada: ${lista[1].texto}`);
      assert.equal(lista[1].apagado, true, "a versão que a VPS não hospeda dá para escolher");
      assert.equal(await page.evaluate(() => $("preparar-versao-aviso").hidden), true, "o aviso de «outra janela» apareceu na VPS");

      await page.fill("#preparar-nome", "Clube do Vale");
      await page.click("#preparar-porta-senha");
      await page.fill("#preparar-senha", SENHA);
      await page.fill("#preparar-senha-de-novo", `${SENHA}x`);
      await page.click("#preparar-confirmar");
      await page.waitForTimeout(200);
      assert.equal(await page.evaluate(() => chamadas.some((c) => c.cmd === "hospedar_na_vps_do_seele")), false,
        "duas senhas diferentes foram à frota");
      await page.fill("#preparar-senha-de-novo", SENHA);
      await retratar(page, "setup-com-senha", viewport);
      await page.click("#preparar-confirmar");
      await page.waitForFunction(() => !$("preparar-erro").hidden);
      const depois = await page.evaluate(() => ({
        pedidos: chamadas.filter((c) => ["criar_servidor", "hospedar", "hospedar_na_vps_do_seele"].includes(c.cmd)),
        erro: $("preparar-erro").textContent,
        rastro: [document.body.innerHTML, JSON.stringify(localStorage), JSON.stringify(sessionStorage)].join(""),
      }));
      assert.deepEqual(depois.pedidos, [{ cmd: "hospedar_na_vps_do_seele", args: { nome: "Clube do Vale", linha: "2", senha: SENHA } }]);
      assert.match(depois.erro, /ainda não roda na VPS do SEELE/, `a recusa da linha ficou sem frase: ${depois.erro}`);
      assert.ok(!depois.rastro.includes(SENHA), "a senha ficou escrita na página ou no armazenamento");
      assert.deepEqual(erros, []);
      await page.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
  console.log("a VPS do SEELE ao hospedar: nasce desabilitada com «Premium · em breve» em cada caso sem direito, o HOSPEDAR de sempre não chama a frota, e com direito ela se acende e pede o servidor à frota, que entra direto como dono e aplica o nome, a imagem e o banner escolhidos; a versão e «Com senha» vão no pedido, em 720×480, 900×600 e 1600×919.");
})().catch((e) => { console.error(e); process.exit(1); });
