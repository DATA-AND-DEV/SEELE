// **O palco enquanto a imagem não chegou** (prova das janelas no Mac,
// 21/12/2026, achados A e C).
//
// Bancada SINTÉTICA, no molde de `palco-na-troca-de-vista.cjs`: o HTML e os
// scripts reais da casca do desktop, a ponte do Tauri como duble que anota e
// responde, e os eventos no envelope carimbado. O `VideoDecoder` é um duble
// que devolve um `VideoFrame` de verdade por quadro.
//
// # Os defeitos
//
// - Quem tinha apertado «Ver Lia» recusava a tela nova da Lia depois de
//   «Trocar tela» (outra transmissão, outro número), e o palco dizia «Ninguém
//   está compartilhando a tela» até um clique a mais.
// - Com a Lia compartilhando e a imagem ainda a caminho, o palco dizia a mesma
//   frase falsa.
// - Uma fonte que não manda quadro (a janela minimizada, ou na lateral do Stage
//   Manager) deixava a prévia preta e muda, dos dois lados.
//
// # Os casos
//
// 1. Troca de tela com a escolha feita, o retrato antes da abertura nova: a
//    nova abre sozinha, sem recusa e sem frase falsa.
// 2. A mesma troca com a abertura antes do retrato: a nova é pedida de volta e
//    abre sozinha.
// 3. A Lia compartilhando e nada aberto: o palco diz quem e que a imagem ainda
//    não chegou; depois de «Parar de ver», diz só quem; com duas pessoas e
//    nenhuma escolhida, diz quantas.
// 4. Aberta e sem quadro: depois de 5 s, a frase de quem assiste; o quadro que
//    chega apaga a frase e a imagem aparece.
// 5. A própria transmissão sem quadro: depois de 5 s, a frase de quem
//    compartilha (a do Mac); o quadro que chega apaga a frase.
// 6. A escolhida acaba sem sucessora: a escolha volta a ser de ninguém, e a
//    transmissão de outra pessoa abre sem recusa.
// 7. A Lia troca de tela enquanto o Rafa compartilha (B4 do parecer de 21/12):
//    a escolha segue a Lia, e não pula para o Rafa, mesmo com ele primeiro na
//    lista.
// 8. A própria transmissão sem quadro fora do Mac: a frase sem o Stage Manager.
// 9. Trinta quadros em 1 s não pedem retrato nenhum além do relógio da sessão
//    (era um por quadro, e o SEELE ficava lento), para quem assiste e para quem
//    compartilha; abrir, trocar e fechar a tela continuam redesenhando na hora.
//
// Rodar:  node apps/seele-app/bancada/palco-sem-imagem.cjs [--webkit]

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

const sessao = (id, nome) => ({
  carimbo: { sessao: id, geracao: 1 }, endereco: `${nome.toLowerCase()}.exemplo:8383`, nome,
  na_vista: id === 1, foco_de_voz: id === 1, na_sala_de_voz: id === 1 ? "Sala principal" : null,
  onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
});

const transmissao = (tela, de = 2) => ({ tela, de, e_minha: false, espectadores: 2, parada: null, assistida: true });
const assistida = (tela, de = 2) => ({ tela, de, e_minha: false, espectadores: 2, parada: null, pedido: null });

const ESPERANDO_LIA = "Lia está compartilhando a tela. A imagem ainda não chegou.";
const SEM_VER_LIA = "Lia está compartilhando a tela.";
const DUAS = "2 pessoas estão compartilhando a tela.";
const MINHA_NO_MAC =
  "A imagem ainda não apareceu. Se a janela estiver minimizada ou na lateral do Stage Manager, " +
  "traga a janela para a frente ou escolha outra.";
const MINHA_FORA_DO_MAC = "A imagem ainda não apareceu. Se a janela estiver minimizada, abra a janela de novo ou escolha outra.";
const NINGUEM = "Ninguém está compartilhando a tela";

