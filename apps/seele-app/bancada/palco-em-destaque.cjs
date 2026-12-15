// **O palco da chamada** (pedido do dono em 05/12/2026, app 2.0.4 no Mac, no
// servidor cego Saguadins da VPS: «Ele cria um card para o que está
// acontecendo, mas eu não consigo pôr em tela cheia, como no Discord, que eu
// clico e ele fica em evidência»), e os três defeitos da mesma captura.
//
// A UI é a real (`ui/` como está, com a CSP do produto) e o VÍDEO É DE VERDADE:
//
//   - a tela de outra pessoa é um canvas animado, codificado em H.264 (Annex-B)
//     por um `VideoEncoder` da própria página e entregue como o núcleo entrega
//     (`ScreenOpened` e um `ScreenFrame` por quadro, em base64): quem desenha é
//     o `VideoDecoder` real do `palco-imagem.js`;
//   - a própria câmera é a câmera falsa do Chromium
//     (`--use-fake-device-for-media-stream`); no WebKit, que não a oferece sem
//     pergunta, uma `captureStream` de um canvas animado.
//
// A ponte é um dublê do aplicativo (`invoke` anota e responde; `tela_cheia`,
// na variante «navegador», chama a Fullscreen API como a `ponte-web.js`).
//
// # O que ela prende
//
//  1. **A grade usa o espaço**: com 1, 2, 4 e 9 pessoas (e com a própria câmera
//     e uma tela no ar), todos os quadros têm o mesmo tamanho, em 16:9, dentro
//     da grade, centrados, e ocupam boa parte dela — e não um canto.
//  2. **Defeito (a)**: com a própria câmera ligada, nenhum «Ninguém está
//     compartilhando a tela» aparece, e a câmera é o vídeo do cartão de quem
//     usa — **um cartão por pessoa**: quem usa aparece uma vez só.
//  3. **Defeito (b)**: o cartão de quem ligou a câmera diz «câmera ligada» (e
//     não «compartilhando a tela»), com o COMPARTILHAR TELA apagado — coerente.
//  4. **Defeito (c)**: quem chega com a base do nome vazia (o `#TAG` sozinho,
//     como o servidor mandava) aparece como «Pessoa sem nome» no cartão, na
//     frase de quem fala e no aviso de internet instável; nenhum buraco.
//  5. **O palco**: a tela de alguém entra no palco sozinha quando começa (uma
//     vez); «Ver todos na sala» desfaz e ela não volta sozinha; clicar na
//     própria câmera a põe no palco; clicar num quadro da faixa troca; o
//     Escape volta à grade sem fechar a chamada; clicar na câmera de outra
//     pessoa troca a imagem (larga uma, assiste a outra) e a põe no palco.
//  6. **A tela cheia**: o TELA CHEIA do quadro em destaque e o duplo clique
//     abrem a imagem na janela inteira (no app, `tela_cheia` pede a janela em
//     tela cheia; no navegador, a Fullscreen API de verdade), e o Escape sai.
//     Vale para a tela de outra pessoa e para a própria câmera.
//  7. **O palco toma a proporção do vídeo** (contain, centrado: nada de
//     faixas vazias dentro do quadro); na faixa, todos da mesma altura, o nome
//     inteiro e o rótulo na metade de baixo (sem cobrir o rosto); a câmera de
//     outra pessoa no palco é o cartão dela (o da grade sai, o rótulo é o
//     nome); e os botões por cima do vídeo só aparecem com o ponteiro em cima.
//
// **No painel da sala do Ramal** (2.0.7, marco 4, decisão do Leif: «o
// protótipo manda») a chamada aberta é um palco e, embaixo, a fila de nomes em
// pílulas. Só ali, as afirmações de 16:9, de tamanhos iguais, de ocupação e da
// faixa ao lado do palco dão lugar às do palco e da fila (`oPalcoDoRamal`,
// `aFilaDoRamal`); o «Ver todos na sala» do quadro não existe ali (a imagem é
// sempre o palco: desfaz-se pelo Escape), e o TELA CHEIA é o do cabeçalho do
// painel, o único. O que elas protegem continua: ninguém some, o nome
// inteiro, a tela assistida com os controles, a imagem inteira (contain), a
// tela cheia cobrindo a janela. Na janela estreita (1024) tudo é como antes.
//
// Em Chromium (o navegador e o WebView2 do Windows) e em WebKit (o WKWebView do
// macOS). Com `SEELE_PREVIEW_DIR`, grava as capturas em 1440 e 1024.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/palco-em-destaque.cjs

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

const CAPTURAS = process.env.SEELE_PREVIEW_DIR || null;
if (CAPTURAS) fs.mkdirSync(CAPTURAS, { recursive: true });

const NOMES = ["Cria de GRU", "Bia", "Ravi", "Teo", "Lia", "Nina", "Caio", "Duda", "Gabi"];
const pessoa = (id, nickname, extra = {}) => ({
  id, nickname, speaking: false, muted: false, total_isolation: false,
  signal: 92, sync_band: "Nominal", is_self: false, ...extra,
});

/**
 * O retrato de uma sala com `n` pessoas (a primeira é quem olha). `camera`: a
 * própria câmera no ar (tela 7). `tela`: Bia compartilha a tela (5), assistida.
 * `cameraDeOutro`: Ravi com a câmera ligada (6), não assistida. `semNome`: Bia
 * chega com a base vazia e o alias `#K3ZQ`, falando e com a internet instável
 * (a captura do dono).
 */
function cena({ n, camera = false, tela = false, cameraDeOutro = false, semNome = false }) {
  const people = NOMES.slice(0, n).map((nome, i) => pessoa(i + 1, nome, { is_self: i === 0 }));
  const identidades = {};
  if (semNome && n >= 2) {
    people[1] = { ...people[1], nickname: "#K3ZQ", speaking: true };
    people[0] = { ...people[0], speaking: true };
    identidades["2"] = ["", "K3ZQ"];
  }
  const transmissoes = [];
  if (camera) transmissoes.push({ tela: 7, de: 1, e_minha: true, espectadores: n - 1, parada: null, assistida: false });
  if (tela) transmissoes.push({ tela: 5, de: 2, e_minha: false, espectadores: n - 1, parada: null, assistida: true });
  if (cameraDeOutro) transmissoes.push({ tela: 6, de: 3, e_minha: false, espectadores: 0, parada: null, assistida: false });
  return retrato({
    voice_rooms: [{ id: 1, name: "SALA 1", limit: 12, password_required: false, occupied_by_us: true, channel: 1, people, sync: null }],
    presentes: people,
    identidades_apresentadas: identidades,
    tela: tela ? { tela: 5, de: 2, e_minha: false, espectadores: n - 1, parada: null, pedido: null } : null,
    minha_transmissao: camera ? { tela: 7, de: 1, espectadores: n - 1, parada: null, pedido: null } : null,
    transmissoes,
    qualidade: semNome
      ? { aviso: { lado: "DeAlguem", pessoa: 2 }, pessoas: [{ id: 2, faixa: "Degraded", instavel: true }] }
      : null,
  });
}

