// O texto da sessão sob um tema claro, com o contraste **computado** pelo
// navegador, e não o que a validação do tema calcula.
//
// # Por que esta bancada existe
//
// Medido pela F8 e conferido pela F3 em 09/10/2026: com um tema claro que a
// própria validação aceita (`oTextoAlcancaOFundo()` devolve `true`), o corpo
// das mensagens do desktop saía em `rgb(234,227,207)` sobre `rgb(242,236,224)`,
// 1,09:1, e o SAIR DA SALA da barra do operador a 1,04:1. O `body` resolve
// `color: var(--seele-osso)` com o valor da raiz, o tema redefine o token em
// `#tela-sessao`, abaixo dele, e quem não declara cor herda a já resolvida. A
// validação passava e a tela não acompanhava — e o defeito estava na 0.15.1
// publicada, igual.
//
// # O que ela mede
//
// Três lugares que herdavam a cor resolvida acima de `#tela-sessao` — o corpo de
// uma mensagem, o SAIR DA SALA e o nome de uma pessoa no roster — e dois em cor
// de estado, que o produto deriva do tema (tarefa 17e do plano da F3): o número
// da sincronia, em fósforo, e o nome de quem usa, no azul. Cada um precisa de
// 4,5:1 contra o primeiro fundo opaco acima dele.
//
// **E o mesmo, por região** (achado da F8, 10/10; tarefa 17i, item 3, da F3).
// Um tema que pinta uma região clara escreve os tokens dela no contêiner do
// produto; quem está dentro e não declara cor herda a de `#tela-sessao`, já
// resolvida — medido pela F8 no `operador.barra`: um texto de contribuição a
// 1,09:1. Aqui, cada região de `REGIOES_DO_TEMA`, uma de cada vez, com um tema
// claro só nela: uma sonda de texto sem cor própria em cada contêiner, contra o
// primeiro fundo opaco acima dela.
//
// Rodar:  node apps/seele-app/bancada/tema-claro-legivel.cjs

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const chromium = require("./playwright.cjs").chromium();

