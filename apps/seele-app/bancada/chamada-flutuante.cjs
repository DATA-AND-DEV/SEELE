// Na Início e em outro servidor a voz continua na sala original. A ponte
// simula o núcleo. Nenhuma câmera, janela do usuário ou chamada real se abre.
const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const motores = require("./playwright.cjs");

function ponte({ fixas, fotos, sessoes }) {
  const ouvintes = [];
  const estado = window.banca = {
    sessoes, fotos, chamadas: [], cliques: [], soltou: 0,
    emitir: (sessao, evento) => {
      const carimbo = sessoes[sessao - 1].carimbo;
      for (const ouvir of ouvintes) ouvir({ payload: { ...carimbo, evento } });
    },
  };
  const origem = sessoes[0];
  const atual = () => sessoes.findIndex(s => s.na_vista);
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => {
      estado.chamadas.push({ cmd, args: structuredClone(args ?? null) });
      if (cmd === "sessoes") return structuredClone(sessoes);
      if (cmd === "snapshot") return structuredClone(fotos[atual()]);
      if (cmd === "ver_sessao") {
        if (estado.atrasar) await new Promise(pronto => { estado.continuar = pronto; });
        for (const s of sessoes) s.na_vista = s.carimbo.sessao === args.sessao;
        return structuredClone({ carimbo: sessoes[atual()].carimbo, vista: 100 + args.sessao, snapshot: fotos[atual()] });
      }
      if (cmd === "set_muted" || cmd === "set_total_isolation") {
        const campo = cmd === "set_muted" ? "muted" : "total_isolation";
        for (const s of [...sessoes, ...fotos]) s[campo] = args.on;
      }
      if (cmd === "leave_voice_room" && args.carimbo.sessao === 1) {
        origem.foco_de_voz = false;
        origem.na_sala_de_voz = null;
        fotos[0].voice_rooms[0].occupied_by_us = false;
      }
      if (cmd === "parar_de_compartilhar" && args.carimbo.sessao === 1) {
        origem.tela_em_curso = null;
        fotos[0].minha_transmissao = null;
      }
      return structuredClone(fixas[cmd] ?? null);
    } },
    event: { listen: async (nome, fn) => {
      if (nome === "seele://event") ouvintes.push(fn);
      return () => {};
    } },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

// As permissões de mídia ficam a cargo do fluxo normal do operador. Aqui
// importa que o clique chegue a ele só depois de confirmar a sala e a vista.
function observarMidia() {
  for (const id of ["operador-camera", "operador-vista"]) {
    $(id).addEventListener("click", evento => {
      evento.stopImmediatePropagation();
      evento.preventDefault();
      banca.cliques.push([id, vistaDaJanela.sessao, !$("vista-chamada").hidden]);
    }, true);
  }
}