async function abrir(navegador, servidor, motor, opcoes, { largura = 1440, altura = 900, navegadorDeVerdade = false } = {}) {
  const contexto = await navegador.newContext({ viewport: { width: largura, height: altura } });
  const pagina = await contexto.newPage();
  const erros = [];
  pagina.on("pageerror", (e) => erros.push(e.message));
  if (process.argv.includes("--depurar")) pagina.on("console", (m) => console.log(`[${motor}] ${m.type()}: ${m.text()}`));
  const r = cena(opcoes);
  await pagina.addInitScript(({ tabela, navegadorDeVerdade }) => {
    window.testTable = tabela;
    window.chamadas = [];
    window.ouvintes = [];
    window.__TAURI__ = {
      core: {
        invoke: async (cmd, args) => {
          chamadas.push([cmd, args ?? null]);
          if (cmd === "pedir_quadro_chave") window.pedirChave?.();
          // No navegador, a ponte pede a tela cheia à Fullscreen API
          // (`ponte-web.js`, `tela_cheia`); no app, o Rust põe a janela.
          if (cmd === "tela_cheia" && navegadorDeVerdade) return trocarTelaCheiaDoNavegador(args.ligada);
          if (cmd === "snapshot") return testTable.snapshot;
          return testTable[cmd] ?? null;
        },
      },
      event: { listen: async (nome, fn) => { if (nome === "seele://event") ouvintes.push(fn); return () => {}; } },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
    // O evento como o núcleo o solta (sem o envelope carimbado: o `listen` do
    // `base.js` entrega a carga crua direto).
    window.emitir = (evento) => { for (const fn of ouvintes) fn({ event: "seele://event", id: 0, payload: evento }); };
  }, { tabela: respostas({ snapshot: r, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }), navegadorDeVerdade });
  await pagina.goto(`http://127.0.0.1:${servidor.address().port}`);
  await pagina.waitForTimeout(300);
  await pagina.evaluate(async ({ r, opcoes, motor }) => {
    for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
    await abrirChamada();

    // Um canvas que se mexe: barras, um relógio e o nome, para a imagem ser
    // inconfundível nas capturas.
    window.desenhoVivo = (largura, altura, rotulo, cor) => {
      const c = document.createElement("canvas");
      c.width = largura; c.height = altura;
      const g = c.getContext("2d");
      let vez = 0;
      const pintar = () => {
        vez += 1;
        g.fillStyle = "#101418"; g.fillRect(0, 0, largura, altura);
        for (let i = 0; i < 8; i += 1) {
          g.fillStyle = `hsl(${(i * 45 + vez * 3) % 360} 70% 50%)`;
          g.fillRect((i * largura) / 8, altura * 0.62, largura / 8 - 6, altura * 0.3);
        }
        g.fillStyle = cor; g.font = `bold ${Math.round(altura / 9)}px sans-serif`;
        g.fillText(rotulo, largura * 0.06, altura * 0.3);
        g.fillStyle = "#fff"; g.font = `${Math.round(altura / 14)}px monospace`;
        g.fillText(`quadro ${vez}`, largura * 0.06, altura * 0.48);
        g.beginPath(); g.arc(largura * 0.8, altura * 0.3, altura * 0.15, 0, (vez % 60) / 60 * Math.PI * 2); g.lineTo(largura * 0.8, altura * 0.3);
        g.fill();
      };
      pintar();
      setInterval(pintar, 66);
      return c;
    };

    if (opcoes.camera) {
      // A própria câmera: a falsa do Chromium; no WebKit, um canvas vivo.
      let midia;
      try {
        if (motor !== "chromium") throw new Error("sem câmera falsa");
        midia = await navigator.mediaDevices.getUserMedia({ video: { width: 1280, height: 720 } });
      } catch {
        midia = desenhoVivo(1280, 720, "CÂMERA DE TESTE", "#ffb070").captureStream(15);
      }
      cameraDaJanela.midia = midia;
      cameraDaJanela.tela = 7;
      cameraDaJanela.estado = "no-ar";
      cameraDaJanela.frase = FRASES_DA_CAMERA.noAr;
      tiposDasTransmissoes.set(7, "camera");
      desenharACamera();
    }

    // Uma transmissão alheia, codificada aqui e entregue como o núcleo entrega.
    window.transmitir = (tela, source, rotulo) => {
      const fonte = desenhoVivo(1280, 720, rotulo, "#8fd3ff");
      let quadros = 0;
      let chave = true;
      window.pedirChave = () => { chave = true; };
      const codificador = new VideoEncoder({
        output: (pedaco) => {
          const bytes = new Uint8Array(pedaco.byteLength);
          pedaco.copyTo(bytes);
          let texto = "";
          for (let i = 0; i < bytes.length; i += 1) texto += String.fromCharCode(bytes[i]);
          emitir({ ScreenFrame: { screen: tela, key: pedaco.type === "key", data: btoa(texto) } });
        },
        error: (falha) => console.error("codificador da bancada:", falha),
      });
      codificador.configure({ codec: "avc1.42001f", width: 1280, height: 720, bitrate: 1_500_000, framerate: 15, avc: { format: "annexb" } });
      emitir({ ScreenOpened: { screen: tela, width: 1280, height: 720, source } });
      window.codificando = setInterval(() => {
        if (codificador.encodeQueueSize > 4) return;
        const quadro = new VideoFrame(fonte, { timestamp: quadros * 66_666 });
        codificador.encode(quadro, { keyFrame: chave || quadros % 45 === 0 });
        chave = false;
        quadro.close();
        quadros += 1;
      }, 66);
    };
    if (opcoes.tela) transmitir(5, "monitor", "TELA DA BIA");
    await atualizarChamada();
  }, { r, opcoes, motor });
  if (opcoes.tela) {
    // A imagem decodificada de verdade chegou ao canvas do palco.
    await pagina.waitForFunction(() => {
      const c = $("palco-imagem");
      if (!c || c.width !== 1280) return false;
      const g = c.getContext("2d");
      const [r, gg, b] = g.getImageData(640, 600, 1, 1).data;
      return r + gg + b > 60;
    }, null, { timeout: 15000 });
  }
  if (opcoes.camera) await pagina.waitForFunction(() => $("camera-previa").videoWidth > 0, null, { timeout: 10000 });
  await pagina.waitForTimeout(250);
  return { pagina, contexto, erros };
}

const caixa = (pagina, seletor) => pagina.locator(seletor).first().evaluate((no) => {
  const b = no.getBoundingClientRect();
  return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height) };
});

const quadrosVisiveis = (pagina) => pagina.evaluate(() => [...$("chamada-grade").children]
  .filter((no) => no.checkVisibility())
  .map((no) => {
    const b = no.getBoundingClientRect();
    return { id: no.id || no.className, x: b.x, y: b.y, w: b.width, h: b.height };
  }));

/** Se a chamada mora no painel da sala do Ramal (a janela larga). */
const noPainelDoRamal = (pagina) => pagina.evaluate(() => Boolean($("vista-chamada").parentElement?.classList.contains("ramal-sala")));