(async () => {
  const motor = process.argv.includes("--webkit") ? "webkit" : "chromium";
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await (motor === "webkit" ? webkit() : chromium()).launch({ headless: true });
  const falhas = [];
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    if (process.argv.includes("--depurar")) page.on("console", (m) => console.log(`[página] ${m.type()}: ${m.text()}`));
    const base = retrato({ server: "A", tela: assistida(5), transmissoes: [transmissao(5)] });
    await page.addInitScript((tabelaInicial) => {
      window.recebidos = [];
      window.ouvintes = new Map();
      const tabela = { ...tabelaInicial };
      window.tabela = tabela;
      window.geracoes = { 1: 1, 3: 1 };
      window.retratosDaPonte = { 1: tabelaInicial.__a, 3: tabelaInicial.__c };
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            recebidos.push({ cmd, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
            if (cmd === "ver_sessao") {
              tabela.sessoes = tabela.sessoes.map((s) => ({
                ...s, na_vista: s.carimbo.sessao === args.sessao,
                carimbo: { sessao: s.carimbo.sessao, geracao: geracoes[s.carimbo.sessao] },
              }));
              tabela.snapshot = structuredClone(retratosDaPonte[args.sessao]);
              window.vistaVez = (window.vistaVez ?? 100) + 1;
              return {
                carimbo: { sessao: args.sessao, geracao: geracoes[args.sessao] },
                geracao: vistaVez, snapshot: structuredClone(retratosDaPonte[args.sessao]), veredito: "Known",
              };
            }
            if (cmd === "snapshot") {
              const s = args?.carimbo?.sessao;
              return structuredClone(s ? retratosDaPonte[s] : tabela.snapshot);
            }
            // O servidor: quem largou e pede de novo ganha uma leitura nova, e a
            // FFI solta o `ScreenOpened` dela.
            if (cmd === "assistir") {
              const s = args?.carimbo?.sessao ?? 1;
              if (!args.quero) window.largou = args.tela;
              else if (window.largou === args.tela) {
                window.largou = null;
                setTimeout(() => emitirDaSessao(s, { ScreenOpened: { screen: args.tela, width: 1280, height: 720 } }), 10);
              }
              return null;
            }
            return structuredClone(tabela[cmd] ?? null);
          },
        },
        event: {
          listen: async (nome, fn) => {
            if (!ouvintes.has(nome)) ouvintes.set(nome, []);
            ouvintes.get(nome).push(fn);
            return () => {};
          },
        },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
      window.emitirDaSessao = (s, evento) => {
        for (const fn of ouvintes.get("seele://event") ?? []) {
          fn({ event: "seele://event", id: 0, payload: { sessao: s, geracao: geracoes[s], vista: true, evento } });
        }
      };
      window.quadroChave = btoa(String.fromCharCode(0, 0, 0, 1, 0x67, 0x64, 0x00, 0x1f, 0xac, 0, 0, 0, 1, 0x65, 0x88));
      window.decodificados = 0;
      window.VideoDecoder = class {
        static async isConfigSupported(config) { return { supported: true, config }; }
        constructor({ output }) { this.output = output; this.state = "unconfigured"; }
        configure() { this.state = "configured"; }
        decode() {
          decodificados += 1;
          const tela = new OffscreenCanvas(64, 36);
          tela.getContext("2d").fillRect(0, 0, 64, 36);
          this.output(new VideoFrame(tela, { timestamp: decodificados }));
        }
        close() { this.state = "closed"; }
      };
      window.EncodedVideoChunk = class { constructor(c) { Object.assign(this, c); } };
    }, {
      ...respostas({ microfones: [], saidas: [], meu_servidor: null }),
      snapshot: base,
      sessoes: [sessao(1, "A"), sessao(3, "C")],
      __a: base,
      __c: retrato({ server: "C", voice_rooms: [{ ...retrato().voice_rooms[0], occupied_by_us: false }] }),
    });
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.waitForTimeout(300);

    const oQueSeVe = () => page.evaluate(() => {
      const visivel = (no) => {
        if (!no) return false;
        if (!no.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return false;
        const caixa = no.getBoundingClientRect();
        return caixa.width > 0 && caixa.height > 0;
      };
      return {
        canvas: visivel($("palco-imagem")),
        telaEmCurso,
        telaQuerida: telaQuerida === undefined ? "ninguém escolheu" : telaQuerida,
        quem: $("palco-quem").textContent.trim(),
        falha: visivel($("palco-falha")) ? $("palco-falha").textContent.trim() : null,
      };
    });
    const redesenhar = async () => {
      await page.evaluate(async () => { await atualizar(); await atualizarChamada(); });
      await page.waitForTimeout(80);
    };
    const comRetrato = async (mudar) => {
      await page.evaluate((corpo) => {
        // eslint-disable-next-line no-new-func
        new Function("r", corpo)(retratosDaPonte[1]);
        tabela.snapshot = structuredClone(retratosDaPonte[1]);
      }, mudar);
      await redesenhar();
    };
    const emitir = async (evento) => {
      await page.evaluate((e) => emitirDaSessao(1, e), evento);
      await page.waitForTimeout(80);
    };
    const abrir = (tela) => emitir({ ScreenOpened: { screen: tela, width: 1280, height: 720 } });
    const chave = async (tela) => {
      await page.evaluate((t) => emitirDaSessao(1, { ScreenFrame: { screen: t, key: true, data: quadroChave } }), tela);
      await page.waitForTimeout(80);
      await redesenhar();
    };
    const comandosDesde = (i) => page.evaluate((de) =>
      recebidos.slice(de).filter((r) => r.cmd === "assistir").map((r) => [r.args?.tela, r.args?.quero]), i);
    const marco = () => page.evaluate(() => recebidos.length);
    const caso = async (nome, corpo) => {
      try {
        await corpo();
        console.log(`ok — ${motor} — ${nome}`);
      } catch (falha) {
        falhas.push(nome);
        console.log(`FALHOU — ${motor} — ${nome}\n  ${falha.message.split("\n").join("\n  ")}`);
      }
    };

    // A vista em A, na chamada, vendo a tela 5 da Lia, escolhida com o clique.
    await page.evaluate(async () => {
      for (const t of document.querySelectorAll("section.tela")) t.hidden = true;
      $("tela-sessao").hidden = false;
      await recarregarSessoes();
      await verSessao(1);
      await atualizar();
      if ($("vista-chamada").hidden) await abrirChamada();
      else await atualizarChamada();
    });
    await page.waitForTimeout(150);
    // «Ver Lia» apertado: a escolha passa a ser o número da tela.
    await page.evaluate(() => { telaQuerida = 5; });
    await abrir(5);
    await chave(5);
    const inicio = await oQueSeVe();
    assert.equal(inicio.canvas, true, `a bancada não começou vendo a tela 5: ${JSON.stringify(inicio)}`);
    assert.equal(inicio.telaQuerida, 5, `a bancada não começou com a escolha feita: ${JSON.stringify(inicio)}`);

    await caso("1. troca de tela com a escolha feita (o retrato antes): a nova abre sozinha", async () => {
      const i = await marco();
      await emitir({ ScreenClosed: { screen: 5 } });
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 6, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];");
      const meio = await oQueSeVe();
      assert.notEqual(meio.quem, NINGUEM, `a Lia compartilhando e o palco diz que ninguém: ${JSON.stringify(meio)}`);
      assert.equal(meio.quem, ESPERANDO_LIA, `o palco não diz que a imagem da Lia está a caminho: ${JSON.stringify(meio)}`);
      await abrir(6);
      await chave(6);
      await comRetrato("r.tela = { tela: 6, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null };");
      const fim = await oQueSeVe();
      assert.equal(fim.canvas, true, `a tela nova da Lia não abriu sozinha: ${JSON.stringify(fim)}`);
      assert.equal(fim.telaEmCurso, 6, `o palco não está na tela 6: ${JSON.stringify(fim)}`);
      const recusas = (await comandosDesde(i)).filter(([tela, quero]) => tela === 6 && quero === false);
      assert.deepEqual(recusas, [], `a tela nova da Lia foi recusada: ${JSON.stringify(await comandosDesde(i))}`);
    });

    await caso("2. a mesma troca com a abertura antes do retrato: a nova é pedida de volta e abre sozinha", async () => {
      await emitir({ ScreenClosed: { screen: 6 } });
      await abrir(7);
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 7, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];");
      await page.waitForTimeout(150);
      await chave(7);
      await comRetrato("r.tela = { tela: 7, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null };");
      const fim = await oQueSeVe();
      assert.equal(fim.canvas, true, `a tela nova da Lia não voltou sozinha: ${JSON.stringify(fim)}`);
      assert.equal(fim.telaEmCurso, 7, `o palco não está na tela 7: ${JSON.stringify(fim)}`);
      assert.equal(fim.telaQuerida, 7, `a escolha não seguiu a Lia: ${JSON.stringify(fim)}`);
      // A imagem que chegou desarma o aviso: nada de frase sobre ela depois.
      await page.waitForTimeout(5300);
      assert.equal((await oQueSeVe()).falha, null, `a frase saiu por cima da imagem: ${JSON.stringify(await oQueSeVe())}`);
    });

    await caso("3. a Lia compartilhando e nada aberto: quem, e que a imagem não chegou; NÃO VER; duas pessoas", async () => {
      await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; });
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 8, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: false }];");
      assert.equal((await oQueSeVe()).quem, ESPERANDO_LIA, `sem escolha: ${JSON.stringify(await oQueSeVe())}`);
      await page.evaluate(() => { telaQuerida = null; });
      await redesenhar();
      assert.equal((await oQueSeVe()).quem, SEM_VER_LIA, `com NÃO VER: ${JSON.stringify(await oQueSeVe())}`);
      await page.evaluate(() => { telaQuerida = undefined; });
      await comRetrato("r.transmissoes = [{ tela: 8, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: false }, { tela: 9, de: 3, e_minha: false, espectadores: 2, parada: null, assistida: false }];");
      assert.equal((await oQueSeVe()).quem, DUAS, `duas, sem escolha: ${JSON.stringify(await oQueSeVe())}`);
      await comRetrato("r.transmissoes = [];");
      assert.equal((await oQueSeVe()).quem, NINGUEM, `sem transmissão a frase de sempre sumiu: ${JSON.stringify(await oQueSeVe())}`);
    });

    await caso("4. aberta e sem quadro: a frase de quem assiste em 5 s, e o quadro a apaga", async () => {
      await comRetrato("r.tela = { tela: 10, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null }; r.transmissoes = [{ tela: 10, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];");
      await abrir(10);
      await page.waitForTimeout(2000);
      assert.equal((await oQueSeVe()).falha, null, `a frase saiu antes de 5 s: ${JSON.stringify(await oQueSeVe())}`);
      await page.waitForTimeout(3600);
      assert.equal((await oQueSeVe()).falha, ESPERANDO_LIA, `sem quadro em 5 s, nenhuma frase: ${JSON.stringify(await oQueSeVe())}`);
      await chave(10);
      const fim = await oQueSeVe();
      assert.equal(fim.falha, null, `o quadro chegou e a frase ficou: ${JSON.stringify(fim)}`);
      assert.equal(fim.canvas, true, `o quadro chegou e a imagem não apareceu: ${JSON.stringify(fim)}`);
    });

    await caso("5. a própria tela sem quadro: a frase de quem compartilha (Mac) em 5 s, e o quadro a apaga", async () => {
      await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; });
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 11, de: 1, e_minha: true, espectadores: 1, parada: null, assistida: false }]; r.minha_transmissao = { tela: 11, de: 1, e_minha: true, espectadores: 1, parada: null, pedido: null };");
      await abrir(11);
      await redesenhar();
      await page.waitForTimeout(5600);
      assert.equal((await oQueSeVe()).falha, MINHA_NO_MAC, `a prévia sem quadro ficou muda: ${JSON.stringify(await oQueSeVe())}`);
      await chave(11);
      assert.equal((await oQueSeVe()).falha, null, `o quadro chegou e a frase ficou: ${JSON.stringify(await oQueSeVe())}`);
    });

    await caso("6. a escolhida acaba sem sucessora: a escolha volta a ser de ninguém, e a do Rafa abre sozinha", async () => {
      await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; });
      await comRetrato("r.minha_transmissao = null; r.tela = { tela: 12, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null }; r.transmissoes = [{ tela: 12, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];");
      await page.evaluate(() => { telaQuerida = 12; });
      await abrir(12);
      await chave(12);
      // A Lia para; o Rafa começa, e o servidor liga todo mundo na única.
      await emitir({ ScreenClosed: { screen: 12 } });
      await comRetrato("r.tela = null; r.transmissoes = [];");
      await comRetrato("r.transmissoes = [{ tela: 13, de: 3, e_minha: false, espectadores: 2, parada: null, assistida: true }];");
      const i = await marco();
      await abrir(13);
      await chave(13);
      const fim = await oQueSeVe();
      assert.deepEqual(await comandosDesde(i), [], `a tela do Rafa foi recusada: ${JSON.stringify(await comandosDesde(i))}`);
      assert.equal(fim.canvas, true, `a tela do Rafa não abriu sozinha: ${JSON.stringify(fim)}`);
      assert.equal(fim.telaEmCurso, 13, `o palco não está na tela do Rafa: ${JSON.stringify(fim)}`);
    });

    await caso("7. a Lia troca de tela enquanto o Rafa compartilha: a escolha segue a Lia, não o Rafa", async () => {
      await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; });
      // O Rafa primeiro na lista: uma sucessora «de qualquer pessoa» pegaria a dele.
      await comRetrato("r.tela = { tela: 14, de: 2, e_minha: false, espectadores: 3, parada: null, pedido: null }; r.transmissoes = [{ tela: 15, de: 3, e_minha: false, espectadores: 3, parada: null, assistida: false }, { tela: 14, de: 2, e_minha: false, espectadores: 3, parada: null, assistida: true }];");
      await page.evaluate(() => { telaQuerida = 14; });
      await abrir(14);
      await chave(14);
      const i = await marco();
      await emitir({ ScreenClosed: { screen: 14 } });
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 15, de: 3, e_minha: false, espectadores: 3, parada: null, assistida: false }, { tela: 16, de: 2, e_minha: false, espectadores: 3, parada: null, assistida: true }];");
      const meio = await oQueSeVe();
      assert.equal(meio.telaQuerida, 16, `a escolha não seguiu a Lia: ${JSON.stringify(meio)}`);
      assert.equal(meio.quem, ESPERANDO_LIA, `o palco não diz que a imagem da Lia está a caminho: ${JSON.stringify(meio)}`);
      await abrir(16);
      await chave(16);
      await comRetrato("r.tela = { tela: 16, de: 2, e_minha: false, espectadores: 3, parada: null, pedido: null };");
      const fim = await oQueSeVe();
      assert.equal(fim.canvas, true, `a tela nova da Lia não abriu sozinha: ${JSON.stringify(fim)}`);
      assert.equal(fim.telaEmCurso, 16, `o palco não está na tela nova da Lia: ${JSON.stringify(fim)}`);
      const doRafa = (await comandosDesde(i)).filter(([tela, quero]) => tela === 15 && quero === true);
      assert.deepEqual(doRafa, [], `a escolha pulou para o Rafa: ${JSON.stringify(await comandosDesde(i))}`);
    });

    await caso("8. a própria tela sem quadro fora do Mac: a frase sem o Stage Manager", async () => {
      await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; $("barra-janela").dataset.plataforma = "windows"; });
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 17, de: 1, e_minha: true, espectadores: 1, parada: null, assistida: false }]; r.minha_transmissao = { tela: 17, de: 1, e_minha: true, espectadores: 1, parada: null, pedido: null };");
      await abrir(17);
      await redesenhar();
      await page.waitForTimeout(5600);
      assert.equal((await oQueSeVe()).falha, MINHA_FORA_DO_MAC, `fora do Mac, a frase errada: ${JSON.stringify(await oQueSeVe())}`);
      await chave(17);
      assert.equal((await oQueSeVe()).falha, null, `o quadro chegou e a frase ficou: ${JSON.stringify(await oQueSeVe())}`);
    });

    await caso("9. assistir ou compartilhar não redesenha a sessão a cada imagem; abrir, trocar e fechar a tela redesenham", async () => {
      await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; });
      await comRetrato("r.minha_transmissao = null; r.tela = { tela: 18, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null }; r.transmissoes = [{ tela: 18, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];");
      await abrir(18);
      await chave(18);
      // Os retratos pedidos em 1 s, sem e com 30 quadros nesse segundo.
      const retratosEmUmSegundo = (quadros) => page.evaluate(async (quadros) => {
        const de = recebidos.length;
        for (let i = 0; i < 30; i += 1) {
          if (quadros) emitirDaSessao(1, { ScreenFrame: { screen: 18, key: true, data: quadroChave } });
          await new Promise((ok) => setTimeout(ok, 33));
        }
        return recebidos.slice(de).filter((c) => c.cmd === "snapshot").length;
      }, quadros);
      const semQuadros = await retratosEmUmSegundo(false);
      const conferirOsQuadros = async (quem) => {
        const antes = await page.evaluate(() => decodificados);
        const comQuadros = await retratosEmUmSegundo(true);
        assert.ok(comQuadros <= semQuadros + 2, `${quem}, 30 quadros pediram ${comQuadros} retratos em 1 s, e sem quadro são ${semQuadros}`);
        assert.ok((await page.evaluate(() => decodificados)) - antes >= 25, `${quem}, os quadros deixaram de chegar ao palco`);
      };
      await conferirOsQuadros("assistindo");
      // Quem compartilha também recebe um quadro por imagem: o espelho da
      // própria tela chega à janela pelo mesmo evento.
      await comRetrato("r.tela = null; r.transmissoes = [{ tela: 18, de: 1, e_minha: true, espectadores: 1, parada: null, assistida: false }]; r.minha_transmissao = { tela: 18, de: 1, e_minha: true, espectadores: 1, parada: null, pedido: null };");
      await abrir(18);
      await chave(18);
      await conferirOsQuadros("compartilhando");
      const pedeRedesenho = (evento) => page.evaluate(async (e) => {
        while (quadroDaAtualizacao) await new Promise((ok) => setTimeout(ok, 5));
        emitirDaSessao(1, e);
        return quadroDaAtualizacao !== 0;
      }, evento);
      assert.equal(await pedeRedesenho({ ScreenFrame: { screen: 18, key: true, data: await page.evaluate(() => quadroChave) } }), false, "um quadro pediu o redesenho da sessão");
      for (const evento of ["ScreenChanged", { ScreenOpened: { screen: 19, width: 1280, height: 720 } }, { ScreenClosed: { screen: 19 } }]) {
        assert.equal(await pedeRedesenho(evento), true, `${JSON.stringify(evento)} deixou de redesenhar a sessão`);
      }
    });

    await caso("10. o motivo que o núcleo sabe vira a frase, some com a imagem e não passa para outra tela", async () => {
      const frases = { NadaChegou: /nenhuma imagem chegou até aqui/, SemChave: /a chave do grupo ainda não está neste aparelho/, NaoAbre: /Peça para Lia atualizar o SEELE/ };
      let tela = 30;
      for (const [motivo, frase] of Object.entries(frases)) {
        tela += 1;
        await page.evaluate(() => { fecharImagemDaTela(); telaQuerida = undefined; });
        await comRetrato(`r.minha_transmissao = null; r.tela = null; r.transmissoes = [{ tela: ${tela}, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];`);
        await abrir(tela);
        await emitir({ ScreenWithoutPicture: { screen: tela + 100, reason: motivo } });
        assert.equal((await oQueSeVe()).falha, null, `o motivo de outra tela entrou nesta: ${JSON.stringify(await oQueSeVe())}`);
        await emitir({ ScreenWithoutPicture: { screen: tela, reason: motivo } });
        await redesenhar();
        const dito = await oQueSeVe();
        assert.match(String(dito.falha), frase, `${motivo} não virou frase: ${JSON.stringify(dito)}`);
        assert.equal(dito.quem, dito.falha, `o palco diz duas coisas: ${JSON.stringify(dito)}`);
        await chave(tela);
        assert.equal((await oQueSeVe()).falha, null, `a imagem chegou e a frase ficou: ${JSON.stringify(await oQueSeVe())}`);
      }
    });

    assert.deepEqual(erros, [], `erros na página: ${erros.join(" | ")}`);
  } finally {
    await browser.close();
    server.close();
  }
  if (falhas.length) {
    console.error(`palco sem imagem (${motor}): ${falhas.length} caso(s) falharam: ${falhas.join("; ")}`);
    process.exit(1);
  }
  console.log(`palco sem imagem (${motor}): a escolha segue a pessoa na troca de tela (nas duas ordens); o palco diz quem compartilha e que a imagem não chegou, sem «ninguém»; a imagem que não vem tem frase em 5 s dos dois lados, e o quadro a apaga; assistir ou compartilhar não redesenha a sessão a cada imagem.`);
})().catch((e) => { console.error(e); process.exit(1); });
