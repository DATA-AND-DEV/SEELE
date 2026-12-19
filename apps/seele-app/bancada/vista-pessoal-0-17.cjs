// **A vista da ligação pessoal e a entrada com SEU CÓDIGO e AMIGOS** (0.17),
// medidas no DOM RENDERIZADO, em Chromium ou WebKit.
//
// # O que é simulado, e o que é o produto
//
// SIMULADO: a ponte (na parte 1, a `ponte-web.js` de verdade com duas sessões
// de mentira postas pela costura `sessaoDaPonte.atual = …`; na parte 2, um
// `window.__TAURI__` com respostas combinadas), as sessões, o retrato da sala
// e os eventos. Nenhum áudio, nenhuma rede, nenhum Rust.
// REAL: o `index.html`, todo o CSS e todo o JS de `ui/` — o que se mede é o
// layout que o produto desenha.
//
// # O que ela prova (parte 1, a casca larga, 1920×1080)
//
// 1. Duas sessões: um servidor e uma ligação pessoal (`ligacao` != null).
// 2. Na vista pessoal ficam VISÍVEIS, dentro da janela e com caixa > 0: a grade
//    de participantes, o palco da tela, o microfone, AJUSTES e SAIR DA SALA; e a
//    trilha das sessões. Ficam FORA: criar sala, canais de texto e a conversa.
// 3. Trocar para o servidor mostra a vista normal; voltar mostra a pessoal.
// 4. A troca de vista NÃO chama foco_de_voz, focar_voz, disconnect, sair da
//    sala nem encerrar sessão; e nenhum controle aparece duplicado.
//
// Parte 2 (Tauri simulado): a entrada mostra SEU CÓDIGO com COPIAR, a frase
// honesta da sala e a lista de AMIGOS com LIGAR, tudo visível na janela.
//
// Rodar:  node apps/seele-app/bancada/vista-pessoal-0-17.cjs [--navegador=webkit]
//         SEELE_CAPTURAS=<pasta> muda onde as capturas vão.

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { servir, respostas, retrato, isolarEncontro } = require("./telas.cjs");
const pw = require("./playwright.cjs");

const navegador = (process.argv.find((a) => a.startsWith("--navegador="))?.slice(12)) || "chromium";
const motor = navegador === "webkit" ? pw.webkit() : pw.chromium();
const capturas = process.argv.find((a) => a.startsWith("--capturas="))?.slice(11) ?? process.env.SEELE_CAPTURAS ??path.join(require("node:os").tmpdir(), "seele-capturas-vista-pessoal");
fs.mkdirSync(capturas, { recursive: true });
const janela = (process.argv.find((a) => a.startsWith("--janela="))?.slice(9) ?? "1920x1080").split("x").map(Number);
const VIEWPORT = { width: janela[0], height: janela[1] };
const tam = `${VIEWPORT.width}x${VIEWPORT.height}`;