/**
 * **O palco do painel do Ramal**: o que está no palco tem a largura da grade,
 * fica no alto, com pelo menos 120 px de altura, mostra a imagem inteira
 * (`contain`), e a fila está embaixo dele, dentro do painel.
 */
async function oPalcoDoRamal(pagina, motor, largura, oque) {
  const m = await pagina.evaluate(() => {
    const grade = $("chamada-grade");
    const g = grade.getBoundingClientRect();
    const vistos = [...grade.children].filter((no) => no.checkVisibility());
    const palco = vistos.find((no) => no.getBoundingClientRect().width >= g.width - 2);
    const p = palco?.getBoundingClientRect();
    const imagem = palco?.querySelector("#palco-imagem:not([hidden]), #camera-previa");
    return {
      palco: palco ? palco.id || (palco.querySelector("#quadro-minha-camera") ? "cartao-com-camera" : palco.className) : null,
      w: p?.width ?? 0, h: p?.height ?? 0, topo: p ? p.top - g.top : null, fundo: p?.bottom ?? 0,
      grade: { x: g.x, w: g.width },
      ajuste: imagem ? getComputedStyle(imagem).objectFit : null,
      naFila: vistos.filter((no) => no !== palco).map((no) => { const b = no.getBoundingClientRect(); return { y: b.y, x: b.x, r: b.right }; }),
    };
  });
  assert.ok(m.palco, `${motor} ${largura}: ${oque} não está no palco do painel: ${JSON.stringify(m)}`);
  assert.ok(m.topo !== null && m.topo <= 1 && m.h >= 119, `${motor} ${largura}: o palco do painel não está no alto, ou ficou baixo: ${JSON.stringify(m)}`);
  assert.equal(m.ajuste, "contain", `${motor} ${largura}: ${oque} no palco não mostra a imagem inteira`);
  assert.ok(m.naFila.every((f) => f.y >= m.fundo - 1 && f.x >= m.grade.x - 1 && f.r <= m.grade.x + m.grade.w + 1),
    `${motor} ${largura}: a fila não está embaixo do palco, dentro do painel: ${JSON.stringify(m)}`);
  return m;
}

/** **A fila do painel do Ramal**: cada um dentro do painel, com o nome inteiro. */
async function aFilaDoRamal(pagina, motor, largura) {
  const f = await pagina.evaluate(() => {
    const g = $("chamada-grade").getBoundingClientRect();
    return [...$("chamada-grade").children]
      .filter((no) => no.checkVisibility() && no.getBoundingClientRect().width < g.width - 2)
      .map((no) => {
        const b = no.getBoundingClientRect();
        const nome = no.querySelector(".chamada-cartao-nome") ?? no.querySelector(".chamada-quadro-rotulo");
        return {
          quem: nome?.textContent ?? no.id,
          cabe: nome ? nome.scrollWidth <= nome.clientWidth + 1 && nome.getBoundingClientRect().right <= b.right + 1 : true,
          dentro: b.left >= g.left - 1 && b.right <= g.right + 1,
        };
      });
  });
  assert.ok(f.length > 0, `${motor} ${largura}: a fila está vazia`);
  assert.ok(f.every((q) => q.cabe), `${motor} ${largura}: na fila, nome cortado: ${JSON.stringify(f.filter((q) => !q.cabe))}`);
  assert.ok(f.every((q) => q.dentro), `${motor} ${largura}: na fila, alguém fora do painel: ${JSON.stringify(f.filter((q) => !q.dentro))}`);
}

async function capturar(pagina, nome) {
  if (!CAPTURAS) return;
  await pagina.screenshot({ path: path.join(CAPTURAS, `${nome}.png`) });
}

// ------------------------------------------------------------------ 1
async function aGradeUsaOEspaco(navegador, servidor, motor) {
  for (const largura of [1440, 1024]) {
    for (const n of [1, 2, 4, 9]) {
      const opcoes = { n, camera: n >= 2, tela: false };
      const { pagina, contexto, erros } = await abrir(navegador, servidor, motor, opcoes, { largura, altura: largura === 1440 ? 900 : 720 });
      const grade = await caixa(pagina, "#chamada-grade");
      const rolagem = await pagina.evaluate(() => $("chamada-grade").scrollHeight);
      const quadros = await quadrosVisiveis(pagina);
      const arranjo = await pagina.evaluate(() => $("chamada-grade").dataset.arranjo ?? null);
      const ramal = await noPainelDoRamal(pagina);
      // No painel do Ramal o desenho é o do protótipo, sem a conta da grade.
      assert.equal(arranjo, ramal ? null : "grade", `${motor} ${largura} ${n}p: a grade não está no arranjo calculado`);
      // Um quadro por pessoa: a própria câmera é o vídeo do cartão de quem usa.
      const esperados = n;
      if (opcoes.camera) {
        const dentro = await pagina.evaluate(() => Boolean($("quadro-minha-camera").closest('.chamada-cartao[data-video="camera"]')));
        assert.ok(dentro, `${motor} ${largura} ${n}p: a própria câmera não está no cartão de quem usa`);
      }
      assert.equal(quadros.length, esperados, `${motor} ${largura} ${n}p: ${quadros.length} quadros, esperava ${esperados}`);
      if (ramal) {
        // Ninguém some: cada um dentro do painel, ao alcance da rolagem.
        for (const q of quadros) {
          assert.ok(q.x >= grade.x - 1 && q.x + q.w <= grade.x + grade.w + 1, `${motor} ${largura} ${n}p: quadro fora da grade na largura`);
          assert.ok(q.y >= grade.y - 1 && q.y + q.h <= grade.y + Math.max(grade.h, rolagem) + 1, `${motor} ${largura} ${n}p: quadro fora do alcance da grade: ${JSON.stringify({ q, grade, rolagem })}`);
        }
        // A própria câmera é o palco; sem imagem nenhuma, não há palco (a
        // sala sem transmissão do protótipo): só a fila.
        if (opcoes.camera) await oPalcoDoRamal(pagina, motor, largura, `a própria câmera (${n}p)`);
        else assert.ok(quadros.every((q) => q.w < grade.w - 2), `${motor} ${largura} ${n}p: um palco sem imagem: ${JSON.stringify(quadros)}`);
        if (quadros.length > (opcoes.camera ? 1 : 0)) await aFilaDoRamal(pagina, motor, largura);
        await capturar(pagina, `grade-${n}p-${largura}-${motor}`);
        assert.deepEqual(erros, []);
        await contexto.close();
        continue;
      }
      const [a] = quadros;
      let area = 0;
      for (const q of quadros) {
        assert.ok(Math.abs(q.w - a.w) <= 1 && Math.abs(q.h - a.h) <= 1, `${motor} ${largura} ${n}p: quadros de tamanhos diferentes: ${JSON.stringify(quadros)}`);
        assert.ok(Math.abs(q.w / q.h - 16 / 9) < 0.03, `${motor} ${largura} ${n}p: quadro fora de 16:9: ${JSON.stringify(q)}`);
        assert.ok(q.x >= grade.x - 1 && q.x + q.w <= grade.x + grade.w + 1, `${motor} ${largura} ${n}p: quadro fora da grade na largura`);
        // Numa janela baixa a grade rola: o quadro fica dentro do que a rolagem alcança.
        assert.ok(q.y >= grade.y - 1 && q.y + q.h <= grade.y + Math.max(grade.h, rolagem) + 1, `${motor} ${largura} ${n}p: quadro fora do alcance da grade: ${JSON.stringify({ q, grade, rolagem })}`);
        area += q.w * q.h;
      }
      const ocupacao = Math.min(1, area / (grade.w * grade.h));
      // Um quadro 16:9 numa área mais alta que larga não enche tudo; o que se
      // prende é «não um canto»: pelo menos 40 % da grade.
      assert.ok(ocupacao > 0.4, `${motor} ${largura} ${n}p: os quadros ocupam só ${(ocupacao * 100).toFixed(0)}% da grade`);
      // Centrados: a sobra da esquerda e a da direita quase iguais.
      const esquerda = Math.min(...quadros.map((q) => q.x)) - grade.x;
      const direita = grade.x + grade.w - Math.max(...quadros.map((q) => q.x + q.w));
      assert.ok(Math.abs(esquerda - direita) <= 30, `${motor} ${largura} ${n}p: a grade não está centrada (${esquerda} × ${direita})`);
      await capturar(pagina, `grade-${n}p-${largura}-${motor}`);
      assert.deepEqual(erros, []);
      await contexto.close();
    }
  }
}