async function caso(navegador, url, width, height) {
  const pagina = await navegador.newPage({ viewport: { width, height } });
  pagina.setDefaultTimeout(4500);
  const erros = [];
  pagina.on("pageerror", e => erros.push(e.message));
  const a = retrato({ server: "Oficina" });
  const b = retrato({ server: "Clube", voice_rooms: a.voice_rooms.map(v => ({
    ...v, name: "Outra sala", people: [], occupied_by_us: false,
  })) });
  const sessoes = [a, b].map((r, i) => ({
    carimbo: { sessao: i + 1, geracao: 4 }, endereco: "fixture-" + i, nome: r.server,
    na_vista: i === 0, foco_de_voz: i === 0, na_sala_de_voz: i ? null : a.voice_rooms[0].name,
    muted: false, total_isolation: false, tela_em_curso: null, onde: "Outro",
    enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
  }));
  await pagina.addInitScript(ponte, { fotos: [a, b], sessoes,
    fixas: respostas({ microfones: [], saidas: [], meu_servidor: null }) });
  await pagina.goto(url);
  await pagina.evaluate(async () => {
    for (const tela of document.querySelectorAll("section.tela")) tela.hidden = tela.id !== "tela-sessao";
    porNaVista(banca.sessoes[0].carimbo);
    await recarregarSessoes();
    desenhar(banca.fotos[0]);
    fecharChamada();
  });
  await pagina.evaluate(observarMidia);
  const clicar = seletor => pagina.locator(seletor).click();
  const naOrigem = () => pagina.waitForFunction(() => vistaDaJanela.sessao === 1 &&
    !$("tela-sessao").hidden && !$("vista-chamada").hidden && origemDoPainel?.tipo === "aqui");
  const comandos = cmd => pagina.evaluate(cmd => banca.chamadas.filter(c => c.cmd === cmd).map(c => c.args), cmd);
  async function conferir(tela, tipo) {
    const onde = "#" + tela;
    await pagina.waitForSelector(onde + ' #painel-chamada[data-origem="' + tipo + '"]');
    const posicao = await pagina.evaluate(tela => {
      const p = $("painel-chamada");
      const conta = (tela === "tela-boot" ? $("boot-perfil") : document.querySelector(".ramal-conta")).getBoundingClientRect();
      const r = p.getBoundingClientRect();
      const visiveis = [...p.querySelectorAll("#painel-chamada-controles button")].filter(b => b.offsetWidth);
      return {
        perto: r.left >= conta.right && r.left - conta.right <= 30 && r.bottom > conta.top && r.bottom <= innerHeight,
        semBarra: !document.querySelector(".ramal-cabeca") && document.querySelectorAll("#painel-chamada").length === 1,
        servidor: $("painel-chamada-servidor").textContent,
        sala: $("painel-chamada-sala-nome").textContent,
        alvos: visiveis.filter(b => {
          const c = b.getBoundingClientRect();
          return !b.contains(document.elementFromPoint(c.x + c.width/2, c.y + c.height/2));
        }).map(b => b.id),
        total: visiveis.length,
      };
    }, tela);
    assert.deepEqual(posicao, { perto: true, semBarra: true, servidor: a.server, sala: a.voice_rooms[0].name, alvos: [], total: 5 }, tela + " " + tipo);
  }
  const inicio = async () => {
    await clicar("#trilha-inicio");
    await conferir("tela-boot", "outra");
  };
  const outro = async () => {
    await clicar('.ramal-servidores .trilha-sessao[data-sessao="2"]');
    await conferir("tela-sessao", "outra");
  };

  await conferir("tela-sessao", "aqui");
  await inicio();
  await clicar("#botao-mudo");
  await pagina.waitForFunction(() => banca.sessoes[0].muted && $("botao-mudo").dataset.ativo === "sim");
  assert.equal((await comandos("ver_sessao")).length, 0);
  await clicar("#painel-chamada-sala");
  await naOrigem();
  await outro();
  await clicar("#botao-mudo");
  await pagina.waitForFunction(() => !banca.sessoes[0].muted);
  assert.deepEqual((await comandos("set_muted")).map(x => x.on), [true, false]);
  await clicar("#painel-chamada-sala");
  await naOrigem();

  // A câmera já está no ar. Eventos de uma tela de mesmo número no Clube
  // não podem interromper a captura. O pedido da própria sala continua válido.
  const previaLigada = await pagina.evaluate(async () => {
    const c = banca.sessoes[0];
    c.tela_em_curso = 21;
    banca.fotos[0].minha_transmissao = { tela: 21, e_minha: true, de: 1 };
    // A prévia precisa de um MediaStream em video.srcObject. Uma trilha
    // do canvas permite testar a liberação sem abrir a câmera física.
    const midia = document.createElement("canvas").captureStream(0);
    const [trilha] = midia.getVideoTracks();
    const parar = trilha.stop.bind(trilha);
    trilha.stop = () => { banca.soltou++; parar(); };
    banca.trilha = trilha;
    Object.assign(cameraDaJanela, { estado: "no-ar", carimbo: c.carimbo, tela: 21,
      noRetrato: true, chave: false, midia });
    await recarregarSessoes();
    desenharAPreviaDaCamera();
    return $("camera-previa").srcObject === midia;
  });
  assert.equal(previaLigada, true);
  await outro();
  await pagina.evaluate(() => banca.emitir(2, { ScreenClosed: { screen: 21 } }));
  assert.deepEqual(await pagina.evaluate(() => [
    cameraLigada(), banca.soltou, banca.trilha.readyState,
  ]), [true, 0, "live"]);
  await pagina.evaluate(() => banca.emitir(1, { CameraKeyFrameRequested: { screen: 21 } }));
  assert.equal(await pagina.evaluate(() => cameraDaJanela.chave), true);
  await clicar("#painel-chamada-camera");
  await pagina.waitForFunction(() => !cameraLigada() && !banca.sessoes[0].tela_em_curso);
  assert.deepEqual(await pagina.evaluate(() => [
    vistaDaJanela.sessao, banca.soltou, banca.trilha.readyState,
  ]), [2, 1, "ended"]);
  await inicio();
  await pagina.evaluate(async () => { banca.sessoes[0].tela_em_curso = 22; await recarregarSessoes(); });
  await clicar('#painel-chamada-tela[aria-pressed="true"]');
  await pagina.waitForFunction(() => !banca.sessoes[0].tela_em_curso);
  assert.equal(await pagina.locator("#tela-boot").isVisible(), true);
  assert.deepEqual((await comandos("parar_de_compartilhar")).map(x => x.carimbo), [sessoes[0].carimbo, sessoes[0].carimbo]);
  await clicar('#painel-chamada-tela[aria-pressed="false"]');
  await naOrigem();
  await outro();
  await clicar("#painel-chamada-camera");
  await naOrigem();
  assert.deepEqual(await pagina.evaluate(() => banca.cliques), [["operador-vista", 1, true], ["operador-camera", 1, true]]);

  // Cancelar uma volta ainda em trânsito não pode ativar mídia.
  await outro();
  await pagina.evaluate(() => { banca.atrasar = true; });
  await clicar("#painel-chamada-camera");
  await pagina.waitForFunction(() => banca.continuar);
  await inicio();
  await pagina.evaluate(() => { banca.atrasar = false; banca.continuar(); });
  await pagina.waitForTimeout(180);
  assert.equal(await pagina.evaluate(() => banca.cliques.length), 2);
  assert.equal(await pagina.locator("#tela-boot").isVisible(), true);
  await clicar("#painel-chamada-sair");
  await pagina.waitForSelector("#painel-chamada", { state: "hidden" });
  assert.deepEqual((await comandos("leave_voice_room")).map(x => x.carimbo), [sessoes[0].carimbo]);
  assert.deepEqual(erros, []);
  await pagina.close();
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["chromium", "webkit"]) {
      const navegador = await motores[motor]().launch({ headless: true });
      try {
        for (const largura of [720, 1440]) {
          await caso(navegador, "http://127.0.0.1:" + servidor.address().port, largura, largura === 720 ? 480 : 900);
          console.log(motor, largura, "Início, segundo servidor, volta, áudio, captura, interrupção e saída conferidos");
        }
      } finally { await navegador.close(); }
    }
  } finally { servidor.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