/** Corre no navegador: visível = sem `hidden`/display/visibility, caixa > 0, dentro da janela. */
const MEDIDOR = `
  window.__medir = (seletor) => {
    const achados = [...document.querySelectorAll(seletor)];
    return achados.map((el) => {
      let visivel = true;
      for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
        const e = getComputedStyle(n);
        if (n.hidden || e.display === "none" || e.visibility === "hidden") { visivel = false; break; }
      }
      const r = el.getBoundingClientRect();
      const dentro = r.width > 0 && r.height > 0 && r.right > 0 && r.bottom > 0 &&
        r.left < innerWidth && r.top < innerHeight;
      return visivel && dentro;
    });
  };
  window.__visivel = (seletor) => window.__medir(seletor).some(Boolean);
`;

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${server.address().port}/`;
  const browser = await motor.launch({ headless: true });
  const erros = [];
  try {
    // ------------------------------------------------ parte 1: a ponte web
    const page = await browser.newPage({ viewport: VIEWPORT });
    page.on("pageerror", (e) => erros.push(e.message));
    await isolarEncontro(page.context(), new URL(url).origin, erros);
    await page.addInitScript(() => {
      try { localStorage.setItem("seele.casca", "larga"); } catch {}
    });
    await page.goto(url);
    await page.waitForTimeout(500);
    await page.evaluate(MEDIDOR);

    await page.evaluate(async (base) => {
      window.anotado = [];
      const falsa = (nome, extra, outros) => {
        const sala = {
          ...base,
          server: nome,
          voice_rooms: [{
            id: 1, name: extra.sala, limit: 8, password_required: false, occupied_by_us: true, channel: 1,
            people: [
              { id: 1, nickname: "Alex", speaking: false, muted: false, total_isolation: false, signal: 92, sync_band: "Nominal", is_self: true },
              ...outros,
            ],
            sync: null,
          }],
        };
        const s = {
          alvo: { endereco: extra.endereco, impressao: nome },
          acabou: false,
          ligacao: extra.ligacao ?? null,
          retrato: () => ({ sala, contados: {}, telemetria: { rtt_ms: 10, jitter_ms: 1, loss_fraction: 0, signal: 90, sync_band: "Nominal" } }),
          enlace: () => "Online",
          atender: (comando, args) => {
            anotado.push({ sessao: nome, comando, args });
            if (comando === "leave_voice_room" && !window.falharSaida) sala.voice_rooms[0].occupied_by_us = false;
            if (comando === "leave_voice_room" && window.falharSaida) return { erro: "SaidaRecusada" };
            if (comando === "enter_voice_room" && window.falharEntrada) return { erro: "SalaCheia" };
            if (comando === "enter_voice_room") sala.voice_rooms[0].occupied_by_us = true;
            // Sem áudio de verdade na bancada: a ponte confere a voz e a fecha.
            if (comando === "sala_da_voz") return { resposta: { sala: null, voz: 0 } };
            if (comando === "messages") return { resposta: [] };
            return { resposta: null };
          },
          encerrar: async () => { s.acabou = true; anotado.push({ sessao: nome, comando: "encerrar" }); },
        };
        s.snapshot = () => retratoDaSessao(s);
        return s;
      };
      const pessoa = (id, nickname) => ({ id, nickname, speaking: false, muted: false, total_isolation: false, signal: 80, sync_band: "Nominal", is_self: false });
      sessaoDaPonte.atual = falsa("Casa do Lago", { sala: "Sala principal", endereco: "casa.exemplo:8383" }, [pessoa(2, "Lia")]);
      const ligacao = falsa("Ana", { sala: "Ligação", endereco: "@K9P2-CSM7-NBFR-AYQ3", ligacao: "K9P2-CSM7-NBFR-AYQ3" }, [pessoa(2, "Ana")]);
      sessaoDaPonte.atual = ligacao;
      window.fabricar = { falsa, pessoa, ligacao };
      // Registra o que passa pela ponte, ao lado do que as sessões recebem.
      window.passou = [];
      // `invoke` é o global do produto (base.js): é por ele que passa todo clique da tela.
      const original = window.invoke;
      window.invoke = async (comando, args) => {
        passou.push(comando);
        if (comando === "snapshot" && window.__atrasar) await new Promise((r) => setTimeout(r, 900));
        // Os perfis oficiais da sala (passo 2c): a lista e as imagens, quando
        // a bancada as pôs. Sem elas, o caminho de sempre.
        if (comando === "perfis" && window.__perfisDaSala) return window.__perfisDaSala;
        if (comando === "imagem_do_perfil" && window.__imagensDaSala?.[args?.hash]) return window.__imagensDaSala[args.hash];
        return original(comando, args);
      };
      const entrada = await invoke("ver_sessao", { sessao: 2 });
      for (const t of document.querySelectorAll("section.tela")) t.hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(entrada.snapshot);
      await recarregarSessoes();
    }, retrato());
    await page.waitForTimeout(600);

    const medir = (seletor) => page.evaluate((s) => window.__medir(s), seletor);
    const comandosDesde0 = () => page.evaluate(() => passou.slice());
    const visivel = (seletor) => page.evaluate((s) => window.__visivel(s), seletor);

    // 2. A vista pessoal.
    const lista = await page.evaluate(() => sessoesNaTela.map((s) => [s.carimbo.sessao, s.nome, s.na_vista, s.ligacao]));
    assert.deepEqual(lista, [[1, "Casa do Lago", false, null], [2, "Ana", true, "K9P2-CSM7-NBFR-AYQ3"]],
      `a ponte não lista o servidor e a ligação: ${JSON.stringify(lista)}`);
    assert.equal(await page.evaluate(() => $("tela-sessao").dataset.vista), "ligacao", "a vista não é a pessoal");

    const DA_CHAMADA = {
      "a grade de participantes": "#chamada-grade",
      // O palco só existe com uma tela na sala desde a 0.19 (pedido do dono,
      // `desenharPalco`): sem ninguém compartilhando, quem mostra a tela é o
      // COMPARTILHAR da barra de baixo. O palco vazio é medido abaixo.
      "COMPARTILHAR (na barra)": "#operador-vista",
      "o microfone": "#botao-mudo",
      "Ajustes (dispositivos)": "#botao-server-sessao",
      "Sair da chamada": "#operador-sair",
      "a trilha das sessões": "#trilha-sessoes",
      "a faixa da ligação pessoal": "#sessao-ligacao",
    };
    const FORA = {
      "criar sala de voz": "#nova-voice_room",
      "os canais de texto": "#lista-linhas",
      "o cabeçalho dos canais": ".canais-cabeca-linhas",
      "a conversa": "#vista-conversa",
    };
    for (const [quem, seletor] of Object.entries(DA_CHAMADA)) {
      assert.ok(await visivel(seletor), `na vista pessoal ${quem} (${seletor}) não está visível dentro da janela`);
    }
    for (const [quem, seletor] of Object.entries(FORA)) {
      assert.ok(!(await visivel(seletor)), `na vista pessoal ${quem} (${seletor}) ainda aparece`);
    }
    // **A ligação ocupa a janela, e não uma coluna de 316 px.** A casca larga
    // do 0.19 deixava cinco colunas em `.paineis` e a chamada inteira caía na
    // segunda, com o resto vazio: o cabeçalho do servidor vazava para a borda
    // direita, havia dois CHAT e a pílula da barra cortava o aviso de voz.
    if (VIEWPORT.width > 700) {
      const m = await page.evaluate(() => {
        const r = (s) => { const b = document.querySelector(s).getBoundingClientRect(); return { x: b.left, d: b.right, y: b.top, b: b.bottom, w: b.width }; };
        const linha = r(".painel-linha"), barra = r(".operador"), aviso = r("#voz-estado"), desligar = r("#ligacao-desligar");
        const botoes = [...document.querySelectorAll(".operador button")].filter((x) => x.getBoundingClientRect().width > 0)
          .map((x) => ({ id: x.id, ...(({ left, right, top }) => ({ left, right, top }))(x.getBoundingClientRect()) }));
        return { linha, barra, aviso, desligar, botoes, largura: innerWidth, altura: innerHeight,
          raio: parseFloat(getComputedStyle(document.querySelector(".operador")).borderTopLeftRadius) };
      });
      assert.ok(m.linha.w > m.largura * 0.75, `o centro da ligação tem ${m.linha.w}px numa janela de ${m.largura}px`);
      assert.ok(m.barra.w > m.largura * 0.75, `a barra da ligação tem ${m.barra.w}px numa janela de ${m.largura}px`);
      assert.ok(m.barra.b <= m.altura + 0.5 && m.barra.d <= m.largura + 0.5, `a barra sai da janela: ${JSON.stringify(m.barra)}`);
      assert.ok(m.linha.b <= m.barra.y + 0.5, `o centro passa por baixo da barra: ${JSON.stringify([m.linha, m.barra])}`);
      // As pontas redondas não comem o aviso: ele fica dentro da parte reta.
      assert.ok(m.raio <= 32, `a barra de várias fileiras tem raio de pílula (${m.raio}px) e corta o aviso de voz`);
      assert.ok(m.aviso.x >= m.barra.x && m.aviso.d <= m.barra.d, `o aviso de voz sai da barra: ${JSON.stringify([m.aviso, m.barra])}`);
      // O DESLIGAR fecha a fileira: nada à direita dele na mesma linha.
      const depois = m.botoes.filter((x) => x.id !== "ligacao-desligar" && Math.abs(x.top - m.desligar.y) < 30 && x.left >= m.desligar.d - 0.5);
      assert.deepEqual(depois.map((x) => x.id), [], "há controle depois do DESLIGAR na barra");
      assert.ok(!(await visivel(".canais-servidor")), "o cabeçalho do servidor aparece solto na ligação pessoal");
      assert.ok(!(await visivel("#chamada-chat")), "há dois CHAT na ligação pessoal (o da barra de cima é o do servidor)");
    }

    // Sem transmissão na ligação, sem a moldura do palco (0.19): uma caixa
    // preta numa ligação em que ninguém compartilha parecia tela travada.
    assert.equal(await page.evaluate(() => $("palco-quem").textContent.trim()), "Ninguém está compartilhando a tela",
      "a bancada mede o palco vazio, e a ligação tem transmissão");
    assert.ok(!(await visivel("#palco")), "na vista pessoal sem transmissão o palco vazio aparece");
    for (const [quem, seletor] of Object.entries({
      "o roster do servidor": "#lista-roster", "o painel de pessoas": ".painel-pessoas",
      "a lista de salas de voz": "#lista-voice_rooms", "a coluna de salas": ".canais-rolagem",
    })) assert.ok(!(await visivel(seletor)), `na vista pessoal ${quem} (${seletor}) ainda aparece`);
    const textos = await page.evaluate(() => {
      const achados = [];
      const andar = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let n = andar.nextNode(); n; n = andar.nextNode()) {
        if (!/No servidor|Salas de voz|dois|só entre/i.test(n.textContent)) continue;
        const el = n.parentElement;
        if (!el || el.closest("[hidden]")) continue;
        let oculto = false;
        for (let x = el; x; x = x.parentElement) { const e = getComputedStyle(x); if (e.display === "none" || e.visibility === "hidden") { oculto = true; break; } }
        if (!oculto && el.getBoundingClientRect().width > 0) achados.push(n.textContent.trim().slice(0, 60));
      }
      return achados;
    });
    assert.deepEqual(textos, [], `a vista pessoal escreve texto de servidor ou promessa falsa: ${textos}`);
    const quantasAna = await page.evaluate(() => [...document.querySelectorAll(".chamada-cartao")].filter((c) => c.dataset.pessoa === "Ana" && c.getClientRects().length > 0).length);
    assert.equal(quantasAna, 1, `a participante aparece ${quantasAna} vezes na grade`);
    assert.match(await page.textContent("#sessao-ligacao"), /^Ligação com Ana$/, "o rótulo da ligação não é «Ligação com» e o nome");
    const semRolagemLateral = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1);
    assert.ok(semRolagemLateral, "a vista pessoal rola na horizontal");
    const cartoes = await page.evaluate(() => document.querySelectorAll("#chamada-grade > *").length);
    assert.ok(cartoes >= 2, `a grade não mostra os participantes da ligação: ${cartoes}`);
    assert.equal(await page.evaluate(() => $("trilha-sessoes").children.length), 2, "a trilha não lista as duas sessões");
    await page.screenshot({ path: path.join(capturas, `vista-pessoal-${navegador}-${tam}.png`) });

    // 2c. **A capa no cartão da ligação pessoal** (pedido do dono, 01/12/2026):
    //     o cartão de cada participante, o seu inclusive, veste a capa do
    //     perfil como num servidor. A causa do defeito era o servidor em
    //     memória da sala recusar toda imagem de perfil (`SemPastaDePerfis`;
    //     `Hospedagem::iniciar_sala`, testes em `seele-server`). Aqui, a outra
    //     metade: com o perfil da sala trazendo a capa, a tela a desenha.
    await page.evaluate(() => {
      const imagem = (de, ate) => {
        const tela = document.createElement("canvas");
        tela.width = 640; tela.height = 240;
        const g = tela.getContext("2d");
        const degrade = g.createLinearGradient(0, 0, 640, 240);
        degrade.addColorStop(0, de); degrade.addColorStop(1, ate);
        g.fillStyle = degrade; g.fillRect(0, 0, 640, 240);
        g.fillStyle = "rgba(255,255,255,.25)";
        for (let x = -240; x < 640; x += 48) { g.beginPath(); g.moveTo(x, 240); g.lineTo(x + 240, 0); g.lineTo(x + 264, 0); g.lineTo(x + 24, 240); g.fill(); }
        return tela.toDataURL("image/png");
      };
      const hash = (n) => String(n).repeat(64).slice(0, 64);
      const perfil = (pessoa, nome, n) => ({
        pessoa, revisao: 1, nome_exibido: nome, pronomes: "", status: "", bio: "",
        cor: "#2f8fe0", efeito: "Nenhum", foto: null,
        capa: { hash: hash(n), tipo: "image/png", bytes: 1000 },
      });
      window.__perfisDaSala = [perfil(1, "Alex", 7), perfil(2, "Ana", 8)];
      window.__imagensDaSala = { [hash(7)]: imagem("#f2521f", "#ffd166"), [hash(8)]: imagem("#2f8fe0", "#b48cff") };
      fabricar.ligacao.retrato().sala.perfis_revision = 1;
    });
    await page.waitForFunction(() => [...document.querySelectorAll("#chamada-grade .chamada-cartao")]
      .filter((c) => c.getClientRects().length > 0)
      .every((c) => /url\(/.test(c.querySelector(":scope > .capa-camada")?.style.backgroundImage ?? "")),
    null, { timeout: 5000 }).catch(() => {});
    const capas = await page.evaluate(() => [...document.querySelectorAll("#chamada-grade .chamada-cartao")]
      .filter((c) => c.getClientRects().length > 0)
      .map((c) => {
        const camada = c.querySelector(":scope > .capa-camada");
        const r = c.getBoundingClientRect();
        const k = camada?.getBoundingClientRect();
        return {
          nome: c.querySelector(".chamada-cartao-nome")?.textContent ?? "",
          comCapa: c.dataset.comCapa ?? null,
          deCor: c.dataset.capaDeCor ?? null,
          fundo: camada ? getComputedStyle(camada).backgroundImage.slice(0, 26) : null,
          cobre: Boolean(k) && k.width >= r.width - 2 && k.height >= r.height - 2,
        };
      }));
    assert.equal(capas.length, 2, `a ligação não mostra os dois cartões: ${JSON.stringify(capas)}`);
    for (const capa of capas) {
      assert.equal(capa.comCapa, "sim", `o cartão de ${capa.nome} na ligação pessoal saiu sem a capa: ${JSON.stringify(capa)}`);
      assert.equal(capa.deCor, null, `o cartão de ${capa.nome} pintou a cor do perfil no lugar da capa`);
      assert.match(capa.fundo ?? "", /^url\("?data:image\/png/, `a camada da capa de ${capa.nome} não tem a imagem: ${JSON.stringify(capa)}`);
      assert.ok(capa.cobre, `a capa de ${capa.nome} não cobre o cartão inteiro: ${JSON.stringify(capa)}`);
    }
    assert.ok(capas.some((capa) => /\(você\)$/.test(capa.nome)), `o seu cartão não está entre os que vestem a capa: ${JSON.stringify(capas)}`);
    await page.locator("#chamada-grade").screenshot({ path: path.join(capturas, `vista-pessoal-capa-${navegador}-${tam}.png`) });
    await page.screenshot({ path: path.join(capturas, `vista-pessoal-capa-janela-${navegador}-${tam}.png`) });
    // Os passos seguintes medem a ligação sem perfil, como antes.
    await page.evaluate(() => {
      window.__perfisDaSala = null;
      window.__imagensDaSala = null;
      fabricar.ligacao.retrato().sala.perfis_revision = 0;
    });
    await page.waitForTimeout(400);

    // 2a. CONVIDAR (ADR 0068): o grupo cresce com mais alguém ligando para o
    //     código de quem hospeda. O botão copia o link desse código e DIZ o que
    //     copiou; quando a cópia falha, diz a falha e deixa o link selecionado.
    assert.ok(await visivel("#ligacao-convidar"), "na vista pessoal o CONVIDAR não está visível dentro da janela");
    assert.ok(!(await visivel("#ligacao-convidar-dito")) && !(await visivel("#ligacao-convidar-link")),
      "o CONVIDAR diz alguma coisa antes de alguém clicar nele");
    await page.evaluate(() => {
      window.__copiado = [];
      window.__negar = false;
      Object.defineProperty(navigator, "clipboard", { configurable: true, value: {
        writeText: async (texto) => { if (window.__negar) throw new Error("negada"); window.__copiado.push(texto); },
      } });
    });
    const LINK = "seele://@K9P2-CSM7-NBFR-AYQ3";
    await page.click("#ligacao-convidar");
    await page.waitForFunction(() => !$("ligacao-convidar-dito").hidden);
    assert.deepEqual(await page.evaluate(() => window.__copiado), [LINK],
      "o CONVIDAR não copiou o link do código de quem hospeda a ligação");
    const copiou = await page.textContent("#ligacao-convidar-dito");
    assert.ok(copiou.startsWith(`Link copiado: ${LINK}. É o código de quem hospeda esta ligação`),
      `o CONVIDAR não diz o que copiou nem de quem é o código: ${copiou}`);
    assert.match(copiou, /entra quando essa pessoa atender/, `o CONVIDAR não diz quem atende: ${copiou}`);
    assert.ok(await visivel("#ligacao-convidar-dito"), "o que o CONVIDAR copiou não está à vista");
    assert.ok(!(await visivel("#ligacao-convidar-link")), "com a cópia feita, o campo do link ficou à vista");
    assert.ok(!(await comandosDesde0()).some((c) => ["focar_voz", "leave_voice_room", "encerrar_sessao", "disconnect"].includes(c)),
      "o CONVIDAR mexeu na voz ou na sessão");
    // A cópia que falha pelos dois caminhos: a falha é dita, e o link fica
    // selecionado num campo à vista, para o teclado.
    await page.evaluate(() => { window.__negar = true; document.execCommand = () => false; });
    await page.click("#ligacao-convidar");
    await page.waitForFunction(() => /Não foi possível copiar automaticamente/.test($("ligacao-convidar-dito").textContent));
    const naoCopiou = await page.textContent("#ligacao-convidar-dito");
    assert.match(naoCopiou, /^Não foi possível copiar automaticamente: o link desta ligação está selecionado aqui embaixo\. Copie com (Cmd|Ctrl)\+C\.$/,
      `a cópia que falhou não diz a falha nem o que fazer: ${naoCopiou}`);
    assert.ok(await visivel("#ligacao-convidar-link"), "a cópia falhou e o link não ficou à vista para copiar");
    const selecao = await page.evaluate(() => { const c = $("ligacao-convidar-link"); return [c.value, c.selectionStart, c.selectionEnd, c.readOnly]; });
    assert.deepEqual(selecao, [LINK, 0, LINK.length, true], `o link da ligação não ficou inteiro e selecionado: ${JSON.stringify(selecao)}`);
    assert.deepEqual(await page.evaluate(() => window.__copiado), [LINK], "a cópia negada foi contada como feita");
    const caixaDoConvite = await page.evaluate(() => ["#ligacao-convidar", "#ligacao-convidar-dito", "#ligacao-convidar-link"].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [s, r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight]; }));
    assert.ok(caixaDoConvite.every(([, cabe]) => cabe), `o CONVIDAR sai da janela: ${JSON.stringify(caixaDoConvite)}`);
    await page.screenshot({ path: path.join(capturas, `convidar-nao-copiou-${navegador}-${tam}.png`) });
    // Quem hospeda sou eu (atendi na minha sala): o código copiado é o meu, e a
    // frase diz que quem atende sou eu.
    await page.evaluate(() => {
      window.__negar = false;
      const sessao = [...sessoesDaPonte.values()].find((s) => s.ligacao);
      window.__ligacaoDeAntes = sessao.ligacao;
      sessao.ligacao = null;
      sessao.onde = "Pessoal";
      const de = window.invoke;
      window.invoke = async (comando, args) => (comando === "meu_codigo" ? "CSM7-NBFR-CAYQ-EV4Y" : de(comando, args));
      window.__invokeDeAntes = de;
    });
    await page.evaluate(() => recarregarSessoes());
    await page.click("#ligacao-convidar");
    await page.waitForFunction(() => /É o seu código/.test($("ligacao-convidar-dito").textContent));
    assert.equal((await page.evaluate(() => window.__copiado)).at(-1), "seele://@CSM7-NBFR-CAYQ-EV4Y",
      "na minha sala, o CONVIDAR não copiou o meu código");
    assert.match(await page.textContent("#ligacao-convidar-dito"), /quem ligar para ele toca aqui, e entra nesta ligação quando você atender/,
      "na minha sala, o CONVIDAR não diz que quem atende sou eu");
    // E sem código nenhum à mão, ele diz que nada foi copiado.
    await page.evaluate(() => { const de = window.__invokeDeAntes; window.invoke = async (comando, args) => { if (comando === "meu_codigo") throw "sem-codigo"; return de(comando, args); }; });
    const antes = (await page.evaluate(() => window.__copiado)).length;
    await page.click("#ligacao-convidar");
    await page.waitForFunction(() => /Não foi possível ler o código/.test($("ligacao-convidar-dito").textContent));
    assert.equal((await page.evaluate(() => window.__copiado)).length, antes, "sem código, o CONVIDAR copiou alguma coisa");
    await page.evaluate(() => {
      const sessao = [...sessoesDaPonte.values()].find((s) => s.onde === "Pessoal");
      sessao.ligacao = window.__ligacaoDeAntes;
      delete sessao.onde;
      window.invoke = window.__invokeDeAntes;
    });
    await page.evaluate(() => recarregarSessoes());
    await page.waitForTimeout(300);

    // 2b. O miolo nunca fica vazio, e «fora da sala» só depois de uma saída
    //     CONFIRMADA. Teclado e cliques reais; visibilidade computada.
    const algumPainel = async () => (await visivel("#vista-chamada")) || (await visivel("#vista-ligacao-fora"));
    const comandosDesde = (marca) => page.evaluate((m) => passou.slice(m), marca);
    const tamanho = () => page.evaluate(() => passou.length);
    const foraDaSala = async (como, esperaEntrar) => {
      assert.ok(await algumPainel(), `${como}: os dois painéis do miolo ficaram invisíveis`);
      assert.ok(!(await visivel("#vista-chamada")), `${como}: a grade continuou aberta`);
      assert.ok(await visivel("#vista-ligacao-fora"), `${como}: o painel fora da sala não apareceu`);
      for (const [quem, seletor] of Object.entries({
        "o estado da ligação": "#ligacao-fora-estado",
        "DESLIGAR": "#ligacao-encerrar", "VOLTAR": "#ligacao-voltar",
        [esperaEntrar ? "Entrar na sala" : "Voltar à chamada"]: esperaEntrar ? "#ligacao-entrar" : "#ligacao-reabrir",
      })) assert.ok(await visivel(seletor), `${como}: ${quem} não está visível`);
      assert.ok(!(await visivel(esperaEntrar ? "#ligacao-reabrir" : "#ligacao-entrar")),
        `${como}: oferece ${esperaEntrar ? "Voltar à chamada" : "Entrar na sala"}, que não é o caso`);
      assert.ok(!(await visivel("#vista-conversa")), `${como}: a conversa de servidor apareceu na ligação`);
    };
    const estadoDoFora = () => page.textContent("#ligacao-fora-estado");

    // (a) Voz ativa: o Escape só fecha sobreposições. A grade fica, a voz fica.
    let marca = await tamanho();
    const focoAntes = await page.evaluate(() => focoDaPonte);
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);
    assert.ok(await visivel("#chamada-grade") && await visivel("#vista-chamada"), "(a) o Escape fechou a grade da ligação");
    assert.ok(!(await visivel("#vista-ligacao-fora")), "(a) apareceu «fora da sala» com a voz ativa");
    const doEscape = await comandosDesde(marca);
    assert.ok(!doEscape.includes("leave_voice_room") && !doEscape.includes("focar_voz"), `(a) o Escape mexeu na voz: ${doEscape}`);
    assert.equal(await page.evaluate(() => focoDaPonte), focoAntes, "(a) o Escape mudou o foco de voz");
    assert.equal(await page.evaluate(() => document.querySelector("#tela-sessao").dataset.vista), "ligacao");
    await page.screenshot({ path: path.join(capturas, `escape-mantem-a-grade-${navegador}-${tam}.png`) });

    // (b) A saída FALHA: a grade fecha mas a pessoa continua sentada. O painel
    //     diz a ocupação real e oferece Voltar à chamada, não ENTRAR.
    await page.evaluate(() => { window.falharSaida = true; });
    marca = await tamanho();
    await page.click("#operador-sair");
    await page.waitForTimeout(600);
    assert.ok((await comandosDesde(marca)).includes("leave_voice_room"), "(b) SAIR DA SALA não pediu o leave");
    await foraDaSala("(b) saída que falhou", false);
    assert.match(await estadoDoFora(), /continua na sala/, "(b) o painel diz que saiu, e a pessoa continua sentada");
    await page.screenshot({ path: path.join(capturas, `saida-falhou-continua-na-sala-${navegador}-${tam}.png`) });
    await page.click("#ligacao-reabrir");
    await page.waitForTimeout(500);
    assert.ok(await visivel("#chamada-grade"), "(b) Voltar à chamada não reabriu a grade");
    assert.ok(!(await visivel("#vista-ligacao-fora")), "(b) o painel ficou sobre a grade");

    // (b2) A saída CONFIRMADA: o painel «fora da sala» com ENTRAR.
    await page.evaluate(() => { window.falharSaida = false; });
    await page.click("#operador-sair");
    await page.waitForTimeout(600);
    await foraDaSala("(b2) saída confirmada", true);
    assert.match(await estadoDoFora(), /Você está fora da sala da ligação com Ana\. A ligação continua aberta/, "(b2) o painel não diz o estado neutro");
    await page.screenshot({ path: path.join(capturas, `fora-da-sala-confirmado-${navegador}-${tam}.png`) });
    await page.keyboard.press("Escape");
    await page.waitForTimeout(250);
    assert.ok(await algumPainel(), "Escape deixou os dois painéis invisíveis");

    // (c) A entrada FALHA: a frase aparece na vista e a grade NÃO abre.
    await page.evaluate(() => { window.falharEntrada = true; });
    marca = await tamanho();
    await page.click("#ligacao-entrar");
    await page.waitForTimeout(600);
    assert.ok((await comandosDesde(marca)).includes("enter_voice_room"), "(c) ENTRAR não pediu a entrada");
    assert.ok(await visivel("#ligacao-fora-erro"), "(c) a falha da entrada não aparece na vista");
    const fraseEsperada = await page.evaluate(() => fraseDeErro("SalaCheia"));
    assert.equal((await page.textContent("#ligacao-fora-erro")).trim(), fraseEsperada.trim(), "(c) a frase da recusa não é a do produto");
    assert.ok(fraseEsperada.trim().length > 0, "(c) a recusa ficou sem frase");
    assert.ok(!(await visivel("#vista-chamada")), "(c) a grade abriu apesar da entrada ter falhado");
    assert.ok(await visivel("#ligacao-entrar"), "(c) sumiu o ENTRAR para tentar de novo");
    await page.screenshot({ path: path.join(capturas, `entrada-falhou-${navegador}-${tam}.png`) });

    // (d) A entrada dá certo: a grade abre e a falha some.
    await page.evaluate(() => { window.falharEntrada = false; });
    await page.click("#ligacao-entrar");
    await page.waitForTimeout(700);
    assert.ok(await visivel("#chamada-grade") && await visivel("#vista-chamada"),
      `(d) a entrada deu certo e a grade não abriu: erro=${await page.textContent("#ligacao-fora-erro")} comandos=${await comandosDesde(marca)} erros=${erros}`);
    assert.ok(!(await visivel("#vista-ligacao-fora")) && !(await visivel("#ligacao-fora-erro")), "(d) o painel ou a falha ficaram");

    // 3. Trocar para o servidor (pelo clique na trilha) e voltar.
    await page.evaluate(() => { anotado.length = 0; passou.length = 0; });
    await page.click('#trilha-sessoes [data-sessao="1"]');
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor");
    await page.waitForTimeout(500);
    assert.ok(await visivel("#vista-conversa"), "no servidor a conversa não voltou");
    assert.ok(await visivel("#lista-linhas") && await visivel("#nova-voice_room"), "no servidor os canais e criar sala não voltaram");
    assert.ok(!(await visivel("#sessao-ligacao")), "a faixa da ligação ficou no servidor");
    assert.ok(await visivel("#trilha-sessoes"), "a trilha sumiu no servidor");
    await page.screenshot({ path: path.join(capturas, `vista-servidor-${navegador}-${tam}.png`) });

    await page.click('#trilha-sessoes [data-sessao="2"]');
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.waitForTimeout(500);
    for (const [quem, seletor] of Object.entries(DA_CHAMADA)) {
      assert.ok(await visivel(seletor), `ao voltar à pessoal ${quem} (${seletor}) sumiu`);
    }
    assert.ok(!(await visivel("#vista-conversa")), "ao voltar à pessoal a conversa reapareceu");

    // 4. Comandos da troca, e nenhum controle duplicado.
    const comandos = await page.evaluate(() => passou.slice());
    const proibidos = ["foco_de_voz", "focar_voz", "disconnect", "encerrar_sessao", "leave_voice_room"];
    const pegos = comandos.filter((c) => proibidos.includes(c));
    assert.deepEqual(pegos, [], `a troca de vista chamou ${pegos} (todos: ${comandos})`);
    const dasSessoes = await page.evaluate(() => anotado.map((a) => `${a.sessao}:${a.comando}`));
    assert.ok(!dasSessoes.some((c) => /leave_voice_room|encerrar|disconnect/.test(c)),
      `a troca mexeu numa sessão: ${dasSessoes}`);
    assert.ok(comandos.includes("ver_sessao"), `a troca não passou por ver_sessao: ${comandos}`);

    const ids = await page.evaluate(() => {
      const vistos = new Map();
      for (const el of document.querySelectorAll("[id]")) vistos.set(el.id, (vistos.get(el.id) ?? 0) + 1);
      return [...vistos].filter(([, n]) => n > 1).map(([id]) => id);
    });
    assert.deepEqual(ids, [], `ids duplicados na página renderizada: ${ids}`);
    // O palco, sem transmissão, não aparece nenhuma vez (0.19; medido acima).
    for (const [seletor, vezes] of [["#botao-mudo", 1], ["#operador-sair", 1], ["#botao-server-sessao", 1],
      ["#chamada-grade", 1], ["#palco", 0], ["#trilha-adicionar", 1]]) {
      const n = (await medir(seletor)).filter(Boolean).length;
      assert.equal(n, vezes, `${seletor} aparece ${n} vezes na tela`);
    }
    const sairVisiveis = await page.evaluate(() =>
      // Pelo nome acessível: desde a 0.19 a saída é um ícone, e a palavra mora
      // no `aria-label` (`desenharOperador`, pedido do dono).
      [...document.querySelectorAll("button")].filter((b) => /^Sair da chamada$/.test((b.getAttribute("aria-label") ?? b.textContent).trim()) && window.__medir && b.getClientRects().length > 0).length);
    assert.equal(sairVisiveis, 1, `SAIR DA CHAMADA aparece ${sairVisiveis} vezes`);

    // 5. A corrida: abrir a vista pessoal e trocar logo para o servidor, com a
    //    resposta do retrato atrasada. O servidor fica correto e sem a grade da
    //    ligação; voltar à pessoal mostra a grade (ou o fora da sala), nunca vazio.
    await page.click('#trilha-sessoes [data-sessao="1"]');
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor");
    await page.waitForTimeout(400);
    await page.evaluate(() => {
      window.__atrasar = true;
    });
    await page.click('#trilha-sessoes [data-sessao="2"]');
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.click('#trilha-sessoes [data-sessao="1"]');
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor");
    await page.waitForTimeout(1600);
    assert.ok(await visivel("#vista-conversa"), "corrida: a vista do servidor ficou sem a conversa");
    assert.ok(!(await visivel("#vista-chamada")) && !(await visivel("#chamada-grade")), "corrida: a grade da ligação ficou na vista do servidor");
    assert.ok(!(await visivel("#vista-ligacao-fora")) && !(await visivel("#sessao-ligacao")), "corrida: sobrou algo da ligação no servidor");
    await page.screenshot({ path: path.join(capturas, `corrida-servidor-${navegador}-${tam}.png`) });
    await page.evaluate(() => { window.__atrasar = false; });
    await page.click('#trilha-sessoes [data-sessao="2"]');
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.waitForTimeout(700);
    assert.ok(await algumPainel(), "corrida: voltar à pessoal deixou o miolo vazio");
    assert.ok(await visivel("#chamada-grade"), "corrida: voltar à pessoal não mostra a grade");
    await page.screenshot({ path: path.join(capturas, `corrida-volta-pessoal-${navegador}-${tam}.png`) });

    // 6. DESLIGAR / Sair desta ligação saem SÓ desta sessão. O servidor aberto
    //    continua; a sala pessoal desta máquina (que o navegador não tem, e aqui
    //    é só o comando `encerrar_a_ligacao`, que nunca pode passar) não é tocada.
    const saidas = () => page.evaluate(() => ({
      passou: passou.slice(),
      anotado: anotado.map((a) => `${a.sessao}:${a.comando}`),
      sessoes: sessoesNaTela.map((s) => s.nome),
    }));
    // (a) quem LIGOU.
    await page.evaluate(() => { passou.length = 0; anotado.length = 0; });
    await page.click("#operador-sair");
    await page.waitForTimeout(600);
    assert.equal((await page.textContent("#ligacao-encerrar")).trim(), "Desligar", "quem ligou não vê Desligar");
    await page.click("#ligacao-encerrar");
    await page.waitForTimeout(700);
    let s = await saidas();
    assert.ok(!s.passou.includes("encerrar_a_ligacao"), `DESLIGAR fechou a sala pessoal: ${s.passou}`);
    assert.ok(s.passou.includes("encerrar_sessao"), `DESLIGAR não saiu da sessão: ${s.passou}`);
    assert.deepEqual(s.anotado.filter((c) => /encerrar/.test(c)), ["Ana:encerrar"], `DESLIGAR tocou noutra sessão: ${s.anotado}`);
    assert.deepEqual(s.sessoes, ["Casa do Lago"], `o servidor não continua aberto sozinho: ${s.sessoes}`);
    // A conversa que continua aberta está no cartão do servidor dela (2.0.3).
    assert.ok(
      await page.evaluate(() => [...document.querySelectorAll("#boot-servidores-lista .servidor-linha[data-sessao]")]
        .some((b) => b.dataset.nome === "Casa do Lago" && b.offsetParent !== null)),
      "depois de desligar a entrada não mostra o servidor que continua aberto",
    );
    await page.screenshot({ path: path.join(capturas, `depois-de-desligar-${navegador}-${tam}.png`) });
    // (b) quem RECEBEU, na minha sala: o rótulo diz «sair», não «encerrar para todos».
    await page.evaluate(async () => {
      const { falsa, pessoa } = window.fabricar;
      const d = falsa("Beto", { sala: "Minha sala", endereco: "@MINHA-SALA" }, [pessoa(2, "Beto")]);
      d.onde = "Pessoal";
      sessaoDaPonte.atual = d;
      await recarregarSessoes();
      await verSessao(sessoesNaTela.find((x) => x.nome === "Beto").carimbo.sessao);
      passou.length = 0; anotado.length = 0;
    });
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.waitForTimeout(500);
    await page.click("#operador-sair");
    await page.waitForTimeout(600);
    assert.equal((await page.textContent("#ligacao-encerrar")).trim(), "Sair desta ligação", "quem recebeu não vê Sair desta ligação");
    assert.match(await page.textContent("#ligacao-fora-estado"), /sua sala pessoal continuam/,
      `o estado não diz o que o botão faz: ${JSON.stringify(await page.evaluate(() => ({ passou: passou.slice(), fora: !$("vista-ligacao-fora").hidden, grade: !$("vista-chamada").hidden, leituras: leiturasDoFora, ep: epocaDaVista })))}`);
    await page.screenshot({ path: path.join(capturas, `recebida-fora-da-sala-${navegador}-${tam}.png`) });
    await page.click("#ligacao-encerrar");
    await page.waitForTimeout(700);
    s = await saidas();
    assert.ok(!s.passou.includes("encerrar_a_ligacao"), `Sair desta ligação encerrou para todos: ${s.passou}`);
    assert.deepEqual(s.anotado.filter((c) => /encerrar/.test(c)), ["Beto:encerrar"], `a saída tocou noutra sessão: ${s.anotado}`);
    assert.deepEqual(s.sessoes, ["Casa do Lago"], `as outras sessões não continuam: ${s.sessoes}`);

    // 7. Uma ligação aberta, com o retrato FORA da sala, mostrada pela troca de
    //    vista (`verSessao`, o caminho da trilha) e SEM o pedido da entrada: a
    //    vista decide pela ocupação real — painel de fora com ENTRAR e DESLIGAR,
    //    sem a grade vazia, sem entrar sozinha e sem mexer no foco de voz. Só a
    //    ligação que ACABOU de conectar entra sozinha (o passo 11, pelo caminho
    //    da entrada); voltar a uma ligação de que se saiu não repõe ninguém.
    const nova = async (nome, codigo, dentro = false) => {
      await page.evaluate(async ([nome, codigo, dentro]) => {
        const { falsa, pessoa } = window.fabricar;
        const d = falsa(nome, { sala: "Ligação", endereco: `@${codigo}`, ligacao: codigo }, [pessoa(2, nome)]);
        d.retrato().sala.voice_rooms[0].occupied_by_us = dentro;
        sessaoDaPonte.atual = d;
        // Sem reler as sessões aqui: o estado é o de uma ligação que acaba de
        // conectar, e quem a mostra é o `verSessao` real, logo depois.
        window.__nova = [...sessoesDaPonte.values()].find((x) => x.alvo.impressao === nome).idDaPonte;
      }, [nome, codigo, dentro]);
    };
    await nova("Carla", "53SQ-AAAA-BBBB-CCCC");
    await page.evaluate(() => { passou.length = 0; anotado.length = 0; window.__foco = focoDaPonte; });
    await page.evaluate(() => verSessao(window.__nova));
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.waitForTimeout(800);
    assert.ok(await visivel("#vista-ligacao-fora"), "(a) a ligação fora da sala não mostra o painel de fora");
    assert.ok(await visivel("#ligacao-entrar"), "(a) falta ENTRAR NA SALA");
    assert.ok(await visivel("#ligacao-encerrar"), "(a) falta DESLIGAR");
    assert.ok(!(await visivel("#vista-chamada")), "(a) a grade vazia apareceu com a pessoa fora da sala");
    const primeiro = await page.textContent("#ligacao-fora-estado");
    assert.ok(/Você está fora da sala da ligação com Carla\./.test(primeiro) && !/saiu/i.test(primeiro), `(a) o primeiro acesso não diz o estado neutro: ${primeiro}`);
    assert.ok(!(await visivel("#ligacao-reabrir")), "(a) ofereceu Voltar à chamada a quem não está na sala");
    const inicial = await page.evaluate(() => ({ passou: passou.slice(), foco: focoDaPonte, antes: window.__foco, nomes: sessoesNaTela.map((x) => x.nome) }));
    assert.ok(!inicial.passou.includes("enter_voice_room"), `(a) entrou na sala sozinha: ${inicial.passou}`);
    assert.equal(inicial.foco, inicial.antes, "(a) o foco de voz mudou sem ação da pessoa");
    assert.ok(inicial.nomes.includes("Casa do Lago"), `(a) a sessão A não continua: ${inicial.nomes}`);
    await page.screenshot({ path: path.join(capturas, `ligacao-recem-conectada-fora-${navegador}-${tam}.png`) });
    // (b) ENTRAR: a falha aparece e a grade não abre; com sucesso a grade abre.
    await page.evaluate(() => { window.falharEntrada = true; });
    await page.click("#ligacao-entrar");
    await page.waitForTimeout(600);
    assert.ok(await visivel("#ligacao-fora-erro") && !(await visivel("#vista-chamada")), "(b) a falha do ENTRAR não aparece, ou a grade abriu");
    await page.evaluate(() => { window.falharEntrada = false; });
    await page.click("#ligacao-entrar");
    await page.waitForTimeout(700);
    assert.ok((await page.evaluate(() => passou)).includes("enter_voice_room"), "(b) ENTRAR não chamou enter_voice_room");
    assert.ok(await visivel("#chamada-grade") && !(await visivel("#vista-ligacao-fora")), "(b) a entrada deu certo e a grade não abriu");
    // (c) DESLIGAR sai só desta sessão.
    await nova("Dora", "7DDD-AAAA-BBBB-CCCC");
    await page.evaluate(() => { passou.length = 0; anotado.length = 0; });
    await page.evaluate(() => verSessao(window.__nova));
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.waitForTimeout(800);
    assert.ok(await visivel("#ligacao-encerrar"), "(c) falta DESLIGAR");
    await page.click("#ligacao-encerrar");
    await page.waitForTimeout(700);
    s = await saidas();
    assert.ok(!s.passou.includes("encerrar_a_ligacao"), `(c) DESLIGAR fechou a sala pessoal: ${s.passou}`);
    assert.deepEqual(s.anotado.filter((c) => /encerrar/.test(c)), ["Dora:encerrar"], `(c) DESLIGAR tocou noutra sessão: ${s.anotado}`);
    assert.ok(s.sessoes.includes("Casa do Lago") && s.sessoes.includes("Carla") && !s.sessoes.includes("Dora"), `(c) as outras sessões não continuam: ${s.sessoes}`);

    // 8. A leitura de «fora da sala» da sessão A fica atrasada; a pessoa troca
    //    para B; a resposta de A chega: a vista B não mostra o estado de A e
    //    não fica em «Conferindo…».
    await nova("Eva", "9EEE-AAAA-BBBB-CCCC");
    await page.evaluate(() => { window.__eva = window.__nova; sessoesDaPonte.get(window.__nova).retrato().sala.voice_rooms[0].occupied_by_us = true; });
    await page.evaluate(() => verSessao(window.__nova));
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "ligacao");
    await page.waitForTimeout(700);
    assert.ok(await visivel("#chamada-grade"), "(8) a ligação de Eva, na sala, não abriu a grade");
    await page.evaluate(() => {
      window.falharSaida = true;
      window.__sessaoAtrasada = vistaDaJanela.sessao;
      const original = window.invoke;
      window.invoke = async (comando, args) => {
        if (comando === "snapshot" && vistaDaJanela.sessao === window.__sessaoAtrasada) await new Promise((r) => setTimeout(r, 1500));
        return original(comando, args);
      };
    });
    await page.click("#operador-sair");
    await page.waitForTimeout(200);
    assert.match(await page.textContent("#ligacao-fora-estado"), /Conferindo/, "(8) a leitura de Eva não ficou pendente");
    await nova("Fabi", "8FFF-AAAA-BBBB-CCCC");
    await page.evaluate(() => { window.__fabi = window.__nova; });
    await page.evaluate(() => verSessao(window.__nova));
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova);
    await page.waitForTimeout(500);
    const deB = await page.textContent("#ligacao-fora-estado");
    assert.ok(/fora da sala da ligação com Fabi/.test(deB), `(8) a vista de Fabi não mostra o estado dela: ${deB}`);
    await page.waitForTimeout(1600);
    const depois = await page.textContent("#ligacao-fora-estado");
    assert.ok(/fora da sala da ligação com Fabi/.test(depois) && !/Eva|Conferindo/.test(depois), `(8) a resposta atrasada de Eva pintou a vista de Fabi, ou travou: ${depois}`);
    assert.ok(await visivel("#ligacao-entrar") && !(await visivel("#ligacao-reabrir")), "(8) a vista de Fabi ficou sem ENTRAR, ou com o botão de Eva");
    await page.screenshot({ path: path.join(capturas, `leitura-atrasada-de-outra-sessao-${navegador}-${tam}.png`) });
    await page.evaluate(() => { window.falharSaida = false; window.__sessaoAtrasada = null; });

    // 9. A→B→A: a resposta atrasada da PRIMEIRA visita a Eva chega na SEGUNDA e
    //    é descartada; a segunda mostra o estado da leitura dela (fora da sala).
    await page.evaluate(() => verSessao(window.__eva));
    await page.waitForFunction(() => vistaPessoalAberta === window.__eva);
    await page.waitForTimeout(700);
    await page.evaluate(() => {
      sessoesDaPonte.get(window.__eva).retrato().sala.voice_rooms[0].occupied_by_us = true;
      window.falharSaida = true;
      window.__atrasarEsta = true;
      const original = window.invoke;
      // A resposta é amostrada no pedido e ENTREGUE tarde: o estado dela é o do
      // momento em que a primeira visita a perguntou.
      window.invoke = async (comando, args) => {
        if (comando === "snapshot" && window.__atrasarEsta) {
          window.__atrasarEsta = false;
          const resposta = await original(comando, args);
          await new Promise((r) => setTimeout(r, 1800));
          return resposta;
        }
        return original(comando, args);
      };
    });
    await page.click("#operador-sair");
    await page.waitForTimeout(250);
    await page.evaluate(() => {
      window.falharSaida = false;
      sessoesDaPonte.get(window.__eva).retrato().sala.voice_rooms[0].occupied_by_us = false;
    });
    await page.evaluate(() => verSessao(window.__fabi));
    await page.waitForFunction(() => vistaPessoalAberta === window.__fabi);
    await page.evaluate(() => verSessao(window.__eva));
    await page.waitForFunction(() => vistaPessoalAberta === window.__eva);
    await page.waitForTimeout(500);
    const segunda = await page.textContent("#ligacao-fora-estado");
    assert.ok(/fora da sala da ligação com Eva/.test(segunda), `(9) a segunda visita não mostra a leitura dela: ${segunda}`);
    await page.waitForTimeout(1800);
    const final = await page.textContent("#ligacao-fora-estado");
    assert.ok(/fora da sala da ligação com Eva/.test(final) && !/continua na sala|Conferindo/.test(final), `(9) a resposta da primeira visita foi aceita na segunda, ou travou: ${final}`);
    assert.ok(await visivel("#ligacao-entrar") && !(await visivel("#ligacao-reabrir")), "(9) a segunda visita ficou sem ENTRAR, ou com o botão da primeira");
    await page.screenshot({ path: path.join(capturas, `a-b-a-resposta-velha-descartada-${navegador}-${tam}.png`) });

    // 11. **A ligação que ACABOU de conectar entra direto na chamada** (pedido do
    //     dono: «A partir do momento que você atendeu, já deveria entrar na
    //     chamada automaticamente»). O caminho real da entrada: `depoisDeConectar`
    //     com a resposta do `connect`, o aperto (pulado: é ligação, com o veredito
    //     conferido), o `inserirPlug` e o pedido à vista pessoal, que entra na
    //     sala de voz SEM clique. O áudio do clique de LIGAR é simulado (a bancada
    //     não tem áudio): a conferência dele responde que abriu, ou que o
    //     navegador negou o microfone.
    const conferirDeVerdade = await page.evaluate(() => { window.__conferirOAudio = window.conferirOAudioDaLigacao; return typeof window.conferirOAudioDaLigacao; });
    assert.equal(conferirDeVerdade, "function", "(11) a ponte não tem a conferência do áudio de quem liga");
    const conectou = async (nome, codigo, { onde = null, veredito = "Known", audio = null, gesto = true, emSala = null } = {}) => {
      await page.evaluate(([nome, codigo, onde, audio, emSala]) => {
        window.conferirOAudioDaLigacao = async () => audio;
        // Ninguém está numa sala de voz de outra sessão, a não ser a pedida
        // (`emSala`, pelo nome do servidor): a entrada sozinha não tira a
        // pessoa de uma sala onde ela está (C1).
        for (const s of sessoesDaPonte.values()) {
          const sala = s.retrato?.()?.sala?.voice_rooms?.[0];
          if (sala) sala.occupied_by_us = s.alvo?.impressao === emSala;
        }
        const { falsa, pessoa } = window.fabricar;
        const d = falsa(nome, { sala: "Ligação", endereco: codigo ? `@${codigo}` : `${nome.toLowerCase()}.exemplo:8383`, ligacao: onde ? null : codigo }, [pessoa(2, nome)]);
        d.retrato().sala.voice_rooms[0].occupied_by_us = false;
        if (onde) d.onde = onde;
        sessaoDaPonte.atual = d;
        window.__nova = d.idDaPonte;
        passou.length = 0; anotado.length = 0;
      }, [nome, codigo, onde, audio, emSala]);
      // O gesto (LIGAR, ATENDER) arma a entrada sozinha pelo alvo que disca, e a
      // resposta do `connect`, como a ponte a devolve, segue pelo passo de
      // sucesso real. Sem o gesto (uma linha da lista), nada é armado.
      await page.evaluate(([alvo, veredito, gesto]) => {
        if (gesto) armarAEntradaSozinha(alvo);
        const d = sessoesDaPonte.get(window.__nova);
        const carimbo = carimboDaPonte(d);
        depoisDeConectar({ carimbo, vista: carimbo.geracao, geracao: carimbo.geracao, snapshot: d.snapshot(), veredito }, alvo, false);
      }, [codigo ? `@${codigo}` : "servidor.exemplo:8383", veredito, gesto]);
    };
    const doConectado = () => page.evaluate(() => ({
      passou: passou.slice(), anotado: anotado.map((a) => `${a.sessao}:${a.comando}`),
      auth: !$("tela-auth").hidden, sessao: !$("tela-sessao").hidden, vista: $("tela-sessao").dataset.vista,
      erro: $("ligacao-fora-erro").hidden ? null : $("ligacao-fora-erro").textContent, estado: $("ligacao-fora-estado").textContent,
    }));
    // (i) Quem LIGOU: atendido, entra na sala sem clique nenhum e vê a grade.
    await conectou("Iara", "4III-AAAA-BBBB-CCCC");
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("vista-chamada").hidden, null, { timeout: 5000 })
      .catch(async () => assert.fail(`(11 i) quem ligou não chegou à grade sozinho: ${JSON.stringify(await doConectado())}`));
    await page.waitForTimeout(300);
    let c = await doConectado();
    assert.ok(c.anotado.includes("Iara:enter_voice_room"), `(11 i) quem ligou não entrou na sala da ligação sozinho: ${JSON.stringify(c)}`);
    assert.equal(c.passou.filter((x) => x === "enter_voice_room").length, 1, `(11 i) a entrada sozinha pediu a sala mais de uma vez: ${c.passou}`);
    assert.ok(!c.auth && c.sessao && c.vista === "ligacao", `(11 i) o aperto ficou na tela, ou a vista não é a da ligação: ${JSON.stringify(c)}`);
    assert.ok(await visivel("#chamada-grade") && !(await visivel("#vista-ligacao-fora")), "(11 i) quem ligou ficou no painel de fora, e não na chamada");
    await page.screenshot({ path: path.join(capturas, `ligacao-entra-direto-${navegador}-${tam}.png`) });
    // (iv) SAIR DA SALA: o painel de fora, com ENTRAR, e ninguém é reposto
    //      sozinho — nem na hora, nem trocando de sessão e voltando.
    await page.evaluate(() => { passou.length = 0; anotado.length = 0; window.__iara = window.__nova; });
    await page.click("#operador-sair");
    await page.waitForTimeout(600);
    await foraDaSala("(11 iv) saiu da ligação que entrou sozinha", true);
    await page.evaluate(() => verSessao(1));
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor");
    await page.evaluate(() => verSessao(window.__iara));
    await page.waitForFunction(() => vistaPessoalAberta === window.__iara);
    await page.waitForTimeout(700);
    c = await doConectado();
    assert.ok(!c.passou.includes("enter_voice_room"), `(11 iv) quem saiu da sala foi reposto nela sozinho: ${c.passou}`);
    await foraDaSala("(11 iv) a volta à ligação de que se saiu", true);
    // (ii) Quem ATENDEU (a sessão da minha sala, `onde: "Pessoal"`): entra
    //      sozinho, e a vista mostra a chamada, e não o painel de fora.
    await conectou("Jonas", "", { onde: "Pessoal" });
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("vista-chamada").hidden, null, { timeout: 5000 })
      .catch(async () => assert.fail(`(11 ii) quem atendeu não chegou à grade sozinho: ${JSON.stringify(await doConectado())}`));
    c = await doConectado();
    assert.ok(c.anotado.includes("Jonas:enter_voice_room") && !c.auth, `(11 ii) quem atendeu não entrou sozinho: ${JSON.stringify(c)}`);
    assert.ok(!(await visivel("#vista-ligacao-fora")), "(11 ii) quem atendeu ficou no painel de fora");
    // (iii) A entrada sozinha que FALHA: o painel de fora, com ENTRAR NA SALA e a
    //       frase do porquê; o ENTRAR, depois, entra.
    await page.evaluate(() => { window.falharEntrada = true; });
    await conectou("Kika", "5KKK-AAAA-BBBB-CCCC");
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("ligacao-fora-erro").hidden, null, { timeout: 5000 })
      .catch(async () => assert.fail(`(11 iii) a falha da entrada sozinha não apareceu: ${JSON.stringify(await doConectado())}`));
    c = await doConectado();
    const fraseDaRecusa = await page.evaluate(() => FRASES_DAS_SESSOES.naoEntrouSozinho.recusada(fraseDeErro("SalaCheia")));
    assert.equal(c.erro, fraseDaRecusa, `(11 iii) a falha não diz que não deu para entrar sozinho, e por quê: ${JSON.stringify(c)}`);
    assert.match(c.erro, /^Não deu para entrar na chamada sozinho\. .+ Toque em «Entrar na sala» para tentar de novo\.$/, "(11 iii) a frase da falha não é a do produto");
    await foraDaSala("(11 iii) a entrada sozinha que falhou", true);
    await page.screenshot({ path: path.join(capturas, `ligacao-entrada-sozinha-falhou-${navegador}-${tam}.png`) });
    await page.evaluate(() => { window.falharEntrada = false; });
    await page.click("#ligacao-entrar");
    await page.waitForTimeout(700);
    assert.ok(await visivel("#chamada-grade") && !(await visivel("#ligacao-fora-erro")), "(11 iii) o ENTRAR depois da falha não abriu a grade, ou a frase ficou");
    // (C1) Quem está FALANDO numa sala de outra sessão (o servidor aberto) não
    //      é tirado dela pela ligação atendida: o painel diz por quê, com o
    //      ENTRAR NA SALA, e a sala do servidor continua ocupada.
    await conectou("Pia", "3PPP-AAAA-BBBB-CCCC", { emSala: "Casa do Lago" });
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("ligacao-fora-erro").hidden, null, { timeout: 5000 })
      .catch(async () => assert.fail(`(11 C1) a ligação com a pessoa em outra sala não mostrou o painel: ${JSON.stringify(await doConectado())}`));
    c = await doConectado();
    assert.ok(!c.passou.includes("enter_voice_room") && !c.passou.includes("leave_voice_room"), `(11 C1) a ligação tirou a pessoa da sala do servidor: ${c.passou}`);
    assert.equal(c.erro, await page.evaluate(() => FRASES_DAS_SESSOES.naoEntrouSozinho.outraSala("Casa do Lago")), `(11 C1) o painel não diz que ela está em outra sala: ${JSON.stringify(c)}`);
    assert.equal(await page.evaluate(() => [...sessoesDaPonte.values()].find((s) => s.alvo?.impressao === "Casa do Lago").retrato().sala.voice_rooms[0].occupied_by_us), true,
      "(11 C1) a sala do servidor deixou de estar ocupada");
    await foraDaSala("(11 C1) a pessoa em outra sala", true);
    // (iii) O navegador negou o microfone pedido no clique de LIGAR: nem tenta
    //       entrar, e o painel diz o porquê com o ENTRAR à mão.
    await conectou("Lua", "6LLL-AAAA-BBBB-CCCC", { audio: "microfone" });
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("ligacao-fora-erro").hidden, null, { timeout: 5000 })
      .catch(async () => assert.fail(`(11 iii) o microfone negado não apareceu: ${JSON.stringify(await doConectado())}`));
    c = await doConectado();
    assert.ok(!c.passou.includes("enter_voice_room"), `(11 iii) sem o microfone, entrou mesmo assim: ${c.passou}`);
    assert.equal(c.erro, await page.evaluate(() => FRASES_DAS_SESSOES.naoEntrouSozinho.semMicrofone), `(11 iii) o microfone negado não foi dito: ${JSON.stringify(c)}`);
    await foraDaSala("(11 iii) o microfone negado", true);
    // (v) Um SERVIDOR COMUM pelo mesmo caminho: entra direto (a tela «Entrar
    //     no servidor» saiu em 04/12/2026), e ninguém entra em sala de voz
    //     nenhuma sozinho.
    await conectou("Oficina", null);
    await page.waitForFunction(() => !$("tela-sessao").hidden && $("tela-auth").hidden, null, { timeout: 5000 });
    // A vista vem da lista das sessões, relida pelo aviso (ou pelo laço de 2 s).
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor", null, { timeout: 5000 });
    await page.waitForTimeout(800);
    c = await doConectado();
    assert.ok(c.vista === "servidor" && !c.passou.includes("enter_voice_room"), `(11 v) o servidor comum entrou numa sala de voz sozinho: ${JSON.stringify(c)}`);
    // (g) A mesma ligação aberta SEM o gesto (uma linha da lista de servidores,
    //     ou a trilha): entra direto, e o painel com o ENTRAR, sem entrar
    //     sozinha na sala.
    await conectou("Mara", "7MMM-AAAA-BBBB-CCCC", { gesto: false });
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova, null, { timeout: 5000 });
    await page.waitForTimeout(800);
    c = await doConectado();
    assert.ok(!c.passou.includes("enter_voice_room"), `(11 g) a ligação sem o gesto entrou na sala sozinha: ${c.passou}`);
    await foraDaSala("(11 g) a ligação aberta sem o gesto", true);
    // (f) A ligação armada com um veredito que pede leitura (`FirstContact`:
    //     ninguém confirmou a chave): entra direto (a tela «Entrar no
    //     servidor» saiu em 04/12/2026), mas NÃO entra sozinha na sala de voz,
    //     e o painel diz por quê.
    await conectou("Nina", "8NNN-AAAA-BBBB-CCCC", { veredito: { FirstContact: { fingerprint: "9f2c8a1140de77b31c05e6f92a84db30" } } });
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("ligacao-fora-erro").hidden, null, { timeout: 5000 })
      .catch(async () => assert.fail(`(11 f) o FirstContact não abriu o painel com a frase: ${JSON.stringify(await doConectado())}`));
    c = await doConectado();
    assert.ok(!c.auth && !c.passou.includes("enter_voice_room"), `(11 f) o FirstContact entrou sozinho na sala: ${JSON.stringify(c)}`);
    assert.equal(c.erro, await page.evaluate(() => FRASES_DAS_SESSOES.naoEntrouSozinho.chaveNaoConferida), `(11 f) a frase da chave não conferida: ${JSON.stringify(c)}`);
    await page.evaluate(() => { for (const t of document.querySelectorAll("section.tela")) t.hidden = true; $("tela-sessao").hidden = false; });
    // (d) O prazo: a sala que não responde vira falha, com o painel, o ENTRAR e
    //     a frase (o prazo de verdade é de 12 s; aqui, curto), e a pessoa não
    //     entra depois, quando o retrato atrasado enfim chega.
    await page.evaluate(() => { window.__prazoAntes = prazoDaEntradaSozinhaMs; prazoDaEntradaSozinhaMs = 300; });
    await conectou("Olga", "9OOO-AAAA-BBBB-CCCC");
    // O retrato lento (900 ms, o mesmo atraso do passo 5) passa do prazo curto.
    await page.evaluate(() => { window.__atrasar = true; });
    await page.waitForFunction(() => vistaPessoalAberta === window.__nova && !$("ligacao-fora-erro").hidden, null, { timeout: 6000 })
      .catch(async () => assert.fail(`(11 d) o prazo da entrada sozinha não virou falha: ${JSON.stringify(await doConectado())}`));
    c = await doConectado();
    assert.equal(c.erro, await page.evaluate(() => FRASES_DAS_SESSOES.naoEntrouSozinho.prazo), `(11 d) o prazo não diz a frase: ${JSON.stringify(c)}`);
    await foraDaSala("(11 d) o prazo da entrada sozinha", true);
    await page.waitForTimeout(1500);
    c = await doConectado();
    assert.ok(!c.passou.includes("enter_voice_room"), `(11 d) depois do prazo, a pessoa entrou mesmo assim: ${c.passou}`);
    await page.evaluate(() => { prazoDaEntradaSozinhaMs = window.__prazoAntes; window.__atrasar = false; });
    await page.evaluate(() => { window.conferirOAudioDaLigacao = window.__conferirOAudio; });

    // 10. A organização v2 da ligação: sem a coluna intermediária SÓ nesta vista,
    //     a barra com os controles reais, o chat sobreposto acessível, o foco de
    //     voz parado, e o celular.
    await nova("Gabi", "6GGG-AAAA-BBBB-CCCC", true);
    await page.evaluate(() => { window.__gabi = window.__nova; });
    // O servidor primeiro: a conversa dele é a de sempre.
    await page.evaluate(() => verSessao(1));
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor");
    await page.waitForTimeout(500);
    // Desde a 2.0.7 a página larga tem a moldura do Ramal, como o app: no
    // servidor, o perfil fica no pé da coluna (`moldura-so-na-larga.cjs`).
    assert.equal(await page.evaluate(() => $("tela-sessao").dataset.moldura), "ramal", "(10) a página larga está sem a moldura do Ramal");
    for (const [quem, seletor] of Object.entries({
      "criar sala de voz": "#nova-voice_room", "o perfil (no pé da coluna do Ramal)": ".ramal-coluna .ramal-conta",
      "a lista de salas": "#lista-voice_rooms", "a conversa": "#vista-conversa", "o campo de mensagem": "#campo-mensagem",
    })) assert.ok(await visivel(seletor), `(10) no servidor ${quem} (${seletor}) não está visível`);
    for (const seletor of ["#ligacao-chat", "#ligacao-convidar", "#ligacao-convidar-dito", "#ligacao-convidar-link", "#ligacao-desligar", "#ligacao-cabeca"]) {
      assert.ok(!(await visivel(seletor)), `(10) no servidor apareceu ${seletor}`);
    }
    const dialogoNoServidor = await page.evaluate(() => ({ papel: $("vista-conversa").getAttribute("role"), chat: $("tela-sessao").dataset.chat ?? null }));
    assert.deepEqual(dialogoNoServidor, { papel: null, chat: null }, "(10) a conversa do servidor virou diálogo");
    await page.focus("#campo-mensagem");
    let saiu = false;
    for (let i = 0; i < 25 && !saiu; i += 1) {
      await page.keyboard.press("Tab");
      saiu = await page.evaluate(() => !$("vista-conversa").contains(document.activeElement));
    }
    assert.ok(saiu, "(10) o foco ficou preso na conversa do servidor");
    await page.screenshot({ path: path.join(capturas, `v2-servidor-${navegador}-${tam}.png`) });

    // A ligação: a coluna intermediária some, a barra e o cabeçalho aparecem.
    await page.evaluate(() => { window.__foco10 = focoDaPonte; passou.length = 0; anotado.length = 0; });
    await page.evaluate(() => verSessao(window.__gabi));
    await page.waitForFunction(() => vistaPessoalAberta === window.__gabi);
    await page.waitForTimeout(800);
    for (const [quem, seletor] of Object.entries({
      "o cabeçalho": "#ligacao-cabeca", "o nome": "#sessao-ligacao", "o estado": "#ligacao-cabeca-estado",
      "a grade": "#chamada-grade", "o microfone": "#botao-mudo", "a surdez": "#botao-surdo",
      "Ajustes": "#botao-server-sessao", "COMPARTILHAR": "#operador-vista", "CHAT": "#ligacao-chat",
      "CONVIDAR": "#ligacao-convidar", "DESLIGAR": "#ligacao-desligar", "a trilha": "#trilha-sessoes",
    })) assert.ok(await visivel(seletor), `(10) na ligação ${quem} (${seletor}) não está visível`);
    for (const [quem, seletor] of Object.entries({
      "criar sala de voz": "#nova-voice_room", "o perfil do operador": "#operador-quem", "a lista de salas": "#lista-voice_rooms",
      "o roster": "#lista-roster", "a conversa": "#vista-conversa",
      // Sem ninguém compartilhando, sem palco (0.19; ver o passo 2).
      "o palco vazio": "#palco", "a cópia da barra da chamada": "#chamada-controles",
    })) assert.ok(!(await visivel(seletor)), `(10) na ligação ${quem} (${seletor}) ainda aparece`);
    assert.match(await page.textContent("#ligacao-cabeca-estado"), /Na sala de voz/, "(10) o estado da ligação não diz que está na sala");
    // A barra fica embaixo do centro, e o cabeçalho em cima dele.
    const geometria = await page.evaluate(() => {
      const r = (s) => document.querySelector(s).getBoundingClientRect();
      return { cabeca: r("#ligacao-cabeca"), grade: r("#chamada-grade"), mudo: r("#botao-mudo"), desligar: r("#ligacao-desligar"), trilha: r(".trilha"), vw: innerWidth, vh: innerHeight };
    });
    assert.ok(geometria.cabeca.bottom <= geometria.grade.top + 1, "(10) o cabeçalho não está acima da grade");
    assert.ok(geometria.mudo.top >= geometria.grade.bottom - 1 && geometria.desligar.top >= geometria.grade.bottom - 1, "(10) a barra não está abaixo da grade");
    assert.ok(geometria.mudo.left >= geometria.trilha.right - 1, "(10) a barra invadiu o trilho das sessões");
    await page.screenshot({ path: path.join(capturas, `v2-ligacao-${navegador}-${tam}.png`) });

    // A barra chama os comandos reais.
    await page.click("#botao-mudo");
    await page.click("#botao-surdo");
    await page.waitForTimeout(300);
    const daBarra = await page.evaluate(() => passou.slice());
    assert.ok(daBarra.includes("set_muted") && daBarra.includes("set_total_isolation"), `(10) microfone ou surdez não chamaram os comandos reais: ${daBarra}`);
    await page.click("#botao-mudo");
    await page.click("#botao-surdo");

    // O chat: diálogo acessível, envio real, Escape, foco de volta.
    await page.click("#ligacao-chat");
    await page.waitForTimeout(400);
    const aberto = await page.evaluate(() => ({
      papel: $("vista-conversa").getAttribute("role"), modal: $("vista-conversa").getAttribute("aria-modal"),
      foco: document.activeElement?.id, expandido: $("ligacao-chat").getAttribute("aria-expanded"),
    }));
    assert.deepEqual(aberto, { papel: "dialog", modal: "true", foco: "campo-mensagem", expandido: "true" }, `(10) o chat não abriu como diálogo: ${JSON.stringify(aberto)}`);
    assert.ok(await visivel("#vista-conversa") && await visivel("#campo-mensagem") && await visivel("#chamada-grade"), "(10) o painel do chat, ou a grade por trás, não está visível");
    const painel = await page.evaluate(() => { const r = $("vista-conversa").getBoundingClientRect(); return { esq: r.left, dir: r.right, vw: innerWidth }; });
    assert.ok(painel.dir <= painel.vw + 1 && painel.esq >= 0, `(10) o painel do chat passa da janela: ${JSON.stringify(painel)}`);
    await page.fill("#campo-mensagem", "oi da prévia v2");
    await page.keyboard.press("Enter");
    await page.waitForTimeout(500);
    const enviada = await page.evaluate(() => anotado.filter((a) => a.comando === "send_message").map((a) => `${a.sessao}:${a.args?.body}`));
    assert.deepEqual(enviada, ["Gabi:oi da prévia v2"], `(10) o envio do chat não passou pelo caminho real, na sessão da ligação: ${enviada}`);
    for (const tecla of ["Tab", "Shift+Tab"]) {
      for (let i = 0; i < 14; i += 1) {
        await page.keyboard.press(tecla);
        const dentro = await page.evaluate(() => $("vista-conversa").contains(document.activeElement));
        assert.ok(dentro, `(10) o foco escapou do chat com ${tecla} (passo ${i}): ${await page.evaluate(() => document.activeElement?.id)}`);
      }
    }
    await page.screenshot({ path: path.join(capturas, `v2-chat-aberto-${navegador}-${tam}.png`) });
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);
    const fechado = await page.evaluate(() => ({ papel: $("vista-conversa").getAttribute("role"), foco: document.activeElement?.id, chat: $("tela-sessao").dataset.chat ?? null }));
    assert.deepEqual(fechado, { papel: null, foco: "ligacao-chat", chat: null }, `(10) o Escape não fechou o chat devolvendo o foco: ${JSON.stringify(fechado)}`);
    assert.ok(!(await visivel("#vista-conversa")) && await visivel("#chamada-grade"), "(10) fechar o chat deixou a conversa na tela, ou tirou a grade");
    // O chat aberto, e a troca pela trilha: fecha o diálogo, solta o foco, e a volta não o reabre.
    await page.click("#ligacao-chat");
    await page.waitForTimeout(300);
    await page.evaluate(() => verSessao(1));
    await page.waitForFunction(() => $("tela-sessao").dataset.vista === "servidor");
    await page.waitForTimeout(500);
    const aposTroca = await page.evaluate(() => ({ papel: $("vista-conversa").getAttribute("role"), chat: $("tela-sessao").dataset.chat ?? null, modal: $("vista-conversa").getAttribute("aria-modal") }));
    assert.deepEqual(aposTroca, { papel: null, chat: null, modal: null }, `(10) trocar de sessão não fechou o chat: ${JSON.stringify(aposTroca)}`);
    await page.focus("#campo-mensagem");
    let soltou = false;
    for (let i = 0; i < 25 && !soltou; i += 1) {
      await page.keyboard.press("Tab");
      soltou = await page.evaluate(() => !$("vista-conversa").contains(document.activeElement));
    }
    assert.ok(soltou, "(10) o foco continuou preso depois de trocar de sessão");
    await page.evaluate(() => verSessao(window.__gabi));
    await page.waitForFunction(() => vistaPessoalAberta === window.__gabi);
    await page.waitForTimeout(600);
    assert.ok(!(await visivel("#vista-conversa")) && (await page.evaluate(() => $("tela-sessao").dataset.chat ?? null)) === null, "(10) voltar à ligação reabriu o chat sozinho");
    // O foco de voz não migrou em nada disto, e nenhum comando de voz saiu sozinho.
    const fim10 = await page.evaluate(() => ({ foco: focoDaPonte, antes: window.__foco10, passou: passou.slice() }));
    assert.equal(fim10.foco, fim10.antes, "(10) o foco de voz migrou sozinho");
    assert.ok(!fim10.passou.some((c) => ["foco_de_voz", "focar_voz", "enter_voice_room", "leave_voice_room"].includes(c)), `(10) saiu um comando de voz sozinho: ${fim10.passou}`);
    // DESLIGAR, na barra: só esta sessão.
    await page.evaluate(() => { passou.length = 0; anotado.length = 0; });
    await page.click("#ligacao-desligar");
    await page.waitForTimeout(700);
    const aposDesligar = await saidas();
    assert.ok(!aposDesligar.passou.includes("encerrar_a_ligacao"), `(10) DESLIGAR fechou a sala pessoal: ${aposDesligar.passou}`);
    assert.deepEqual(aposDesligar.anotado.filter((c) => /encerrar/.test(c)), ["Gabi:encerrar"], `(10) DESLIGAR tocou noutra sessão: ${aposDesligar.anotado}`);
    assert.ok(aposDesligar.sessoes.includes("Casa do Lago") && !aposDesligar.sessoes.includes("Gabi"), `(10) as outras sessões não continuam: ${aposDesligar.sessoes}`);

    // O celular: uma coluna, sem rolagem lateral, barra e chat dentro da janela.
    await nova("Hana", "7HHH-AAAA-BBBB-CCCC", true);
    await page.evaluate(() => { window.__hana = window.__nova; });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.evaluate(() => verSessao(window.__hana));
    await page.waitForFunction(() => vistaPessoalAberta === window.__hana);
    await page.waitForTimeout(800);
    const celular = await page.evaluate(() => ({ lateral: document.documentElement.scrollWidth > innerWidth + 1, vw: innerWidth }));
    assert.ok(!celular.lateral, "(10) a ligação rola na horizontal no celular");
    for (const [quem, seletor] of Object.entries({ "o cabeçalho": "#ligacao-cabeca", "o microfone": "#botao-mudo", "CHAT": "#ligacao-chat", "DESLIGAR": "#ligacao-desligar", "a grade": "#chamada-grade" })) {
      assert.ok(await visivel(seletor), `(10) no celular ${quem} (${seletor}) não está visível`);
    }
    const caixas = await page.evaluate(() => ["#ligacao-chat", "#ligacao-desligar", "#botao-mudo", "#operador-sair"].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [s, r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight]; }));
    assert.deepEqual(caixas.filter(([, ok]) => !ok), [], `(10) botões da barra fora da janela no celular: ${JSON.stringify(caixas)}`);
    await page.screenshot({ path: path.join(capturas, `v2-ligacao-celular-${navegador}.png`) });
    await page.click("#ligacao-chat");
    await page.waitForTimeout(400);
    const chatCel = await page.evaluate(() => { const r = $("vista-conversa").getBoundingClientRect(); return { esq: r.left, dir: r.right, vw: innerWidth }; });
    assert.ok(chatCel.esq >= -1 && chatCel.dir <= chatCel.vw + 1, `(10) o chat passa da janela no celular: ${JSON.stringify(chatCel)}`);
    await page.screenshot({ path: path.join(capturas, `v2-chat-celular-${navegador}.png`) });
    await page.keyboard.press("Escape");
    await page.setViewportSize(VIEWPORT);
    await page.waitForTimeout(300);
    const repetidos = await page.evaluate(() => {
      const vistos = new Map();
      for (const el of document.querySelectorAll("[id]")) vistos.set(el.id, (vistos.get(el.id) ?? 0) + 1);
      return [...vistos].filter(([, n]) => n > 1).map(([id]) => id);
    });
    assert.deepEqual(repetidos, [], `(10) ids duplicados: ${repetidos}`);

    // ------------------------------------- parte 2: a entrada (Tauri simulado)
    const entrada = await browser.newPage({ viewport: VIEWPORT });
    entrada.on("pageerror", (e) => erros.push(e.message));
    await isolarEncontro(entrada.context(), new URL(url).origin, erros);
    const tabela = respostas({
      meu_codigo: "K9P2-CSM7-NBFR-AYQ3",
      estado_da_sala: { estado: "NoAr", registro: { registro: "Registrado" }, firewall: null },
      amigos: [
        { codigo: "AAAA-BBBB-CCCC-DDDD", nome: "Ana Beatriz de Albuquerque Montenegro Silva", apelido: "ana", visto_em: null, direcao: "recebi", bloqueado: false, amigo: true, alvo: "@AAAA-BBBB-CCCC-DDDD" },
        { codigo: "EEEE-FFFF-GGGG-HHHH", nome: "Beto", apelido: null, visto_em: null, direcao: null, bloqueado: true, amigo: true, alvo: "@EEEE-FFFF-GGGG-HHHH" },
      ],
      contatos_da_agenda: [],
      conhecidos: [
        { alvo: "aurora.exemplo:8383", apelido: "Alex", nome: "Servidor Fictício Aurora", visto_em: Math.floor(Date.now() / 1000) - 7200, icone: null },
        { alvo: "oficina.exemplo:8383", apelido: "Alex", nome: "Oficina de Mods (exemplo)", visto_em: Math.floor(Date.now() / 1000) - 86400 * 3, icone: null },
      ],
      sessoes: null,
    });
    await entrada.addInitScript((t) => {
      window.__sessoesDaEntrada = (lista) => { t.sessoes = lista; };
      window.__cmds = [];
      window.__TAURI__ = {
        core: { invoke: async (cmd) => { window.__cmds.push(cmd); return Object.hasOwn(t, cmd) ? t[cmd] : null; } },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
      };
    }, tabela);
    await entrada.goto(url);
    await entrada.waitForTimeout(900);
    await entrada.evaluate(MEDIDOR);
    const atalho = entrada.locator(".ramal-inicio-coluna .ramal-inicio-amigos");
    assert.ok(await atalho.isVisible());
    assert.ok(await entrada.locator("#boot-amigos").isHidden(), "a lista aparece antes de abrir Amigos");
    await atalho.click();
    const agenda = entrada.locator("#ramal-agenda");
    await agenda.waitFor({ state: "visible" });
    for (const [quem, seletor] of Object.entries({
      "o bloco SEU CÓDIGO": "#boot-codigo",
      "o código": "#boot-codigo-valor",
      "Copiar": "#boot-copiar-codigo",
      "a frase da sala": "#boot-codigo-estado",
      "a lista de AMIGOS": "#boot-amigos",
      "o LIGAR do amigo": "#boot-amigos-lista button",
      "o campo de adicionar": "#boot-amigo-codigo",
    })) {
      assert.ok(await entrada.evaluate((s) => window.__visivel(s), seletor), `na entrada ${quem} (${seletor}) não está visível`);
    }
    const ligares = await entrada.evaluate(() => [...document.querySelectorAll("#boot-amigos-lista button")].map((b) => [b.textContent, b.disabled]));
    assert.ok(ligares.some(([t, d]) => t === "Ligar" && d === true), `o amigo bloqueado pode ser ligado: ${JSON.stringify(ligares)}`);
    assert.ok(ligares.some(([t, d]) => t === "Ligar" && d === false), `o amigo livre não pode ser ligado: ${JSON.stringify(ligares)}`);
    // «Recebendo ligações.» (`FRASES_DA_LIGACAO.codigo.recebendo`, desde a
    // 0.18): a frase curta da sala registrada.
    assert.match(await entrada.evaluate(() => document.getElementById("boot-codigo-estado").textContent), /^Recebendo ligações\.$/, "a sala registrada não diz que recebe");
    const medidas = await entrada.evaluate(() => {
      const caixa = document.querySelector("#ramal-agenda .boot-centro").getBoundingClientRect();
      const cartoes = [...document.querySelectorAll(".amigo-cartao")].map((c) => {
        const cod = c.querySelector(".amigo-codigo");
        const altura = parseFloat(getComputedStyle(cod).lineHeight) || cod.getBoundingClientRect().height;
        const linhasDoCodigo = Math.round(cod.getBoundingClientRect().height / altura);
        const acoes = [...c.querySelectorAll(".amigo-acoes button")].map((b) => b.getBoundingClientRect());
        return {
          linhasDoCodigo,
          acaoFora: acoes.some((r) => r.right > caixa.right + 0.5 || r.left < caixa.left - 0.5),
          // A lista rola, mas a primeira pessoa tem de estar inteira à vista.
          cortada: c === document.querySelector(".amigo-cartao") && acoes.some((r) => r.bottom > c.parentElement.getBoundingClientRect().bottom + 0.5),
          cartaoAlto: c.getBoundingClientRect().height,
          codigoLargura: cod.getBoundingClientRect().width,
        };
      });
      return { cartoes, rolagemX: document.documentElement.scrollWidth > innerWidth + 1, caixaRola: document.querySelector("#ramal-agenda .boot-centro").scrollWidth > document.querySelector("#ramal-agenda .boot-centro").clientWidth + 1 };
    });
    // A captura vem antes das cobranças: quando uma reprova, a imagem fica.
    await entrada.screenshot({ path: path.join(capturas, `entrada-codigo-amigos-${navegador}-${tam}.png`) });
    assert.equal(medidas.cartoes.length, 2, "esperava dois amigos na entrada");
    for (const c of medidas.cartoes) {
      assert.equal(c.linhasDoCodigo, 1, `o código quebrou em ${c.linhasDoCodigo} linhas: ${JSON.stringify(c)}`);
      assert.ok(c.codigoLargura > 120, `o código está espremido: ${c.codigoLargura}px`);
      assert.ok(!c.cortada, `as ações do primeiro amigo estão cortadas pela lista: ${JSON.stringify(c)}`);
      assert.ok(!c.acaoFora,`uma ação do amigo saiu da caixa: ${JSON.stringify(c)}`);
      assert.ok(c.cartaoAlto < 200, `o cartão do amigo ficou enorme: ${c.cartaoAlto}px`);
    }
    assert.ok(!medidas.rolagemX && !medidas.caixaRola, `a entrada rola na horizontal: ${JSON.stringify(medidas)}`);

    await entrada.keyboard.press("Escape");
    await agenda.waitFor({ state: "hidden" });

    // O conteúdo principal e a agenda mantêm a largura útil separadamente.
    const visivelE = (s) => entrada.evaluate((x) => window.__visivel(x), s);
    // Na janela estreita a página rola: leva o elemento à vista antes de medir.
    const visivelNaPagina = (s) => entrada.evaluate((x) => { document.querySelector(x)?.scrollIntoView({ block: "center" }); return window.__visivel(x); }, s);
    const colunas = () => entrada.evaluate(() => [".inicio-conectar", "#boot-servidores", ".inicio-hospedar"].map((c) => {
      const r = document.querySelector(c).getBoundingClientRect();
      return { c, esq: r.left, dir: r.right, topo: r.top, base: r.bottom };
    }));
    const sobrepoe = (a, b) => a.esq < b.dir - 1 && b.esq < a.dir - 1 && a.topo < b.base - 1 && b.topo < a.base - 1;
    for (const [rotulo, largura, altura] of [["1920x1080", 1920, 1080], ["1280x800", 1280, 800], ["1000x760", 1000, 760], ["celular-390x844", 390, 844]]) {
      await entrada.setViewportSize({ width: largura, height: altura });
      await entrada.waitForTimeout(450);
      const cs = await colunas();
      for (let i = 0; i < cs.length; i += 1) for (let j = i + 1; j < cs.length; j += 1) {
        assert.ok(!sobrepoe(cs[i], cs[j]), `(v2 ${rotulo}) as colunas ${cs[i].c} e ${cs[j].c} se sobrepõem: ${JSON.stringify(cs)}`);
      }
      assert.deepEqual(cs.filter(x => x.dir > x.esq).sort((a, b) => a.topo - b.topo).map(x => x.c),
        ["#boot-servidores", ".inicio-conectar", ".inicio-hospedar"],
        `(Ramal ${rotulo}) falta uma seção ou a ordem dessas linhas mudou`);
      const bordas = [];
      for (const c of cs.filter((x) => x.dir - x.esq > 0)) {
        if (!bordas.some((e) => Math.abs(e - c.esq) < 4)) bordas.push(c.esq);
      }
      const lateral = bordas.length;
      assert.equal(lateral, 1, `(Ramal ${rotulo}) as seções perderam o alinhamento: ${JSON.stringify(cs)}`);
      assert.ok(!(await entrada.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)), `(v2 ${rotulo}) a entrada rola na horizontal`);
      for (const [quem, seletor] of Object.entries({
        "a lista de SERVIDORES": "#boot-servidores-lista button", "Entrar": "#botao-conectar",
        "Amigos": ".ramal-inicio-amigos", "Criar um servidor": "#botao-hospedar",
        "o perfil": "#boot-perfil", "Ajustes": "#botao-server",
      })) assert.ok(await visivelNaPagina(seletor), `(v2 ${rotulo}) ${quem} (${seletor}) não está visível`);
      const fora = await entrada.evaluate(() => ["#botao-conectar", "#botao-hospedar", "#boot-perfil", ".ramal-inicio-amigos"].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [s, r.left >= 0 && r.right <= innerWidth]; }).filter(([, ok]) => !ok));
      assert.deepEqual(fora, [], `(v2 ${rotulo}) botões fora da janela: ${JSON.stringify(fora)}`);
      await entrada.screenshot({ path: path.join(capturas, `v2-entrada-${navegador}-${rotulo}.png`) });
      await atalho.click();
      await agenda.waitFor({ state: "visible" });
      for (const seletor of ["#boot-codigo-valor", "#boot-copiar-codigo", "#boot-amigos-lista button", "#boot-amigo-adicionar", "#perfil-receber", ".ramal-contatos summary"]) {
        assert.ok(await visivelNaPagina(seletor), `(Ramal ${rotulo}) ${seletor} fora de Amigos`);
      }
      await agenda.locator(".ramal-contatos summary").focus();
      await entrada.keyboard.press("Enter");
      await agenda.locator(".ramal-contatos[open]").waitFor({ state: "visible", timeout: 3000 });
      await agenda.locator("#perfil-agenda-vazia:visible, .perfil-agenda-linha:visible").first().waitFor({ state: "visible", timeout: 3000 });
      assert.ok(await agenda.evaluate(d => d.scrollWidth <= d.clientWidth + 1), "Amigos rola na horizontal");
      await entrada.keyboard.press("Escape");
      await agenda.waitFor({ state: "hidden" });
      assert.ok(await atalho.evaluate(el => document.activeElement === el), "Amigos não recuperou o foco");
    }
    await entrada.setViewportSize(VIEWPORT);
    await entrada.waitForTimeout(300);

    // Só o centro do editor rola. O perfil não recebe a agenda ou controles de ligação.
    for (const [rotulo, largura, altura] of [["1280", 1280, 800], ["390", 390, 844]]) {
      await entrada.setViewportSize({ width: largura, height: altura });
      await entrada.waitForTimeout(300);
      await entrada.click("#boot-perfil");
      await entrada.waitForTimeout(400);
      const modal = await entrada.evaluate(() => {
        const dentro = (r) => r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight;
        const caixa = document.querySelector("#perfil .nomear-caixa");
        const antes = dentro($("perfil-cancelar").getBoundingClientRect());
        const corpo = document.querySelector("#perfil .perfil-corpo");
        caixa.scrollTop = caixa.scrollHeight;
        corpo.scrollTop = corpo.scrollHeight;
        return {
          caixaDentro: dentro(caixa.getBoundingClientRect()), fecharDentro: antes, fecharDepoisDeRolar: dentro($("perfil-cancelar").getBoundingClientRect()),
          paddingDaCabeca: getComputedStyle(document.querySelector("#perfil .nomear-cabeca")).paddingLeft,
          contatos: $("perfil").querySelectorAll("#perfil-sala, #perfil-agenda, #perfil-receber").length,
          rodapeLivre: document.querySelector("#perfil .perfil-fim").getBoundingClientRect().top >= corpo.getBoundingClientRect().bottom - 1,
          bordaDoPainel: Math.round(document.querySelector("#perfil .perfil-painel").getBoundingClientRect().left),
          bordaDoForm: Math.round(corpo.getBoundingClientRect().left + parseFloat(getComputedStyle(corpo).paddingLeft)),
          direitaDoPainel: Math.round(document.querySelector("#perfil .perfil-painel").getBoundingClientRect().right),
          direitaDoForm: Math.round(corpo.getBoundingClientRect().right - parseFloat(getComputedStyle(corpo).paddingRight)
            - (corpo.offsetWidth - corpo.clientWidth - parseFloat(getComputedStyle(corpo).borderLeftWidth) - parseFloat(getComputedStyle(corpo).borderRightWidth))),
        };
      });
      assert.ok(modal.caixaDentro, `(v2 perfil ${rotulo}) a caixa do perfil passa da janela: ${JSON.stringify(modal)}`);
      assert.ok(modal.fecharDentro && modal.fecharDepoisDeRolar, `(v2 perfil ${rotulo}) a saída (CANCELAR) some ao rolar: ${JSON.stringify(modal)}`);
      assert.equal(modal.contatos, 0, "a agenda ou as ligações apareceram no perfil");
      assert.ok(modal.rodapeLivre, "o rodapé do perfil cobre o formulário");
      assert.ok(Math.abs(modal.bordaDoPainel - modal.bordaDoForm) <= 1 && Math.abs(modal.direitaDoPainel - modal.direitaDoForm) <= 1,
        `(v2 perfil ${rotulo}) painel fora do formulário: ${JSON.stringify(modal)}`);
      assert.ok(parseFloat(modal.paddingDaCabeca) >= 16, `(v2 perfil ${rotulo}) a cabeça do modal tem outro respiro: ${JSON.stringify(modal)}`);
      await entrada.screenshot({ path: path.join(capturas, `v2-perfil-${navegador}-${rotulo}.png`) });
      await entrada.keyboard.press("Escape");
      await entrada.waitForTimeout(250);
      await entrada.evaluate(() => abrirConfirmacao("SAIR DE UM SERVIDOR COM NOME BEM COMPRIDO", "Sair daqui encerra a conversa com o servidor e você precisa entrar de novo. ".repeat(6), "SAIR", () => {}));
      await entrada.waitForTimeout(300);
      const conf = await entrada.evaluate(() => ["#moderar-confirmar", "#moderar-cancelar"].map((s) => {
        const r = document.querySelector(s).getBoundingClientRect();
        return [s, window.__visivel(s) && r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight];
      }));
      assert.deepEqual(conf.filter(([, ok]) => !ok), [], `(v2 confirmação ${rotulo}) ações fora da janela: ${JSON.stringify(conf)}`);
      await entrada.screenshot({ path: path.join(capturas, `v2-confirmacao-${navegador}-${rotulo}.png`) });
      await entrada.click("#moderar-cancelar");
      await entrada.waitForTimeout(250);
    }
    await entrada.setViewportSize(VIEWPORT);
    await entrada.waitForTimeout(300);

    // Nenhuma presença: só informação real (sem «online», «ativo», «disponível»).
    const presenca = await entrada.evaluate(() => /\bonline\b|\bativo\b|disponível|visto agora/i.test(document.getElementById("tela-boot").innerText));
    assert.ok(!presenca, "(v2) a entrada escreve presença que o produto não tem");

    // Os botões chamam os handlers reais.
    await entrada.evaluate(() => { window.__cmds.length = 0; });
    await entrada.click("#botao-conectar");
    await entrada.waitForTimeout(250);
    assert.ok(await visivelE("#servidores-endereco"), "(v2) CONECTAR não abriu o diálogo real");
    await entrada.keyboard.press("Escape");
    await entrada.waitForTimeout(200);
    await entrada.click("#boot-perfil");
    await entrada.waitForTimeout(250);
    assert.ok(await visivelE("#perfil"), "(v2) o PERFIL não abriu o diálogo real");
    await entrada.keyboard.press("Escape");
    await entrada.waitForTimeout(200);
    await entrada.evaluate(() => { window.__cmds.length = 0; });
    await entrada.click("#boot-servidores-lista button.servidor-linha");
    await entrada.waitForTimeout(500);
    const daLinha = await entrada.evaluate(() => window.__cmds.slice());
    assert.ok(daLinha.includes("conferir_esta_versao") || daLinha.includes("connect"), `(v2) a linha do servidor não chegou ao connect real: ${daLinha}`);
    await entrada.evaluate(() => { for (const t of document.querySelectorAll("section.tela")) t.hidden = true; document.getElementById("tela-boot").hidden = false; });
    await entrada.evaluate(() => { window.__cmds.length = 0; });
    await entrada.click("#botao-hospedar");
    await entrada.waitForTimeout(500);
    const dohospedar = await entrada.evaluate(() => window.__cmds.slice());
    assert.ok(dohospedar.includes("meu_servidor"), `(v2) Criar um servidor não acionou a hospedagem: ${dohospedar}`);
    await entrada.evaluate(() => { for (const t of document.querySelectorAll("section.tela")) t.hidden = true; document.getElementById("tela-boot").hidden = false; });
    await entrada.waitForTimeout(300);

    // O movimento: a entrada chega com uma animação curta, uma vez; sem ela sob
    // `prefers-reduced-motion` e com a voz aberta.
    // A lista de servidores e Amigos agora se alternam. O WebKit só
    // recalcula o estilo de cada painel enquanto ele está à vista.
    const animacao = (seletor) => entrada.locator(seletor).evaluate(painel => {
      if (!painel.getClientRects().length) throw new Error(painel.className + " não aparece");
      const estilo = getComputedStyle(painel);
      return [estilo.animationName, estilo.animationIterationCount, estilo.animationDuration];
    });
    const movimento = async () => {
      await entrada.locator(".ramal-inicio-casa").click();
      const servidores = await animacao(".boot-esq");
      await atalho.click();
      await agenda.waitFor({ state: "visible" });
      const contatos = await animacao("#ramal-agenda .boot-centro");
      await entrada.keyboard.press("Escape");
      await agenda.waitFor({ state: "hidden" });
      return [servidores, contatos];
    };
    const chega = ["entrada-chega", "1", "0.24s"];
    // Amigos abre sobre a tela atual sem repetir a animação da entrada.
    const modal = ["none", "1", "0s"];
    assert.deepEqual(await movimento(), [chega, modal], "(v2) a animação de entrada não é curta e única");
    await entrada.emulateMedia({ reducedMotion: "reduce" });
    await entrada.waitForFunction(() => matchMedia("(prefers-reduced-motion: reduce)").matches);
    const nomes = async () => (await movimento()).map(([nome]) => nome);
    assert.deepEqual(await nomes(), ["none", "none"], "(v2) a animação continua com prefers-reduced-motion");
    await entrada.emulateMedia({ reducedMotion: "no-preference" });
    await entrada.waitForFunction(() => !matchMedia("(prefers-reduced-motion: reduce)").matches);
    assert.deepEqual(await movimento(), [chega, modal], "(v2) o movimento não voltou à preferência normal");
    // O relógio lê a voz da ponte durante os dois cliques. Dê a ele a mesma sessão.
    await entrada.evaluate(async () => {
      window.__sessoesDaEntrada([{
        carimbo: { sessao: 1, geracao: 1 }, nome: "Oficina", endereco: "oficina.exemplo:8383",
        foco_de_voz: true, na_sala_de_voz: true, na_vista: false, enlace: "online",
      }]);
      await recarregarSessoes();
    });
    await entrada.waitForSelector('html[data-voz-aberta="sim"]');
    assert.deepEqual(await nomes(), ["none", "none"], "(v2) a animação continua com a voz aberta");
    await entrada.evaluate(async () => { window.__sessoesDaEntrada(null); await recarregarSessoes(); });
    await entrada.waitForSelector('html[data-voz-aberta="nao"]');
    const repetidosE = await entrada.evaluate(() => {
      const vistos = new Map();
      for (const el of document.querySelectorAll("[id]")) vistos.set(el.id, (vistos.get(el.id) ?? 0) + 1);
      return [...vistos].filter(([, n]) => n > 1).map(([id]) => id);
    });
    assert.deepEqual(repetidosE, [], `(v2) ids duplicados na entrada: ${repetidosE}`);

    assert.deepEqual(erros, [], `erros de página: ${erros}`);
    console.log(`ok: vista pessoal e entrada medidas em ${navegador} (${VIEWPORT.width}×${VIEWPORT.height}); capturas em ${capturas}`);
  } finally {
    await browser.close();
    server.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