// ------------------------------------------------------------------ 2, 3, 4
async function osDefeitosDaCaptura(navegador, servidor, motor) {
  for (const largura of [1440, 1024]) {
    const { pagina, contexto, erros } = await abrir(navegador, servidor, motor, { n: 2, camera: true, semNome: true }, { largura, altura: largura === 1440 ? 900 : 720 });
    // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
    // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
    // trilha. Abre-se antes de ler; as afirmações são as mesmas.
    if (largura === 1440 && await pagina.locator('#tela-sessao[data-moldura="ramal"]').count()) {
      await pagina.click(".trilha .ramal-trilha-pessoas");
    }
    // O painel de membros se redesenha no tique da sessão: espera a situação.
    await pagina.waitForFunction(() => [...document.querySelectorAll(".pessoa-situacao")]
      .some((no) => no.checkVisibility() && no.textContent.trim() === "Câmera ligada"), null, { timeout: 4000 }).catch(() => {});
    const visto = await pagina.evaluate(() => {
      const visivel = (no) => Boolean(no) && no.checkVisibility();
      const textoVisivel = [...$("vista-chamada").querySelectorAll("*")]
        .filter((no) => visivel(no) && [...no.childNodes].some((f) => f.nodeType === 3 && f.textContent.trim()))
        .map((no) => no.textContent.trim());
      const cartoes = [...document.querySelectorAll("#chamada-grade > .chamada-cartao")].map((c) => ({
        nome: c.querySelector(".chamada-cartao-nome").textContent,
        estado: c.querySelector(".chamada-cartao-estado").textContent,
        avatar: getComputedStyle(c.querySelector(".chamada-avatar"), "::before").content,
      }));
      return {
        textoVisivel,
        palcoVisivel: visivel($("palco")),
        quadroDaCamera: visivel($("quadro-minha-camera")),
        cartaoDaCamera: $("quadro-minha-camera").closest(".chamada-cartao")?.querySelector(".chamada-cartao-nome").textContent ?? null,
        quadrosAVista: [...$("chamada-grade").children].filter(visivel).length,
        vocesAVista: textoVisivel.filter((t) => /\(você\)$/.test(t)).length,
        cartoes,
        situacao: $("chamada-situacao").textContent,
        membros: [...document.querySelectorAll(".pessoa-situacao")].filter(visivel).map((no) => no.textContent.trim()),
        aviso: $("chamada-aviso").textContent,
        compartilhar: $("operador-vista").dataset.modo,
        lista: document.body.innerText,
      };
    });
    // (a)
    assert.equal(visto.textoVisivel.some((t) => /Ninguém está compartilhando/.test(t)), false,
      `${motor} ${largura} (a): «Ninguém está compartilhando a tela» à vista: ${visto.textoVisivel.join(" | ")}`);
    assert.equal(visto.palcoVisivel, false, `${motor} (a): o palco vazio apareceu com só a própria câmera no ar`);
    assert.equal(visto.quadroDaCamera, true, `${motor} (a): a própria câmera não aparece`);
    // Um cartão por pessoa: a câmera é o vídeo do cartão de quem usa, e
    // «Cria de GRU (você)» aparece uma vez na grade.
    assert.equal(visto.cartaoDaCamera, "Cria de GRU (você)", `${motor} (a): a câmera não está no cartão de quem usa: ${visto.cartaoDaCamera}`);
    assert.equal(visto.quadrosAVista, 2, `${motor} ${largura}: duas pessoas, ${visto.quadrosAVista} quadros`);
    assert.equal(visto.vocesAVista, 1, `${motor} ${largura}: «(você)» aparece ${visto.vocesAVista} vezes na chamada`);
    // (b)
    assert.equal(visto.cartoes[0].estado, "câmera ligada", `${motor} (b): o cartão do dono diz «${visto.cartoes[0].estado}»`);
    assert.equal(visto.compartilhar, "compartilhar", `${motor} (b): o COMPARTILHAR TELA mudou de estado pela câmera`);
    // O painel de membros (à vista a 1440; a 1024 ele recolhe atrás de «Pessoas»).
    if (largura === 1440) {
      assert.ok(visto.membros.includes("Câmera ligada") && !visto.membros.includes("Compartilhando tela"), `${motor} ${largura} (b): o painel de membros: ${JSON.stringify(visto.membros)}`);
    }
    // (c)
    assert.equal(visto.cartoes[1].nome, "Pessoa sem nome", `${motor} (c): o cartão sem nome: «${visto.cartoes[1].nome}»`);
    assert.equal(visto.cartoes[1].avatar, JSON.stringify("?"), `${motor} (c): o avatar de quem não tem nome: «${visto.cartoes[1].avatar}»`);
    assert.equal(visto.situacao, "2 na chamada · Cria de GRU e Pessoa sem nome estão falando", `${motor} (c): ${visto.situacao}`);
    assert.equal(visto.aviso, "A internet de Pessoa sem nome está instável. A voz pode picar.", `${motor} (c): ${visto.aviso}`);
    for (const buraco of [/ de {2}/, / e {2}/, / de está/, / e estão/]) {
      assert.equal(buraco.test(visto.lista), false, `${motor} (c): uma frase com buraco na tela (${buraco})`);
    }
    // A bandeja numa linha, com a frase da câmera no ar pequena embaixo.
    await aBandejaNumaLinha(pagina, motor, largura);
    await aFraseDaCameraUmaVez(pagina, motor, largura);
    await capturar(pagina, `defeitos-consertados-${largura}-${motor}`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }
}

// ------------------------------------------------------------------ 5
async function oPalco(navegador, servidor, motor) {
  for (const largura of [1440, 1024]) {
    const altura = largura === 1440 ? 900 : 720;
    const { pagina, contexto, erros } = await abrir(navegador, servidor, motor, { n: 4, camera: true, tela: true, cameraDeOutro: true }, { largura, altura });
    const estado = () => pagina.evaluate(() => ({
      foco: $("chamada-grade").dataset.foco ?? null,
      arranjo: $("chamada-grade").dataset.arranjo ?? null,
      destacado: [...$("chamada-grade").children].filter((no) => no.dataset.destacado === "sim")
        .map((no) => no.id || (no.querySelector("#quadro-minha-camera") ? "cartao-com-camera" : no.className)),
      botao: $("palco-foco").textContent.trim(),
      chamadaAberta: !$("vista-chamada").hidden,
    }));

    // Espera o destaque chegar (o clique simples espera o tempo de um duplo
    // clique antes de agir; numa máquina carregada, 400 ms fixos não bastam).
    const esperarFoco = (foco) => pagina.waitForFunction((f) => ($("chamada-grade").dataset.foco ?? null) === f, foco, { timeout: 5000 }).catch(() => {});

    // A tela de Bia entrou no palco sozinha.
    let e = await estado();
    const ramal = await noPainelDoRamal(pagina);
    const naGrade = ramal ? null : "grade";
    // A faixa ao lado ou embaixo: a que deixar o palco maior (`arrumarOPalco`);
    // no painel do Ramal, o palco e a fila, sem a conta.
    if (ramal) assert.equal(e.arranjo, null, `${motor} ${largura}: o arranjo do palco no painel: ${e.arranjo}`);
    else assert.ok(["palco", "palco-embaixo"].includes(e.arranjo), `${motor} ${largura}: o arranjo do palco: ${e.arranjo}`);
    assert.deepEqual([e.foco, e.destacado, e.botao], ["tela", ["palco-quadro"], "Ver todos na sala"],
      `${motor} ${largura}: a tela que começou não entrou no palco: ${JSON.stringify(e)}`);
    const grade = await caixa(pagina, "#chamada-grade");
    const palco = await caixa(pagina, "#palco-quadro");
    const naFaixa = await caixa(pagina, "#chamada-grade > .chamada-cartao");
    if (ramal) {
      const m = await oPalcoDoRamal(pagina, motor, largura, "a tela de Bia");
      assert.equal(m.palco, "palco-quadro", `${motor} ${largura}: a tela de Bia não é o palco do painel`);
      await aFilaDoRamal(pagina, motor, largura);
    } else {
      await oPalcoTomaAProporcao(pagina, motor, largura, 1280 / 720, "a tela de Bia");
      await aFaixa(pagina, motor, largura);
    }
    await aBandejaNumaLinha(pagina, motor, largura);
    // A câmera de Ravi, que ninguém assiste e cujo tipo não chegou, mora num
    // selo no cartão dele: nenhum quadro vazio ao lado (Ravi aparece uma vez).
    const ravi = await pagina.evaluate(() => ({
      quadrosVazios: [...document.querySelectorAll("#chamada-grade > .chamada-quadro-outra")].filter((no) => no.checkVisibility()).length,
      selo: [...document.querySelectorAll("#chamada-grade > .chamada-cartao")]
        .find((c) => c.querySelector(".chamada-cartao-nome").textContent === "Ravi")?.querySelector(".chamada-cartao-selo")?.textContent ?? null,
    }));
    assert.deepEqual(ravi, { quadrosVazios: 0, selo: "Ao vivo · assistir" }, `${motor} ${largura}: a transmissão de Ravi fora do cartão dele: ${JSON.stringify(ravi)}`);
    const foraDoPalco = e.arranjo === "palco" ? naFaixa.x >= palco.x + palco.w - 1 : naFaixa.y >= palco.y + palco.h - 1;
    assert.ok(foraDoPalco && naFaixa.w < palco.w / 2, `${motor} ${largura}: os outros não foram para a faixa (${e.arranjo}): ${JSON.stringify({ palco, naFaixa })}`);
    if (!ramal) assert.ok(Math.abs(naFaixa.w / naFaixa.h - 16 / 9) < 0.05, `${motor} ${largura}: o quadro da faixa esticou: ${JSON.stringify(naFaixa)}`);
    await capturar(pagina, `palco-tela-entrou-sozinha-${largura}-${motor}`);

    // «Ver todos na sala» desfaz, e ela não volta sozinha a cada redesenho.
    // No painel do Ramal o quadro não tem esse botão (a imagem é sempre o
    // palco): o destaque se desfaz pelo Escape, e a chamada continua aberta.
    if (ramal) await pagina.keyboard.press("Escape");
    else await pagina.locator("#palco-foco").click();
    await pagina.evaluate(async () => { for (let i = 0; i < 4; i += 1) await atualizarChamada(); });
    await pagina.waitForTimeout(300);
    e = await estado();
    assert.deepEqual([e.foco, e.arranjo], [null, naGrade], `${motor} ${largura}: «Ver todos na sala» não desfez, ou a tela voltou sozinha`);
    if (ramal) assert.equal(e.chamadaAberta, true, `${motor} ${largura}: o Escape fechou a chamada`);
    await capturar(pagina, `palco-desfeito-grade-${largura}-${motor}`);

    // Clicar na própria câmera a põe no palco.
    await pagina.locator("#camera-previa").click();
    await esperarFoco("camera");
    e = await estado();
    assert.deepEqual([e.foco, e.destacado], ["camera", ["cartao-com-camera"]], `${motor} ${largura}: o clique na câmera não a destacou: ${JSON.stringify(e)}`);
    const camera = await caixa(pagina, "#quadro-minha-camera");
    assert.ok(camera.w > grade.w * 0.6, `${motor} ${largura}: a câmera em destaque não cresceu: ${JSON.stringify(camera)}`);
    const daCamera = await pagina.evaluate(() => $("camera-previa").videoWidth / $("camera-previa").videoHeight);
    if (ramal) {
      await oPalcoDoRamal(pagina, motor, largura, "a própria câmera");
      await aFilaDoRamal(pagina, motor, largura);
    } else {
      await oPalcoTomaAProporcao(pagina, motor, largura, daCamera, "a própria câmera");
      await aFaixa(pagina, motor, largura);
    }
    await capturar(pagina, `palco-camera-${largura}-${motor}`);
    // O Escape também devolve a câmera à grade; e um clique a destaca de novo.
    await pagina.keyboard.press("Escape");
    e = await estado();
    assert.deepEqual([e.foco, e.arranjo, e.chamadaAberta], [null, naGrade, true], `${motor} ${largura}: o Escape não tirou a câmera do palco: ${JSON.stringify(e)}`);
    await pagina.locator("#camera-previa").click();
    await esperarFoco("camera");

    // Clicar na tela de Bia, na faixa, troca o que está no palco.
    await pagina.locator("#palco-imagem").click();
    await esperarFoco("tela");
    e = await estado();
    assert.deepEqual([e.foco, e.destacado], ["tela", ["palco-quadro"]], `${motor} ${largura}: clicar na faixa não trocou: ${JSON.stringify(e)}`);

    // Escape volta à grade, e a chamada continua aberta.
    await pagina.keyboard.press("Escape");
    e = await estado();
    assert.deepEqual([e.foco, e.arranjo, e.chamadaAberta], [null, naGrade, true], `${motor} ${largura}: o Escape não voltou à grade, ou fechou a chamada`);

    // A câmera de Ravi (não assistida): clicar troca a imagem e a põe no palco.
    await pagina.evaluate(() => { chamadas.length = 0; });
    await pagina.locator(".chamada-cartao-selo").click();
    await pagina.waitForFunction(() => chamadas.filter(([cmd]) => cmd === "assistir").length >= 2, null, { timeout: 5000 }).catch(() => {});
    const pedidos = await pagina.evaluate(() => chamadas.filter(([cmd]) => cmd === "assistir").map(([, a]) => a));
    assert.deepEqual(pedidos, [{ tela: 5, quero: false }, { tela: 6, quero: true }], `${motor} ${largura}: a troca: ${JSON.stringify(pedidos)}`);
    // O núcleo abre a câmera de Ravi; a imagem chega de verdade, e ela está no palco.
    await pagina.evaluate(async () => {
      clearInterval(codificando);
      testTable.snapshot = {
        ...testTable.snapshot,
        tela: { tela: 6, de: 3, e_minha: false, espectadores: 1, parada: null, pedido: null },
        transmissoes: testTable.snapshot.transmissoes.map((t) => ({ ...t, assistida: t.tela === 6 })),
      };
      transmitir(6, "camera", "CÂMERA DO RAVI");
      await atualizarChamada();
    });
    await pagina.waitForFunction(() => $("palco-imagem").width === 1280 && telaEmCurso === 6, null, { timeout: 15000 });
    await pagina.waitForTimeout(500);
    e = await estado();
    assert.deepEqual([e.foco, e.destacado, e.botao], ["tela", ["palco-quadro"], "Ver todos na sala"], `${motor} ${largura}: a câmera de Ravi não ficou no palco: ${JSON.stringify(e)}`);
    // A câmera de Ravi no palco é o cartão dele: o rótulo é o nome, e o cartão
    // da grade sai de cena (Ravi aparece uma vez).
    assert.equal(await pagina.evaluate(() => $("palco-quem").textContent), "Ravi");
    const raviNaGrade = await pagina.evaluate(() => [...document.querySelectorAll("#chamada-grade > .chamada-cartao")]
      .filter((c) => c.checkVisibility() && c.querySelector(".chamada-cartao-nome").textContent === "Ravi").length);
    assert.equal(raviNaGrade, 0, `${motor} ${largura}: Ravi aparece no palco e na faixa`);
    if (ramal) {
      await oPalcoDoRamal(pagina, motor, largura, "a câmera de Ravi");
      await aFilaDoRamal(pagina, motor, largura);
    } else {
      await oPalcoTomaAProporcao(pagina, motor, largura, 1280 / 720, "a câmera de Ravi");
      await aFaixa(pagina, motor, largura);
    }
    // Os botões por cima do vídeo: só com o ponteiro em cima (ou o foco).
    await pagina.mouse.move(2, 2);
    await pagina.waitForTimeout(250);
    const semPonteiro = await pagina.evaluate(() => getComputedStyle(document.querySelector("#palco .chamada-palco-cabeca")).opacity);
    await pagina.locator("#palco-imagem").hover();
    await pagina.waitForTimeout(250);
    const comPonteiro = await pagina.evaluate(() => getComputedStyle(document.querySelector("#palco .chamada-palco-cabeca")).opacity);
    assert.deepEqual([semPonteiro, comPonteiro], ["0", "1"], `${motor} ${largura}: os botões do palco sem e com o ponteiro: ${semPonteiro} / ${comPonteiro}`);
    // O rótulo não fica embaixo das pílulas da cabeça (em 1024 ficava).
    const cobertos = await pagina.evaluate(() => {
      const r = $("palco-quem").getBoundingClientRect();
      return [...document.querySelectorAll("#palco .chamada-palco-cabeca > *")].filter((no) => no.checkVisibility()).filter((no) => {
        const b = no.getBoundingClientRect();
        return b.width > 0 && b.left < r.right && b.right > r.left && b.top < r.bottom && b.bottom > r.top;
      }).map((no) => no.id || no.className);
    });
    assert.deepEqual(cobertos, [], `${motor} ${largura}: o rótulo do palco fica embaixo de ${cobertos}`);
    await capturar(pagina, `palco-camera-de-outro-${largura}-${motor}`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }
}

/**
 * O palco em destaque tem a proporção do vídeo (sem faixas vazias dentro) e o
 * máximo do espaço livre: encosta na largura que sobra ao lado da faixa, ou na
 * altura toda entre o alto da chamada e a bandeja. Fica centrado na coluna, e
 * a faixa ao lado não é mais alta que ele.
 */
async function oPalcoTomaAProporcao(pagina, motor, largura, proporcao, oque) {
  const m = await pagina.evaluate(() => {
    const grade = $("chamada-grade");
    const destacado = [...grade.children].find((no) => no.dataset.destacado === "sim");
    const g = grade.getBoundingClientRect();
    const d = destacado.getBoundingClientRect();
    const estilo = getComputedStyle(grade);
    const px = (v) => parseFloat(v) || 0;
    const caixa = { esquerda: g.left + px(estilo.paddingLeft), direita: g.right - px(estilo.paddingRight), alto: g.top + px(estilo.paddingTop), baixo: g.bottom - px(estilo.paddingBottom) };
    const faixa = [...grade.children].filter((no) => no !== destacado && no.checkVisibility()).map((no) => no.getBoundingClientRect());
    let antes = grade.previousElementSibling;
    while (antes && !antes.checkVisibility()) antes = antes.previousElementSibling;
    const controles = $("chamada-controles").getBoundingClientRect();
    const arranjo = grade.dataset.arranjo;
    const aoLado = arranjo === "palco";
    const larguraDaFaixa = aoLado && faixa.length ? Math.max(...faixa.map((f) => f.width)) + px(estilo.columnGap) : 0;
    const alturaDaFaixa = arranjo === "palco-embaixo" && faixa.length ? Math.max(...faixa.map((f) => f.height)) + px(estilo.rowGap) : 0;
    const blocoDireita = Math.max(d.right, ...faixa.map((f) => f.right));
    return {
      arranjo, w: d.width, h: d.height,
      larguraLivre: caixa.direita - caixa.esquerda - larguraDaFaixa,
      alturaLivre: controles.top - antes.getBoundingClientRect().bottom - px(estilo.paddingTop) - px(estilo.paddingBottom) - alturaDaFaixa,
      folgaEsquerda: Math.min(d.left, ...faixa.map((f) => f.left)) - caixa.esquerda,
      folgaDireita: caixa.direita - blocoDireita,
      areaLivre: (caixa.direita - caixa.esquerda) * (controles.top - antes.getBoundingClientRect().bottom - px(estilo.paddingTop) - px(estilo.paddingBottom)),
      naFaixa: faixa.length,
      folgaCima: g.top - antes.getBoundingClientRect().bottom,
      folgaBaixo: controles.top - g.bottom,
      alturaDaGrade: caixa.baixo - caixa.alto,
    };
  });
  assert.ok(Math.abs(m.w / m.h - proporcao) < 0.02, `${motor} ${largura}: ${oque} no palco não tem a proporção do vídeo (${(m.w / m.h).toFixed(3)} × ${proporcao.toFixed(3)}): ${JSON.stringify(m)}`);
  assert.ok(m.w >= m.larguraLivre - 3 || m.h >= m.alturaLivre - 3, `${motor} ${largura}: ${oque} no palco não cresceu até o espaço livre: ${JSON.stringify(m)}`);
  assert.ok(Math.abs(m.folgaEsquerda - m.folgaDireita) <= 3, `${motor} ${largura}: ${oque} no palco não está centrado na largura: ${JSON.stringify(m)}`);
  assert.ok(Math.abs(m.folgaCima - m.folgaBaixo) <= 3, `${motor} ${largura}: ${oque} no palco não está centrado na altura: ${JSON.stringify(m)}`);
  // Com pouca gente na faixa, o palco é o principal da chamada: pelo menos
  // metade do espaço livre (com a faixa ao lado de uma coluna larga e baixa,
  // ele ficava com um terço, e faixas vazias em cima e embaixo).
  if (m.naFaixa <= 4) assert.ok(m.w * m.h >= m.areaLivre * 0.5, `${motor} ${largura}: ${oque} no palco ocupa só ${Math.round((100 * m.w * m.h) / m.areaLivre)}% do espaço livre: ${JSON.stringify(m)}`);
  if (m.arranjo === "palco") assert.ok(m.alturaDaGrade <= m.h + 2, `${motor} ${largura}: a faixa ao lado ficou mais alta que o palco: ${JSON.stringify(m)}`);
}

/** A bandeja numa linha só, com o SAIR vermelho no fim. */
async function aBandejaNumaLinha(pagina, motor, largura) {
  const b = await pagina.evaluate(() => {
    // Na moldura do Ramal (2.0.7, marco 1, aprovado) a grade não tem bandeja
    // própria: os controles são os da faixa «Sua chamada», e o SAIR é o da
    // ponta direita dela. Mede-se a faixa; as afirmações são as mesmas.
    if (document.querySelector('#tela-sessao[data-moldura="ramal"]:not([data-vista="ligacao"])')) {
      const botoes = [...document.querySelectorAll("#painel-chamada-controles > button")].filter((no) => no.checkVisibility())
        .sort((x, y) => x.getBoundingClientRect().left - y.getBoundingClientRect().left);
      const ultimo = botoes.at(-1);
      return {
        topos: botoes.map((no) => Math.round(no.getBoundingClientRect().top)),
        ultimo: ultimo && /^(operador-sair|painel-chamada-sair)$/.test(ultimo.id) ? "chamada-controle-sair" : ultimo?.id ?? "",
      };
    }
    const botoes = [...document.querySelectorAll("#chamada-controles > .chamada-controle")].filter((no) => no.checkVisibility());
    return { topos: botoes.map((no) => Math.round(no.getBoundingClientRect().top)), ultimo: botoes.at(-1)?.className ?? "" };
  });
  assert.ok(b.topos.length >= 4 && b.topos.every((t) => Math.abs(t - b.topos[0]) <= 2), `${motor} ${largura}: a bandeja quebrou em mais de uma linha: ${JSON.stringify(b)}`);
  assert.ok(/chamada-controle-sair/.test(b.ultimo), `${motor} ${largura}: o SAIR não é o último da bandeja: ${JSON.stringify(b)}`);
}

/**
 * **A frase da câmera uma vez só** (2.0.7, revisão das capturas): com a
 * chamada aberta no centro, só a da bandeja; a do operador, ao lado, sai.
 */
async function aFraseDaCameraUmaVez(pagina, motor, largura) {
  const f = await pagina.evaluate(() => {
    const frase = FRASES_DA_CAMERA.noAr;
    const vistos = [...document.querySelectorAll("#tela-sessao p")]
      .filter((no) => no.checkVisibility() && no.textContent.trim() === frase)
      .map((no) => no.id || no.className);
    return { vistos, chamada: !$("vista-chamada").hidden };
  });
  if (!f.chamada) return;
  assert.deepEqual(f.vistos, ["chamada-camera-estado"], `${motor} ${largura}: a frase da câmera no ar aparece ${f.vistos.length} vez(es) com a chamada aberta: ${JSON.stringify(f)}`);
}

/** Na faixa: todos da mesma altura, o nome inteiro, e o rótulo na metade de baixo. */
async function aFaixa(pagina, motor, largura) {
  const f = await pagina.evaluate(() => [...$("chamada-grade").children]
    .filter((no) => no.dataset.destacado !== "sim" && no.checkVisibility())
    .map((no) => {
      const b = no.getBoundingClientRect();
      const nome = no.querySelector(".chamada-cartao-nome") ?? no.querySelector(".chamada-quadro-rotulo");
      const n = nome?.getBoundingClientRect();
      return {
        quem: nome?.textContent ?? no.id, h: Math.round(b.height),
        cabe: nome ? nome.scrollWidth <= nome.clientWidth + 1 : true,
        rotuloEmBaixo: no.matches(".chamada-cartao[data-video]") ? n.top >= b.top + b.height / 2 : true,
      };
    }));
  assert.ok(f.length > 0, `${motor} ${largura}: a faixa está vazia`);
  assert.ok(f.every((q) => Math.abs(q.h - f[0].h) <= 1), `${motor} ${largura}: na faixa, alturas diferentes: ${JSON.stringify(f)}`);
  assert.ok(f.every((q) => q.cabe), `${motor} ${largura}: na faixa, nome cortado: ${JSON.stringify(f.filter((q) => !q.cabe))}`);
  assert.ok(f.every((q) => q.rotuloEmBaixo), `${motor} ${largura}: na faixa, o nome cobre o meio do vídeo: ${JSON.stringify(f)}`);
}

// ------------------------------------------------------------------ 5b
/**
 * **O palco com muita gente**: nove pessoas e a tela de Bia. A fileira de baixo
 * não cabe com o nome inteiro, e a faixa vai para o lado: da altura do palco,
 * rolando, com o nome inteiro em cada cartão.
 */
async function oPalcoComMuitaGente(navegador, servidor, motor) {
  for (const largura of [1440, 1024]) {
    const { pagina, contexto, erros } = await abrir(navegador, servidor, motor, { n: 9, camera: true, tela: true }, { largura, altura: largura === 1440 ? 900 : 720 });
    const e = await pagina.evaluate(() => ({ foco: $("chamada-grade").dataset.foco ?? null, arranjo: $("chamada-grade").dataset.arranjo ?? null }));
    if (await noPainelDoRamal(pagina)) {
      // No painel do Ramal: a tela de Bia no palco e as nove pessoas na fila,
      // todas ao alcance da rolagem do painel (ninguém some).
      assert.deepEqual(e, { foco: "tela", arranjo: null }, `${motor} ${largura}: com nove pessoas, o palco do painel: ${JSON.stringify(e)}`);
      await oPalcoDoRamal(pagina, motor, largura, "a tela de Bia, com nove pessoas");
      await aFilaDoRamal(pagina, motor, largura);
      const alcance = await pagina.evaluate(() => {
        const grade = $("chamada-grade"); const g = grade.getBoundingClientRect();
        const cartoes = [...grade.children].filter((no) => no.matches(".chamada-cartao") && no.checkVisibility());
        return { cartoes: cartoes.length, fora: cartoes.filter((no) => no.getBoundingClientRect().bottom > g.top + grade.scrollHeight + 1).length };
      });
      assert.deepEqual(alcance, { cartoes: 9, fora: 0 }, `${motor} ${largura}: com nove pessoas, alguém some da fila: ${JSON.stringify(alcance)}`);
      await capturar(pagina, `palco-nove-pessoas-${largura}-${motor}`);
      assert.deepEqual(erros, []);
      await contexto.close();
      continue;
    }
    assert.deepEqual(e, { foco: "tela", arranjo: "palco" }, `${motor} ${largura}: com nove pessoas a faixa não foi para o lado: ${JSON.stringify(e)}`);
    await oPalcoTomaAProporcao(pagina, motor, largura, 1280 / 720, "a tela de Bia, com nove pessoas");
    await aFaixa(pagina, motor, largura);
    const rola = await pagina.evaluate(() => $("chamada-grade").scrollHeight > $("chamada-grade").clientHeight + 1);
    assert.equal(rola, true, `${motor} ${largura}: a faixa com nove pessoas não rola`);
    await capturar(pagina, `palco-nove-pessoas-${largura}-${motor}`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }
}

// ------------------------------------------------------------------ 6
async function aTelaCheia(navegador, servidor, motor, navegadorDeVerdade) {
  const onde = navegadorDeVerdade ? "navegador" : "app";
  const { pagina, contexto, erros } = await abrir(navegador, servidor, motor, { n: 4, camera: true, tela: true }, { largura: 1440, altura: 900, navegadorDeVerdade });
  const vista = pagina.viewportSize();
  const cobre = async (id) => {
    const b = await caixa(pagina, `#${id}`);
    return b.x <= 0 && b.y <= 0 && b.w >= vista.width - 1 && b.h >= vista.height - 1;
  };
  const fora = async () => {
    await pagina.keyboard.press("Escape");
    await pagina.waitForFunction(() => !document.body.dataset.cinema && !document.fullscreenElement && !document.webkitFullscreenElement, null, { timeout: 5000 });
  };

  // O TELA CHEIA do quadro em destaque (a tela de Bia entrou no palco sozinha).
  // No painel do Ramal, o único «Tela cheia» à vista é o do cabeçalho dele, e
  // é ele que se aperta.
  assert.equal(await pagina.evaluate(() => $("chamada-grade").dataset.foco), "tela");
  if (await noPainelDoRamal(pagina)) {
    const telasCheias = await pagina.evaluate(() => [...document.querySelectorAll("button")]
      .filter((b) => b.checkVisibility() && /tela cheia/i.test(b.textContent)).map((b) => b.id || b.className));
    assert.deepEqual(telasCheias, ["ramal-sala-tela-cheia"], `${motor} ${onde}: mais de um «Tela cheia» à vista: ${JSON.stringify(telasCheias)}`);
    await pagina.locator(".ramal-sala-tela-cheia").click();
  } else {
    await pagina.locator("#palco-cheia").click();
  }
  await pagina.waitForFunction(() => document.body.dataset.cinema === "sim");
  await pagina.waitForTimeout(400);
  assert.ok(await cobre("palco-imagem"), `${motor} ${onde}: a tela de Bia não cobriu a janela`);
  const pedidos = await pagina.evaluate(() => chamadas.filter(([c]) => c === "tela_cheia").map(([, a]) => a.ligada));
  assert.deepEqual(pedidos, [true], `${motor} ${onde}: a janela não foi pedida em tela cheia`);
  if (navegadorDeVerdade) {
    const real = await pagina.evaluate(() => Boolean(document.fullscreenElement || document.webkitFullscreenElement));
    assert.equal(real, true, `${motor}: a Fullscreen API não entrou`);
  }
  await capturar(pagina, `tela-cheia-da-tela-${onde}-${motor}`);
  await fora();
  assert.equal(await pagina.evaluate(() => !$("vista-chamada").hidden), true, `${motor} ${onde}: sair da tela cheia fechou a chamada`);

  // O duplo clique na própria câmera.
  await pagina.locator("#camera-previa").dblclick();
  await pagina.waitForFunction(() => document.body.dataset.cinema === "sim");
  await pagina.waitForTimeout(400);
  assert.ok(await cobre("camera-previa"), `${motor} ${onde}: a própria câmera não cobriu a janela`);
  assert.equal(await pagina.evaluate(() => $("palco-imagem").checkVisibility()), false, `${motor} ${onde}: a tela de Bia ficou por cima da câmera em tela cheia`);
  await capturar(pagina, `tela-cheia-da-camera-${onde}-${motor}`);
  await fora();
  // O duplo clique não deixou um destaque trocado por baixo.
  assert.equal(await pagina.evaluate(() => $("chamada-grade").dataset.foco), "tela", `${motor} ${onde}: o duplo clique trocou o destaque por baixo`);
  assert.deepEqual(erros, []);
  await contexto.close();
}

module.exports = { abrir, cena };

if (require.main === module) (async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const motores = [
    ["chromium", () => chromium().launch({ headless: true, args: ["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream"] })],
    ["webkit", () => webkit().launch({ headless: true })],
  ];
  const so = process.argv.find((a) => a.startsWith("--so="))?.slice(5);
  try {
    for (const [motor, lancar] of motores.filter(([m]) => !so || m === so)) {
      const navegador = await lancar();
      try {
        await aGradeUsaOEspaco(navegador, servidor, motor);
        console.log(`  ✓ ${motor}: a grade usa o espaço (1, 2, 4 e 9 pessoas; 1440 e 1024)`);
        await osDefeitosDaCaptura(navegador, servidor, motor);
        console.log(`  ✓ ${motor}: os defeitos (a), (b) e (c) da captura`);
        await oPalco(navegador, servidor, motor);
        console.log(`  ✓ ${motor}: o palco (entra sozinha, desfaz, câmera, troca, Esc, câmera de outro)`);
        await oPalcoComMuitaGente(navegador, servidor, motor);
        console.log(`  ✓ ${motor}: o palco com nove pessoas (a faixa ao lado, da altura do palco, rolando)`);
        await aTelaCheia(navegador, servidor, motor, false);
        await aTelaCheia(navegador, servidor, motor, true);
        console.log(`  ✓ ${motor}: a tela cheia (app e navegador; tela e câmera; Esc)`);
      } finally {
        await navegador.close();
      }
    }
    console.log("palco-em-destaque: ok");
  } finally {
    servidor.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