/** Um tema claro completo, de seis cores, que a validação aceita. */
const TEMA_CLARO = {
  fundo: "#f2ece0",
  painel: "#e6dfd0",
  texto: "#12100e",
  apagado: "#5a5148",
  acento: "#8a4a00",
  borda: "#b8ad9c",
};

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    page.on("pageerror", (erro) => {
      throw erro;
    });
    await page.addInitScript(
      (table) => {
        window.testTable = table;
        window.__TAURI__ = {
          core: { invoke: async (cmd) => (Object.hasOwn(table, cmd) ? table[cmd] : null) },
          event: { listen: async () => () => {} },
          window: {
            getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }),
          },
        };
      },
      respostas({
        snapshot: null,
        microfones: [],
        saidas: [],
        pacotes_no_cache: [],
        aceites_de_mods: [],
        limite_da_mensagem: 4096,
        previas_consentidas: [],
        som_da_tela: { volume: 1, calada: false },
        exclusao_do_som_da_captura: "Excluido",
      }),
    );
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate((r) => {
      // O MUDO laranja mora em quem está mudo **dentro** da chamada: desde a
      // 2.0.7, quem está «Disponível» (o Rafa do retrato, mudo e fora das
      // salas) não leva selo de microfone. A Lia, na sala, fica muda aqui.
      for (const lia of [r.voice_rooms[0].people[1], r.presentes[1]]) lia.muted = true;
      window.testTable.snapshot = r;
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(r);
    }, retrato());
    await page.waitForSelector(".mensagens .corpo");

    const porRegiao = await page.evaluate((tema) => {
      // `color(srgb r g b / a)`, que o `color-mix` da 0.19 devolve, vem em 0–1:
      // lido como `rgb()`, um fundo claro virava quase negro e o contraste mentia.
      const rgb = (s) => {
        const n = (s.match(/[\d.]+/g) || []).map(Number);
        return s.startsWith("color(srgb") ? n.map((v, i) => (i < 3 ? v * 255 : v)) : n;
      };
      const lum = ([r, g, b]) =>
        [r, g, b]
          .map((c) => {
            const v = c / 255;
            return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
          })
          .reduce((a, c, i) => a + c * [0.2126, 0.7152, 0.0722][i], 0);
      const razao = (a, b) => {
        const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
        return (x + 0.05) / (y + 0.05);
      };
      const fundoDe = (el) => {
        for (let n = el; n && n !== document.documentElement; n = n.parentElement) {
          const c = rgb(getComputedStyle(n).backgroundColor);
          if (c.length >= 3 && (c.length < 4 || c[3] > 0.5)) return c.slice(0, 3);
        }
        return rgb(getComputedStyle(document.body).backgroundColor).slice(0, 3);
      };
      const daRegiao = {
        fundo: tema.fundo,
        texto: tema.texto,
        apagado: tema.apagado,
        acento: tema.acento,
        borda: tema.borda,
      };
      // O fundo de cada contêiner sem tema nenhum, para o caso da região que
      // só muda o `texto`.
      const fundoProprio = (seletor) => {
        const no = document.querySelector(`#tela-sessao ${seletor}`);
        return no ? getComputedStyle(no).backgroundColor : null;
      };
      const semTema = Object.fromEntries(
        Object.values(REGIOES_DO_TEMA).flat().map((seletor) => [seletor, fundoProprio(seletor)]),
      );
      const saida = [];
      const soTexto = [];
      for (const [regiao, seletores] of Object.entries(REGIOES_DO_TEMA)) {
        // **Só o `texto`, claro**, que a validação aceita sobre o fundo da
        // sessão: nenhum contêiner troca de fundo.
        aplicarOTemaDoServidor({
          mod_id: "seele/estilo",
          valores: JSON.stringify({ regioes: { [regiao]: { texto: "#f4efe6" } } }),
        });
        try {
          for (const seletor of seletores) {
            soTexto.push({ regiao, seletor, antes: semTema[seletor], depois: fundoProprio(seletor) });
          }
        } finally {
          aplicarOTemaDoServidor(null);
        }
        aplicarOTemaDoServidor({
          mod_id: "seele/estilo",
          valores: JSON.stringify({ regioes: { [regiao]: daRegiao } }),
        });
        try {
          for (const seletor of seletores) {
            const conteiner = document.querySelector(`#tela-sessao ${seletor}`);
            if (!conteiner) {
              saida.push({ regiao, seletor, achado: false });
              continue;
            }
            const sonda = document.createElement("span");
            sonda.textContent = "texto de uma contribuição";
            conteiner.append(sonda);
            const cor = rgb(getComputedStyle(sonda).color).slice(0, 3);
            const fundo = fundoDe(sonda);
            sonda.remove();
            saida.push({
              regiao,
              seletor,
              achado: true,
              cor: `rgb(${cor.join(",")})`,
              fundo: `rgb(${fundo.join(",")})`,
              razao: Number(razao(cor, fundo).toFixed(2)),
            });
          }
        } finally {
          aplicarOTemaDoServidor(null);
        }
      }
      // A pergunta da orquestradora (10/10): uma região só com `texto` escuro,
      // sem `fundo`, contra qual fundo a validação mede? Aplicada, ela deixaria
      // o texto escuro sobre o fundo escuro da sessão.
      aplicarOTemaDoServidor({
        mod_id: "seele/estilo",
        valores: JSON.stringify({ regioes: { "pessoas.lista": { texto: tema.texto } } }),
      });
      const escuroSemFundo = document.querySelector("#tela-sessao .painel-pessoas").style.getPropertyValue("--seele-osso");
      aplicarOTemaDoServidor(null);
      return { saida, soTexto, escuroSemFundo };
    }, TEMA_CLARO);
    const { saida: medidasPorRegiao, soTexto, escuroSemFundo } = porRegiao;
    const regioesMedidas = new Set(medidasPorRegiao.map((m) => m.regiao));
    assert.equal(regioesMedidas.size, 8, `as regiões medidas não são as oito: ${[...regioesMedidas]}`);
    const ilegiveis = medidasPorRegiao.filter((m) => !m.achado || m.razao < 4.5);
    assert.deepEqual(
      ilegiveis,
      [],
      "sob um tema claro só na região, um texto sem cor própria no contêiner dela não alcança 4,5:1 " +
        "(a cor foi resolvida acima do contêiner, onde a região não chega, ou o contêiner não pinta o fundo dela)",
    );
    // Com `fundo` declarado, cada contêiner pinta o fundo da região.
    const semOFundo = medidasPorRegiao.filter((m) => m.fundo !== "rgb(242,236,224)");
    assert.deepEqual(semOFundo, [], "um contêiner não pinta o fundo que a região declarou");
    // Com só o `texto`, nenhum contêiner troca de fundo.
    const trocaram = soTexto.filter((m) => m.antes !== m.depois);
    assert.deepEqual(trocaram, [], "uma região que só muda o texto trocou o fundo de um contêiner");
    console.log("texto escuro sem fundo, na região:", escuroSemFundo === "" ? "recusado" : `aplicado (${escuroSemFundo})`);

    const medido = await page.evaluate((tema) => {
      aplicarOTemaDoMod("seele/estilo", tema);
      // `color(srgb r g b / a)`, que o `color-mix` da 0.19 devolve, vem em 0–1:
      // lido como `rgb()`, um fundo claro virava quase negro e o contraste mentia.
      const rgb = (s) => {
        const n = (s.match(/[\d.]+/g) || []).map(Number);
        return s.startsWith("color(srgb") ? n.map((v, i) => (i < 3 ? v * 255 : v)) : n;
      };
      const lum = ([r, g, b]) =>
        [r, g, b]
          .map((c) => {
            const v = c / 255;
            return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
          })
          .reduce((a, c, i) => a + c * [0.2126, 0.7152, 0.0722][i], 0);
      const razao = (a, b) => {
        const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
        return (x + 0.05) / (y + 0.05);
      };
      const fundoDe = (el) => {
        for (let n = el; n && n !== document.documentElement; n = n.parentElement) {
          const c = rgb(getComputedStyle(n).backgroundColor);
          if (c.length >= 3 && (c.length < 4 || c[3] > 0.5)) return c.slice(0, 3);
        }
        return rgb(getComputedStyle(document.body).backgroundColor).slice(0, 3);
      };
      const medir = (seletor, piso = 4.5) => {
        const el = document.querySelector(seletor);
        if (!el) return { seletor, achado: false, piso };
        const cor = getComputedStyle(el).color;
        const fundo = fundoDe(el);
        return {
          seletor,
          achado: true,
          piso,
          cor,
          fundo: `rgb(${fundo.join(",")})`,
          razao: Number(razao(rgb(cor).slice(0, 3), fundo).toFixed(2)),
        };
      };
      return {
        legivel: oTemaAlcancaOsPisos(),
        lugares: [
          medir(".mensagens .corpo"),
          medir("#operador-sair"),
          medir(".roster .pessoa-nome"),
          // As cores de estado, derivadas do tema (tarefa 17e): a pastilha de
          // estado da pessoa (o número da sincronia saiu da linha na 0.19), e o
          // nome de quem usa, no azul. **Cada estado pelo piso dele**: o MUDO
          // (laranja) no de texto; o EM ESCUTA é o apagado secundário, que o
          // contrato deriva a 3:1 (`tema.derivados-pelo-produto`), e não um
          // estado colorido — medir só a primeira pastilha media ele, e nunca
          // uma cor de estado.
          medir('.roster .pastilha[data-estado="at"]'),
          medir('.roster .pastilha[data-estado="escuta"]', 3),
          medir("#operador-nome"),
        ],
      };
    }, TEMA_CLARO);

    assert.equal(medido.legivel, true, "a validação recusou o tema claro de teste");
    for (const lugar of medido.lugares) {
      assert.ok(lugar.achado, `«${lugar.seletor}» não está na sessão desenhada`);
      assert.ok(
        lugar.razao >= lugar.piso,
        `«${lugar.seletor}» sai a ${lugar.razao}:1 (piso ${lugar.piso}) sob o tema claro (${lugar.cor} sobre ` +
          `${lugar.fundo}): a cor foi resolvida acima de #tela-sessao, onde o tema não chega`,
      );
    }
    // **A sala aberta** (`tema.conferencia`, «contraste em todos os pares que o
    // produto desenha»; a auditoria do v6, tabela 8, 8:78): a ocupação e os
    // nomes de quem está dentro saíam no `--seele-osso-apagado`, que não muda
    // com o tema, sobre o preenchimento da sala, derivado do acento — 2,85:1
    // sob o papel, que passa nos pares. Achado por uma varredura do contraste
    // computado de todo texto à vista; decidido pela orquestradora (D-api-10):
    // um token que acompanha o tema e alcança o preenchimento. Sob os três
    // temas que passam nos pares, e sem tema, os dois acima de 3:1 (o piso do
    // apagado) sobre o fundo de verdade, e com a cor mudando com o tema.
    const TEMAS_DA_SALA = {
      claro: TEMA_CLARO,
      papel: { fundo: "#12100e", painel: "#1b1815", texto: "#f2ece0", apagado: "#a2988a", acento: "#c9a227", borda: "#4a423a" },
      profundo: { fundo: "#03060b", painel: "#081019", texto: "#dbe7f2", apagado: "#7e94ab", acento: "#38bdf8", borda: "#1f3347" },
    };
    const daSala = await page.evaluate(async (temas) => {
      const rgba = (c) => { const n = (c.match(/[\d.]+/g) || []).map(Number); return c.startsWith("color(srgb") ? n.map((v, i) => (i < 3 ? v * 255 : v)) : n; };
      const lum = ([a, b, c]) => [a, b, c].map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; })
        .reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
      const fundoDe = (e) => { for (let n = e; n; n = n.parentElement) { const c = rgba(getComputedStyle(n).backgroundColor); if (c.length >= 3 && (c.length < 4 || c[3] >= 0.99)) return c; } return [0, 0, 0]; };
      const medir = () => {
        const sala = document.querySelector("#lista-voice_rooms .voice_room.aberto");
        if (!sala) return null;
        // O contador da sala (era a ocupação «2/8»; desde a fidelidade ao
        // protótipo da 2.0, o número de pessoas no item da sala).
        return [".voice_room-conta", ".voice_room-pessoa-nome"].map((seletor) => {
          const el = sala.querySelector(seletor);
          if (!el) return { seletor, razao: null };
          const cor = rgba(getComputedStyle(el).color);
          const [x, y] = [lum(cor), lum(fundoDe(el))].sort((m, n) => n - m);
          return { seletor, razao: Number(((x + 0.05) / (y + 0.05)).toFixed(2)), cor: getComputedStyle(el).color };
        });
      };
      const medidas = { sem: medir() };
      for (const [nome, tema] of Object.entries(temas)) {
        temaDosMods.set("sala", tema);
        escreverOTemaDaSessao();
        await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
        medidas[nome] = { pares: paresDoTemaAbaixoDoPiso(), lugares: medir() };
        temaDosMods.delete("sala");
        escreverOTemaDaSessao();
      }
      return medidas;
    }, TEMAS_DA_SALA);
    assert.ok(daSala.sem && daSala.sem.every((m) => m.razao !== null), `a sala aberta não está desenhada: ${JSON.stringify(daSala)}`);
    for (const m of daSala.sem) assert.ok(m.razao >= 3, `sem tema, ${m.seletor} da sala aberta sai a ${m.razao}:1`);
    for (const nome of Object.keys(TEMAS_DA_SALA)) {
      const { pares, lugares } = daSala[nome];
      assert.deepEqual(pares, [], `o tema ${nome} não passa nos pares, e o caso não mede o que diz: ${JSON.stringify(pares)}`);
      for (const m of lugares) {
        assert.ok(m.razao >= 3, `sob o tema ${nome}, ${m.seletor} da sala aberta sai a ${m.razao}:1 (${m.cor}), abaixo do piso de 3:1`);
      }
    }
    assert.notEqual(daSala.papel.lugares[1].cor, daSala.profundo.lugares[1].cor,
      `os nomes da sala aberta têm a mesma cor sob o papel e o profundo (${daSala.papel.lugares[1].cor}): não acompanham o tema`);

    // **O servidor aberto na coluna da esquerda, nos dois temas do SEELE.** A
    // sigla fica sobre a placa (`::before`), e o nome (`::after`), sobre a cor
    // da ação. No Escuro da 2.0.8, os dois tinham trocado de cor entre si, e
    // nenhum se lia.
    const daColuna = await page.evaluate(async () => {
      const raiz = document.documentElement;
      // Sem tema de servidor: aqui valem só as cores do SEELE.
      temaDosMods.clear();
      escreverOTemaDaSessao();
      const antes = raiz.dataset.tema;
      const rgb = (s) => { const n = (s.match(/[\d.]+/g) || []).map(Number); return s.startsWith("color(srgb") ? n.map((v) => v * 255) : n; };
      const lum = (c) => c.slice(0, 3).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; })
        .reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
      const razao = (a, b) => { const [x, y] = [lum(rgb(a)), lum(rgb(b))].sort((m, n) => n - m); return Number(((x + 0.05) / (y + 0.05)).toFixed(2)); };
      const medidas = [];
      for (const tema of ["escuro", "claro"]) {
        raiz.dataset.tema = tema;
        await new Promise((ok) => setTimeout(ok, 400)); // as transições de cor
        const botao = document.querySelector(".ramal-servidores .trilha-atual");
        if (!botao) return null;
        const [b, placa, nome] = [getComputedStyle(botao), getComputedStyle(botao, "::before"), getComputedStyle(botao, "::after")];
        medidas.push({ tema, oQue: "a sigla", razao: razao(b.color, placa.backgroundColor) });
        medidas.push({ tema, oQue: "o nome", razao: razao(nome.color, b.backgroundColor) });
      }
      if (antes === undefined) delete raiz.dataset.tema; else raiz.dataset.tema = antes;
      return medidas;
    });
    assert.ok(daColuna, "o servidor aberto não está na coluna da esquerda");
    for (const m of daColuna) assert.ok(m.razao >= 4.5, `no ${m.tema}, ${m.oQue} do servidor aberto sai a ${m.razao}:1`);

    // **O andamento e o erro da entrada** (2.0.9): no Claro saíam a 1,62:1 e a
    // 2,64:1. E todo outro texto à vista nela, com os dois escritos.
    const daEntrada = await page.evaluate(() => {
      const rgba = (c) => { const n = (c.match(/[\d.]+/g) || []).map(Number); return c.startsWith("color(srgb") ? n.map((v, i) => (i < 3 ? v * 255 : v)) : n; };
      const lum = (c) => rgba(c).slice(0, 3).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; })
        .reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
      const opaco = (c) => { const n = rgba(c); return n.length < 4 || n[3] >= 0.99; };
      const raiz = document.documentElement, antes = raiz.dataset.tema;
      const avisos = [["boot-etapa", "Conectando…"], ["boot-erro", "Não foi possível conectar."]].map(([id, texto]) => {
        const no = document.getElementById(id), era = [no.hidden, no.textContent];
        no.hidden = false;
        no.textContent = texto;
        return [no, era];
      });
      const telas = [...document.querySelectorAll("section.tela")].map((tela) => [tela, tela.hidden]);
      for (const [tela] of telas) tela.hidden = tela.id !== "tela-boot";
      const medidas = [];
      for (const tema of ["claro", "escuro"]) {
        raiz.dataset.tema = tema;
        for (const no of document.querySelectorAll("#tela-boot *")) {
          const estilo = getComputedStyle(no);
          if (!no.checkVisibility() || parseFloat(estilo.opacity) < 1 || estilo.clipPath === "inset(50%)"
            || ![...no.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
          let fundo = no;
          while (fundo && !opaco(getComputedStyle(fundo).backgroundColor)) fundo = fundo.parentElement;
          const [x, y] = [lum(estilo.color), lum(getComputedStyle(fundo ?? raiz).backgroundColor)].sort((m, n) => n - m);
          medidas.push({ tema, oQue: no.id || String(no.className) || no.tagName, texto: no.textContent.trim().slice(0, 30), razao: Number(((x + 0.05) / (y + 0.05)).toFixed(2)) });
        }
      }
      for (const [no, [escondido, texto]] of avisos) { no.hidden = escondido; no.textContent = texto; }
      for (const [tela, escondida] of telas) tela.hidden = escondida;
      if (antes === undefined) delete raiz.dataset.tema; else raiz.dataset.tema = antes;
      return medidas;
    });
    for (const id of ["boot-etapa", "boot-erro"]) assert.equal(daEntrada.filter((m) => m.oQue === id).length, 2, `${id} não foi medido nos dois temas`);
    assert.deepEqual(daEntrada.filter((m) => m.razao < 4.5), [], "texto da entrada abaixo de 4,5:1");

    console.log(
      "tema claro legível:",
      medido.lugares.map((l) => `${l.seletor} ${l.razao}:1`).join(" · "),
      "· por região:",
      medidasPorRegiao.map((m) => `${m.regiao} ${m.seletor} ${m.razao}:1`).join(" · "),
    );
  } finally {
    await browser.close();
    server.close();
  }
})().catch((erro) => {
  console.error(erro.message ?? erro);
  process.exit(1);
});
