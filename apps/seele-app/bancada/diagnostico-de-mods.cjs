// O diagnóstico de MODs da fase M1, na página, nas folhas e na CSP do produto.
//
// # Por que num navegador, e não na `vm`
//
// `regiao-do-mod.cjs` e `contribuicoes-e-camadas.cjs` medem a região e o
// registro com um DOM de mentira, e é lá que moram as provas de descarte e de
// disputa. O que só um navegador mede é o que esta bancada mede:
//
// - **a mídia de cada ponto**: o que os renderers e o retrato de avatar
//   anotam, somado por ponto de contribuição;
// - **a gestão**: «quem pinta cada lugar» desenhada a partir do registro e da
//   mídia de verdade, e redesenhada quando os bytes chegam; o bloco das
//   páginas de cada MOD, logo abaixo; e «quem desenha o que», com a escolha
//   desta máquina;
// - **o modo de desenvolvedor**: que os contornos deixam o clique chegar ao
//   canal de baixo, não tiram o foco de quem escreve, contornam só o que a
//   rolagem e uma página aberta deixam à vista — sem o traço de um nó que o
//   recorte zera, e com o vazio que mostra onde um MOD entraria —, e dizem
//   quantos lugares o teto de 300 deixou de fora;
// - **o som**: `decodeAudioData` de verdade, sob a política que o produto
//   declara (`default-src 'self'`, sem `media-src`) — medido no Chromium, o
//   motor do WebView2; a medida no app de verdade, no WKWebView antes e
//   depois do WebAudio e no WebView2, está em
//   `docs/evidencias/som-de-mod-wkwebview/registro.md`.
//
// Só a ponte nativa é simulada, como em `avatares-do-mod.cjs`.
//
//   node apps/seele-app/bancada/diagnostico-de-mods.cjs

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

/** Deixa a sessão desenhada numa página que acabou de carregar, ou de recarregar. */
async function prepararASessao(pagina) {
  await pagina.evaluate((r) => {
    testTable.snapshot = r;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
    entrarNaGeracao(1);
    // Uma instância de MOD ativa nesta geração, com os eventos anotados.
    window.instancia = (id) => {
      const nova = new InstanciaDeMod(id, id.replace("/", "-"), geracaoDaSessao, {
        entregar: async (mensagem) => {
          eventosDoMod.push({ mod: id, ...mensagem });
        },
        encerrar: async () => {},
      });
      nova.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set(id, nova);
      return nova;
    };
  }, retrato());
  // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
  // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
  // trilha. Abre-se antes de ler; as afirmações são as mesmas.
  if (await pagina.locator('#tela-sessao[data-moldura="ramal"]').count()) await pagina.click(".trilha .ramal-trilha-pessoas");
}

/** Uma página do produto com a ponte simulada, e os erros e recusas da CSP anotados. */
async function abrirASessao(navegador, servidor) {
  const pagina = await navegador.newPage({ viewport: { width: 1400, height: 900 } });
  const erros = [];
  const recusasDaCsp = [];
  pagina.on("pageerror", (erro) => erros.push(erro.message));
  pagina.on("console", (mensagem) => {
    const texto = mensagem.text();
    if (texto.includes("Content Security Policy") && /media|audio/i.test(texto)) {
      recusasDaCsp.push(texto);
    }
  });
  await pagina.addInitScript((tabela) => {
    window.testTable = tabela;
    window.testCalls = [];
    window.eventosDoMod = [];
    window.__TAURI__ = {
      core: {
        invoke: async (cmd, args) => {
          testCalls.push({ cmd, args });
          const resposta = testTable[cmd];
          return typeof resposta === "function" ? resposta(args) : (resposta ?? null);
        },
      },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
  await pagina.goto(`http://127.0.0.1:${servidor.address().port}`);
  await prepararASessao(pagina);
  return { pagina, erros, recusasDaCsp };
}

/**
 * Abre a seção MODS da configuração **pelo caminho do produto**: `abrirServer`
 * a partir da sessão, e `abrirSecao`.
 *
 * # A corrida que isto fecha
 *
 * Esta bancada mostrava a configuração à mão (`$("tela-server").hidden =
 * false; $("painel-mods").hidden = false`), sem passar pelo `abrirServer`. A
 * tela aberta assim não tem origem (`telaDeOrigem` fica `null`), e o
 * `atualizarServer`, que roda a cada 500 ms com a tela à vista
 * (`tela-server.js`, o `setInterval` do fim), lê isso como «sem sessão»: some
 * com a seção MODS e troca o painel pelo de ÁUDIO. Um clique que caísse depois
 * desse tique esperava trinta segundos por um botão escondido.
 *
 * Medido em 12/11/2026: 4 falhas em 10 rodadas, todas num `click` do modo de
 * desenvolvedor, com «element is not visible»; e, com 700 ms de espera entre
 * mostrar e clicar, o painel estava escondido em toda rodada (`painel-mods`
 * `hidden`, origem `null`). O produto está certo: ele só abre esta tela pelo
 * `abrirServer`. Quem a abria por fora era a bancada.
 */
async function abrirOsModsDaConfiguracao(pagina) {
  await pagina.evaluate(async () => {
    await abrirServer("tela-sessao");
    abrirSecao("secao-mods");
  });
  assert.deepEqual(
    await pagina.evaluate(() => ({ tela: $("tela-server").hidden, secao: $("secao-mods").hidden, painel: $("painel-mods").hidden })),
    { tela: false, secao: false, painel: false },
    "a seção MODS da configuração não abriu pelo caminho do produto",
  );
}

/**
 * Espera a página chegar a um estado, e diz o que quebrou quando ela não chega.
 *
 * O prazo vencido do Playwright diz só «Timeout 30000ms exceeded»: quem lê o
 * CI precisa saber **qual** estado faltou e em que pé a página ficou, e não só
 * que alguma espera não terminou.
 *
 * @param {Function} condicao Rodada na página, até devolver verdadeiro.
 * @param {string} oQueQuebra A frase da falha.
 * @param {Function} [comoFicou] Rodada na página quando o prazo vence; o que
 *   ela devolve entra na frase.
 * @param {*} [argumento] O que `condicao` recebe na página.
 */
async function esperarQue(pagina, condicao, oQueQuebra, comoFicou, argumento = null) {
  try {
    await pagina.waitForFunction(condicao, argumento, { timeout: 10_000 });
  } catch (falha) {
    const ficou = comoFicou
      ? await pagina.evaluate(comoFicou).catch((erro) => `não deu para ler: ${erro.message.split("\n")[0]}`)
      : undefined;
    const estado = ficou === undefined ? "" : ` — ficou ${JSON.stringify(ficou)}`;
    throw new Error(`${oQueQuebra}${estado} (${falha.message})`);
  }
}

// ---------------------------------------------------------------------------
// A mídia de cada ponto é contada, e as regras de preferência são uma só.
// ---------------------------------------------------------------------------

async function aMidiaDeCadaPontoEContadaEDita(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  const contagens = () => ({
    "canal.item": midiasDoPonto("canal.item"),
    "pessoa.avatar": midiasDoPonto("pessoa.avatar"),
  });
  await pagina.evaluate(() => {
    window.avisosDeMidia = 0;
    globalThis.addEventListener("seele-mods-midia", () => {
      window.avisosDeMidia += 1;
    });
    window.foto = () => {
      const tela = document.createElement("canvas");
      tela.width = tela.height = 8;
      return tela.toDataURL();
    };
    window.pendentes = [];
    testTable.midia_do_mod = (args) => (args.caminho === "img/falta.png"
      ? Promise.reject({ Recusado: { motivo: "arquivo-nao-declarado" } })
      : new Promise((resolve) => pendentes.push(resolve)));
    // **O retrato tem pendências próprias.** Soltá-lo sozinho é o que separa o
    // aviso do avatar do aviso dos selos, que chega pelo `dono.midiaMudou`.
    window.pendentesDoAvatar = [];
    testTable.ler_imagem_mod = () => new Promise((resolve) => pendentesDoAvatar.push(resolve));
    const a = instancia("mod/a");
    contribuicoesDosMods.registrar({ id: "mod/a" }, a, {
      ponto: "canal.item",
      modo: "adicionar",
      conteudo: [{ forma: "midia", chave: "selo", fonte: "img/selo.png" }],
    });
    window.avatarDeA = contribuicoesDosMods.registrar({ id: "mod/a" }, a, {
      ponto: "pessoa.avatar",
      modo: "substituir",
      alvo: "1",
      conteudo: { doServidor: { canal: 1, campo: "image", pedido: { transporte: "volume", path: "volume:foto" } } },
    });
    desenhar(testTable.snapshot);
  });

  // Dois canais, dois selos; e o retrato da pessoa 1, que aparece em três
  // lugares e carrega uma vez só.
  await esperarQue(
    pagina,
    () => midiasDoPonto("canal.item").carregando === 2 && midiasDoPonto("pessoa.avatar").carregando === 1,
    "os dois selos e o retrato que estão a caminho não foram contados como «carregando»",
    contagens,
  );
  // **O retrato avisa a gestão quando chega.** Ele chega sozinho, com os selos
  // ainda a caminho: soltos juntos, o aviso dos selos bastaria para a
  // conferência passar sem o do `.then` do avatar — e a recusa (R4e, em
  // `contribuicoes-e-camadas.cjs`) só exercita o `.catch`.
  await pagina.evaluate(() => {
    window.avisosDeMidia = 0;
    for (const pronto of pendentesDoAvatar.splice(0)) pronto({ papel: "imagem", uri: foto(), bytes: 64 });
  });
  await esperarQue(
    pagina,
    () => midiasDoPonto("pessoa.avatar").pronta === 1,
    "os bytes do retrato chegaram e ele não foi contado como «pronta»",
    contagens,
  );
  const quandoORetratoChegou = await pagina.evaluate(async () => {
    await new Promise((pronto) => setTimeout(pronto, 0));
    return { avisos: window.avisosDeMidia, selos: midiasDoPonto("canal.item").carregando };
  });
  assert.equal(
    quandoORetratoChegou.selos,
    2,
    "os selos chegaram junto com o retrato, e o aviso do retrato deixou de ser medido sozinho",
  );
  assert.ok(
    quandoORetratoChegou.avisos > 0,
    `o retrato chegou e a gestão não foi avisada (${quandoORetratoChegou.avisos} aviso(s))`,
  );

  await pagina.evaluate(() => {
    for (const pronto of pendentes.splice(0)) pronto({ papel: "imagem", uri: foto(), bytes: 64 });
  });
  await esperarQue(
    pagina,
    () => midiasDoPonto("canal.item").pronta === 2 && midiasDoPonto("pessoa.avatar").pronta === 1,
    "os bytes chegaram e os selos ou o retrato não foram contados como «pronta»",
    contagens,
  );

  // **E avisa quando sai.** Revogar o avatar solta o retrato
  // (`soltarMontagem`): a contagem do ponto zera, e quem a mostra precisa
  // saber, ou a gestão continua dizendo «1 pronta» de um avatar que não existe.
  const quandoOAvatarSaiu = await pagina.evaluate(async () => {
    window.avisosDeMidia = 0;
    contribuicoesDosMods.revogar(avatarDeA.handle);
    await new Promise((pronto) => setTimeout(pronto, 0));
    return { avisos: window.avisosDeMidia, avatar: midiasDoPonto("pessoa.avatar") };
  });
  assert.deepEqual(
    quandoOAvatarSaiu.avatar,
    { carregando: 0, pronta: 0, recusada: 0, motivos: [] },
    "o avatar foi revogado e o retrato dele continuou contado em «pessoa.avatar»",
  );
  assert.ok(
    quandoOAvatarSaiu.avisos > 0,
    `o avatar foi revogado, o retrato saiu, e a gestão não foi avisada (${quandoOAvatarSaiu.avisos} aviso(s))`,
  );

  // **O motivo de um retrato recusado é cortado num lugar só**, em
  // `midiasDoPonto`, e por ponto de código, como as anotações da região: o
  // motivo do retrato vem do Rust ou de uma exceção, sem teto, e um par
  // substituto partido na posição 200 deixaria meio caractere na tela.
  const longo = `${"m".repeat(199)}😀${"n".repeat(100)}`;
  await pagina.evaluate((motivo) => {
    testTable.ler_imagem_mod = () => Promise.reject({ Recusado: { motivo } });
    contribuicoesDosMods.registrar({ id: "mod/a" }, modsCarregados.get("mod/a"), {
      ponto: "pessoa.avatar",
      modo: "substituir",
      alvo: "2",
      conteudo: { doServidor: { canal: 1, campo: "image", pedido: { transporte: "volume", path: "volume:outra" } } },
    });
  }, longo);
  await esperarQue(
    pagina,
    () => midiasDoPonto("pessoa.avatar").recusada === 1,
    "o retrato que o Rust recusou não foi contado como «recusada»",
    contagens,
  );
  const motivoDoRetrato = await pagina.evaluate(() => midiasDoPonto("pessoa.avatar").motivos.join(" | "));
  const pontosDoMotivo = [...motivoDoRetrato.replace(/^mod\/a: /, "")];
  assert.equal(
    motivoDoRetrato,
    `mod/a: ${"m".repeat(199)}😀`,
    "o motivo de um retrato recusado não saiu cortado em 200 pontos de código inteiros: "
    + `${pontosDoMotivo.length} pontos depois do MOD, o último U+${pontosDoMotivo.at(-1)?.codePointAt(0).toString(16).toUpperCase()}`
    + " (o certo: 200, o último U+1F600 — um corte por índice deixa meio par substituto)",
  );

  // Uma recusa conta, e diz o motivo que o Rust deu, com o MOD na frente.
  //
  // **O contador recomeça aqui**, e não lá em cima: esta recusa vem da região
  // de um `canal.item`, pelo `dono.midiaMudou`, e não pelo retrato de avatar.
  // Contado desde o começo, o retrato bastaria para a conferência passar sem
  // o aviso do dono.
  await pagina.evaluate(() => {
    window.avisosDeMidia = 0;
    contribuicoesDosMods.registrar({ id: "mod/a" }, modsCarregados.get("mod/a"), {
      ponto: "canal.item",
      modo: "adicionar",
      conteudo: [{ forma: "midia", chave: "falta", fonte: "img/falta.png" }],
    });
    desenhar(testTable.snapshot);
  });
  await esperarQue(
    pagina,
    () => midiasDoPonto("canal.item").recusada === 2,
    "o arquivo que o Rust recusou não foi contado como «recusada» nos dois canais",
    contagens,
  );
  const motivos = await pagina.evaluate(() => midiasDoPonto("canal.item").motivos.join(" | "));
  assert.equal(motivos, "mod/a: arquivo-nao-declarado", `o motivo da recusa não veio como o Rust o deu: ${motivos}`);
  assert.ok(await pagina.evaluate(() => window.avisosDeMidia > 0), "a mídia mudou de estado e ninguém foi avisado");

  // **Um aviso por volta**, como `avisarQueAMidiaMudou` promete: vinte
  // retratos chegando juntos são um redesenho da gestão, e não vinte.
  const avisosNumaVolta = await pagina.evaluate(async () => {
    window.avisosDeMidia = 0;
    avisarQueAMidiaMudou();
    avisarQueAMidiaMudou();
    avisarQueAMidiaMudou();
    await new Promise((pronto) => setTimeout(pronto, 0));
    return window.avisosDeMidia;
  });
  assert.equal(
    avisosNumaVolta,
    1,
    `três mudanças na mesma volta deram ${avisosNumaVolta} aviso(s), e não um: a gestão redesenharia uma vez por mídia`,
  );

  // **A preferência que o avatar consulta**: a dele, e na falta dela a do cartão.
  const preferencias = await pagina.evaluate(() => {
    escolherApresentacao("pessoa.cartao", "mod/a");
    const herdada = preferenciaConsultadaPara("pessoa.avatar");
    escolherApresentacao("pessoa.avatar", APRESENTACAO_NATIVA);
    const propria = preferenciaConsultadaPara("pessoa.avatar");
    escolherApresentacao("pessoa.avatar", "");
    escolherApresentacao("pessoa.cartao", "");
    return { herdada, propria };
  });
  assert.deepEqual(preferencias, { herdada: "mod/a", propria: ":nativo" }, "o avatar deixou de consultar a própria preferência, e na falta dela a do cartão");

  assert.deepEqual(erros, [], `a página lançou erro durante a contagem da mídia: ${erros.join(" | ")}`);
  await pagina.close();
}

// ---------------------------------------------------------------------------
// «Quem pinta cada lugar», na gestão de MODs.
// ---------------------------------------------------------------------------

/** Espera a linha de um ponto em «quem pinta» dizer isto, e diz o que ela dizia se não disser. */
async function esperarALinha(pagina, ponto, padrao, oQueQuebra) {
  try {
    await pagina.waitForFunction(
      ([qual, fonte]) => new RegExp(fonte).test(
        document.querySelector(`#lista-quem-pinta li[data-ponto="${qual}"]`)?.textContent ?? "",
      ),
      [ponto, padrao.source],
      { timeout: 8000 },
    );
  } catch {
    const dizia = await pagina.evaluate(
      (qual) => document.querySelector(`#lista-quem-pinta li[data-ponto="${qual}"]`)?.textContent ?? "(sem linha)",
      ponto,
    );
    throw new Error(`${oQueQuebra} — a linha de «${ponto}» dizia: ${dizia}`);
  }
}

async function quemPintaCadaLugar(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  await pagina.evaluate(() => {
    window.foto = () => {
      const tela = document.createElement("canvas");
      tela.width = tela.height = 8;
      return tela.toDataURL();
    };
    window.pendentes = [];
    testTable.midia_do_mod = (args) => (args.caminho === "img/falta.png"
      ? Promise.reject({ Recusado: { motivo: "arquivo-nao-declarado" } })
      : new Promise((resolve) => pendentes.push(resolve)));
    const a = instancia("mod/a");
    const b = instancia("mod/b");
    contribuicoesDosMods.registrar({ id: "mod/a" }, a, {
      ponto: "pessoa.cartao", modo: "substituir", prioridade: 10,
      conteudo: [{ forma: "texto", dentro: "cartão de A" }],
    });
    // O cartão de B tem mídia: quando B perde, ela continua montada — e não
    // pode ser dita como mídia de quem pinta.
    contribuicoesDosMods.registrar({ id: "mod/b" }, b, {
      ponto: "pessoa.cartao", modo: "substituir", prioridade: 5,
      conteudo: [{ forma: "texto", dentro: "cartão de B" }, { forma: "midia", chave: "rosto", fonte: "img/rosto.png" }],
    });
    contribuicoesDosMods.registrar({ id: "mod/a" }, a, {
      ponto: "canal.item", modo: "adicionar",
      conteudo: [{ forma: "midia", chave: "selo", fonte: "img/selo.png" }],
    });
    desenhar(testTable.snapshot);
  });
  await abrirOsModsDaConfiguracao(pagina);
  await pagina.click("#mods-aba-diagnostico");
  const linha = (ponto) => pagina.textContent(`#lista-quem-pinta li[data-ponto="${ponto}"]`);

  // Um lugar por ponto da API, lido da tabela: as regiões da API 6 (tarefa 5)
  // somam pontos, e um número fixo aqui mediria a tabela de ontem.
  const pontos = await pagina.evaluate(() => Object.keys(PONTOS_DE_CONTRIBUICAO));
  assert.ok(pontos.length >= 12, `a tabela de pontos encolheu para ${pontos.length}: a leitura quebrou`);
  assert.equal(
    await pagina.locator("#lista-quem-pinta > li").count(),
    pontos.length,
    "a aba não mostra um lugar para cada ponto da API",
  );
  for (const ponto of pontos) {
    assert.equal(
      await pagina.locator(`#lista-quem-pinta > li[data-ponto="${ponto}"]`).count(),
      1,
      `a aba não mostra «${ponto}»`,
    );
  }

  let cartao = await linha("pessoa.cartao");
  assert.match(cartao, /Visual de mod\/a/, `sem preferência, quem vale é o de maior prioridade: ${cartao}`);
  assert.match(cartao, /pediram e não receberam: mod\/b/, `quem perdeu a disputa não foi dito: ${cartao}`);
  assert.match(cartao, /Preferência deste aparelho: automático/, `a preferência automática não foi dita: ${cartao}`);

  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", "mod/b"));
  cartao = await linha("pessoa.cartao");
  assert.match(cartao, /Visual de mod\/b/, `com mod/b escolhido, ele não foi dito como quem desenha: ${cartao}`);
  assert.match(cartao, /pediram e não receberam: mod\/a/, `com mod/b escolhido, mod/a não foi dito como quem perdeu: ${cartao}`);
  assert.match(cartao, /Preferência deste aparelho: mod\/b/, `a escolha desta máquina não foi dita: ${cartao}`);
  await esperarALinha(pagina, "pessoa.cartao", /Imagens e sons: \d+ carregando$/, "o cartão de mod/b, escolhido, não montou a mídia dele");

  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", APRESENTACAO_NATIVA));
  cartao = await linha("pessoa.cartao");
  assert.match(cartao, /Visual padrão, por escolha deste aparelho/, `o SEELE escolhido não foi dito como quem desenha: ${cartao}`);
  assert.match(cartao, /Preferência deste aparelho: visual padrão/, `o valor reservado «o SEELE desenha» não foi dito: ${cartao}`);
  // **A mídia é de quem pinta.** O cartão de mod/b continua montado, com a
  // mídia a caminho, e quem pinta é o SEELE.
  assert.match(
    cartao,
    /Nenhuma imagem ou som em uso$/,
    `a mídia do cartão de mod/b, que perdeu, foi dita ao lado de «o SEELE desenha»: ${cartao}`,
  );
  assert.match(await linha("pessoa.avatar"), /O cartão de cada pessoa/, "a preferência que o avatar herda do cartão não foi dita");

  // **A mídia acompanha a tela.** Dois canais, dois selos carregando; os bytes
  // chegam e a aba muda sozinha.
  await esperarALinha(pagina, "canal.item", /Imagens e sons: 2 carregando/, "os dois selos em voo não foram contados");
  await pagina.evaluate(() => {
    for (const pronto of pendentes.splice(0)) pronto({ papel: "imagem", uri: foto(), bytes: 64 });
  });
  await esperarALinha(pagina, "canal.item", /Imagens e sons: 2 prontas/, "os bytes chegaram e a aba não se redesenhou");

  // Uma recusa diz o motivo que o Rust deu, com o MOD na frente.
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/b" }, modsCarregados.get("mod/b"), {
      ponto: "canal.item", modo: "adicionar",
      conteudo: [{ forma: "midia", chave: "falta", fonte: "img/falta.png" }],
    });
    desenhar(testTable.snapshot);
  });
  await esperarALinha(
    pagina,
    "canal.item",
    /2 recusadas — mod\/b: arquivo-nao-declarado/,
    "a recusa não disse o motivo que o Rust deu, com o MOD na frente",
  );
  assert.match(await linha("canal.item"), /Acrescentam: mod\/a, mod\/b/, "quem acrescenta a um lugar não foi dito");

  // Um lugar sem MOD fica na lista, e diz que está vazio.
  assert.match(await linha("compositor.ferramentas"), /Nenhum mod muda esta parte/, "um lugar sem MOD não disse que está vazio");

  // **O registro também redesenha a aba.** Um MOD que passa a usar um lugar
  // sem mídia nenhuma não dispara o aviso da mídia: só o `aoMudar` do registro
  // leva a mudança à tela.
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/a" }, modsCarregados.get("mod/a"), {
      ponto: "compositor.ferramentas", modo: "adicionar",
      conteudo: [{ forma: "texto", dentro: "ferramenta de A" }],
    });
  });
  await esperarALinha(
    pagina,
    "compositor.ferramentas",
    /Acrescentam: mod\/a/,
    "um MOD passou a usar um lugar, sem mídia, e a aba não se redesenhou",
  );

  // **O caso parcial.** O avatar é por pessoa: mod/b desenha a Lia (2) e mod/a
  // o Alex (1) — os dois que o retrato da bancada mostra com quadrado de
  // avatar. No automático cada um desenha quem declarou, e os dois retratos
  // chegam.
  await pagina.evaluate(() => {
    escolherApresentacao("pessoa.cartao", "");
    testTable.ler_imagem_mod = () => Promise.resolve({ papel: "imagem", uri: foto(), bytes: 64 });
    const avatar = (alvo) => ({
      ponto: "pessoa.avatar", modo: "substituir", alvo,
      conteudo: { doServidor: { canal: 1, campo: "image", pedido: { transporte: "volume", path: `volume:${alvo}` } } },
    });
    contribuicoesDosMods.registrar({ id: "mod/b" }, modsCarregados.get("mod/b"), avatar("2"));
    contribuicoesDosMods.registrar({ id: "mod/a" }, modsCarregados.get("mod/a"), avatar("1"));
  });
  await esperarALinha(pagina, "pessoa.avatar", /Imagens e sons: 2 prontas$/, "os retratos de mod/b e de mod/a, cada um de quem o declarou, não chegaram");
  let avatar = await linha("pessoa.avatar");
  assert.match(
    avatar,
    /Visual de mod\/b e mod\/a, cada um para as pessoas que indicou/,
    `no automático, cada MOD de avatar desenha quem declarou, e a linha não disse: ${avatar}`,
  );
  assert.doesNotMatch(
    avatar,
    /os outros veem o visual padrão/,
    `toda pessoa declarada tem quem a desenhe, e a linha disse que o SEELE desenha alguma: ${avatar}`,
  );

  // Com mod/b escolhido, o Alex — que só mod/a declarou — fica com o SEELE.
  // mod/b está de pé e desenha a Lia: nem «o SEELE desenha» do ponto inteiro,
  // nem «ele não está de pé». E o retrato de mod/a, que já tinha chegado,
  // continua montado sem pintar ninguém.
  await pagina.evaluate(() => escolherApresentacao("pessoa.avatar", "mod/b"));
  avatar = await linha("pessoa.avatar");
  assert.match(
    avatar,
    /Visual de mod\/b, para as pessoas que o mod indicou; os outros veem o visual padrão/,
    `com mod/b escolhido, o Alex (que só mod/a declarou) é desenhado pelo SEELE, e a linha não disse: ${avatar}`,
  );
  assert.match(avatar, /pediram e não receberam: mod\/a/, `com mod/b escolhido, mod/a não foi dito como quem perdeu: ${avatar}`);
  assert.doesNotMatch(avatar, /não está ativo/, `mod/b desenha a Lia e foi dito como quem não está de pé: ${avatar}`);
  assert.match(
    avatar,
    /Imagens e sons: 1 pronta$/,
    `o retrato de mod/a, que perdeu, foi contado como mídia de quem pinta: ${avatar}`,
  );

  // **O tema da API 3 não pinta mais a sessão** (o corte da API 6; tarefa 13
  // do plano da F3). Era o caminho do ESTILO 3.x: a `SeeleUI.tema` virava a
  // mensagem «tema», e `atenderOMod` pintava a sessão para um MOD da API 3. O
  // pacote dela não carrega mais, e o anfitrião recusa a mensagem pela versão;
  // a sessão não muda de cor, e a aparência não diz «em vigor (API 3)». O
  // tema de um servidor, na 6, é o da metade de servidor (`mundo.tema`).
  const tema = await pagina.evaluate(async () => {
    await atenderOMod({ id: "mod/estilo", hash: "mod-estilo", api: 3 }, instancia("mod/estilo"), {
      n: 1, tipo: "tema", valores: { acento: "#ff8800" },
    });
    return {
      cor: $("tela-sessao").style.getPropertyValue("--seele-laranja-nerv"),
      resposta: eventosDoMod.find((e) => e.mod === "mod/estilo" && e.tipo === "resposta"),
    };
  });
  assert.notEqual(tema.cor, "#ff8800", `um pacote da API 3 pintou a sessão: ${JSON.stringify(tema)}`);
  assert.equal(tema.resposta?.ok, false, `o tema da API 3 foi aceito: ${JSON.stringify(tema)}`);
  assert.match(String(tema.resposta?.erro ?? ""), /não existe na API 3/,
    `a recusa do tema da API 3 não disse a versão: ${JSON.stringify(tema)}`);
  assert.doesNotMatch(await linha("servidor.aparencia"), /em vigor \(API 3\)/,
    "a aparência disse que um tema da API 3 está em vigor, e nenhum está");

  assert.deepEqual(erros, [], `a página lançou erro durante «quem pinta cada lugar»: ${erros.join(" | ")}`);
  await pagina.close();
}

/**
 * **As páginas de cada MOD aparecem na aba** (pendência 49, item 5).
 * `desenharQuemPinta` desenha, logo abaixo dos lugares, o bloco que soma a
 * mídia das páginas de cada MOD (`desenharAMidiaDosMods`). A bancada de node
 * mede a soma e as frases; esta mede que a aba as desenha, com uma recusa em
 * cada uma de duas páginas do mesmo MOD. (A faixa da API 3, a região, somava
 * aqui também, e saiu com ela.)
 */
async function asPaginasDeCadaModAparecemNaAba(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  await pagina.evaluate(() => {
    testTable.midia_do_mod = (args) => Promise.reject({ Recusado: { motivo: `${args.caminho} não está no pacote` } });
    const x = instancia("mod/x");
    const mod = { id: "mod/x", hash: "mod-x" };
    const conjunto = superficiesDoMod(mod, x);
    conjunto.criar({ id: "ficha", tipo: "pagina", titulo: "Ficha de X" });
    conjunto.de("ficha").montar([{ forma: "midia", chave: "na-ficha", fonte: "img/ficha.png" }]);
    conjunto.criar({ id: "mesa", tipo: "pagina", titulo: "Mesa de X" });
    conjunto.de("mesa").montar([{ forma: "midia", chave: "na-pagina", fonte: "img/pagina.png" }]);
  });
  await abrirOsModsDaConfiguracao(pagina);
  await pagina.click("#mods-aba-diagnostico");
  const bloco = () => document.querySelector('#lista-quem-pinta + ul[data-midia-dos-mods="sim"]')?.textContent ?? "(sem bloco)";
  await esperarQue(
    pagina,
    () => /as páginas de mod\/x: 2 recusadas — img\/ficha\.png não está no pacote; img\/pagina\.png não está no pacote/
      .test(document.querySelector('#lista-quem-pinta + ul[data-midia-dos-mods="sim"]')?.textContent ?? ""),
    "a aba DIAGNÓSTICO não desenhou, abaixo dos lugares, o bloco das páginas de mod/x com as duas recusas e os "
      + "motivos: a mídia recusada das páginas de um MOD chega ao seele.log e ao MOD, e não à aba",
    bloco,
  );
  assert.deepEqual(erros, [], `a página lançou erro durante o bloco das páginas: ${erros.join(" | ")}`);
  await pagina.close();
}

/**
 * **A recusa pelo teto de bytes diz os números à aba** (T8 m1 da revisão ampla
 * do Plano 1D). O MOD e o registro recebiam «N bytes somados aos M já
 * montados passam do teto de T»; a anotação que a aba lê dizia só o teto, e
 * quem abria a aba não sabia se a mídia era grande demais ou se as outras já
 * tinham ocupado o lugar. Numa página — era a região da API 3, até ela sair —,
 * as três formas que montam bytes, com o teto que o `v6.json` dá a cada uma
 * (`superficies.limites-o-que-e`): o fundo de uma caixa
 * (`montarFundoDeMidia`) e o retrato (`montarRetrato`) pelo bolso da
 * superfície, de 24 MiB; a mídia (`montarMidia`) pelos 10 MiB dela. A
 * anotação de cada uma é lida no renderer.
 *
 * **E as recusas pelo mesmo teto ocupam uma vaga só na aba** (M6 da revisão
 * do K3). A aba guarda até três motivos, iguais pelo texto: com os números,
 * cada recusa pelo teto virava um texto diferente, e três delas tiravam da aba
 * o motivo de outro tipo — aqui, um arquivo que não está no pacote. A vaga
 * leva os números da primeira, na ordem em que as mídias foram montadas, e
 * quantas mais o mesmo teto recusou.
 */
async function aRecusaPeloTetoDeBytesDizOsNumeros(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  const MIB = 1024 * 1024;
  const medido = await pagina.evaluate(async (mib) => {
    const foto = () => {
      const tela = document.createElement("canvas");
      tela.width = tela.height = 8;
      return tela.toDataURL();
    };
    const teto = PERFIS_DE_RENDER.superficie.bytesDeMidia;
    const daMidia = LIMITES_DA_REGIAO.bytesDeMidia;
    const tamanhos = {
      "img/retrato.png": teto + mib, "img/fundo.png": teto + 2 * mib, "img/retrato-2.png": teto + 3 * mib,
      "img/grande.png": daMidia + mib,
    };
    testTable.midia_do_mod = (args) => (tamanhos[args.caminho]
      ? Promise.resolve({ papel: "imagem", uri: foto(), bytes: tamanhos[args.caminho] })
      : Promise.reject({ Recusado: { motivo: `${args.caminho} não está no pacote` } }));
    const pagina = (id, declaracao) => {
      const conjunto = superficiesDoMod({ id, hash: id.replace("/", "-") }, instancia(id));
      conjunto.criar({ id: "mesa", tipo: "pagina", titulo: `Mesa de ${id}` });
      conjunto.de("mesa").montar(declaracao);
      return () => conjunto.de("mesa")?.renderer;
    };
    const daT = pagina("mod/t", [
      { forma: "retrato", chave: "retrato", fonte: "img/retrato.png", inicial: "T" },
      { forma: "caixa", chave: "fundo", fundoDeMidia: { fonte: "img/fundo.png" }, dentro: [{ forma: "texto", dentro: "F" }] },
      { forma: "retrato", chave: "retrato-2", fonte: "img/retrato-2.png", inicial: "U" },
      { forma: "midia", chave: "falta", fonte: "img/falta.png" },
    ]);
    const daU = pagina("mod/u", [{ forma: "midia", chave: "grande", fonte: "img/grande.png" }]);
    const recusados = (renderer) => (renderer?.midiasAnotadas() ?? []).filter((a) => a.situacao === "recusada");
    for (let volta = 0; volta < 20; volta += 1) {
      if (recusados(daT()).length === 4 && recusados(daU()).length === 1) break;
      await new Promise((pronto) => setTimeout(pronto, 25));
    }
    return {
      teto,
      daMidia,
      anotados: recusados(daT()).map((a) => a.motivo),
      daGrande: recusados(daU()).map((a) => a.motivo),
      soma: midiasDasPaginas(superficiesDosMods).get("mod/t") ?? null,
    };
  }, MIB);
  const { teto, daMidia } = medido;
  const passa = (bytes, de) => `${bytes} bytes somados aos 0 já montados passam do teto de ${de} bytes de mídia deste lugar`;
  const esperados = [1, 2, 3].map((n) => passa(teto + n * MIB, teto));
  assert.equal(
    medido.anotados.length,
    4,
    "o retrato, o fundo e o outro retrato de 1, 2 e 3 MiB acima do bolso da página, e o arquivo que não está no "
      + `pacote, não foram os quatro recusados: ${JSON.stringify(medido.anotados)}`,
  );
  assert.deepEqual(
    medido.anotados.filter((motivo) => motivo.includes("teto")).sort(),
    esperados,
    "a recusa pelo teto de bytes foi anotada sem os números — quanto a mídia tinha e quanto já estava montado —, "
      + "e quem abre a aba não sabe se a mídia era grande demais ou se o lugar já estava cheio",
  );
  assert.deepEqual(
    medido.daGrande,
    [passa(daMidia + MIB, daMidia)],
    "a mídia acima dos 10 MiB dela, numa página, não foi recusada com os números e com o teto que o v6.json dá a "
      + `ela: ${JSON.stringify(medido.daGrande)}`,
  );
  assert.deepEqual(
    medido.soma?.motivos,
    [`${esperados[0]} (e mais 2 recusas pelo mesmo teto)`, "img/falta.png não está no pacote"],
    "três recusas pelo mesmo teto ocuparam vagas diferentes na aba, e o motivo de outro tipo — o arquivo que não "
      + "está no pacote — saiu dela; ou a vaga do teto perdeu os números ou a conta das outras: "
      + `${JSON.stringify(medido.soma)}`,
  );
  assert.equal(medido.soma?.recusada, 4, `a aba não contou as quatro recusas: ${JSON.stringify(medido.soma)}`);
  assert.deepEqual(erros, [], `a página lançou erro durante a recusa pelo teto de bytes: ${erros.join(" | ")}`);
  await pagina.close();
}

/**
 * **«Não está de pé» só de quem não está carregado** (I-3 da revisão ampla do
 * Plano 1D). A disputa diz `ausente` quando o escolhido não tem candidata no
 * lugar, e a aba traduzia isso sempre por «não está de pé» — de um MOD de pé,
 * desenhando outro lugar na mesma tela. Os três casos medidos na revisão, na
 * página: o avatar que herda a escolha do cartão (o comum), o escolhido que
 * revogou o cartão e segue rodando, e o escolhido que só acrescenta.
 */
async function oEscolhidoDePeNaoEDitoComoQuemNaoEstaDePe(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  await pagina.evaluate(() => {
    const foto = () => {
      const tela = document.createElement("canvas");
      tela.width = tela.height = 8;
      return tela.toDataURL();
    };
    testTable.ler_imagem_mod = () => Promise.resolve({ papel: "imagem", uri: foto(), bytes: 64 });
    const a = instancia("mod/a");
    const b = instancia("mod/b");
    instancia("mod/c");
    const avatar = (alvo) => ({
      ponto: "pessoa.avatar", modo: "substituir", alvo,
      conteudo: { doServidor: { canal: 1, campo: "image", pedido: { transporte: "volume", path: `volume:${alvo}` } } },
    });
    window.cartaoDeA = contribuicoesDosMods.registrar({ id: "mod/a" }, a, {
      ponto: "pessoa.cartao", modo: "substituir", prioridade: 10, conteudo: [{ forma: "texto", dentro: "A" }],
    });
    contribuicoesDosMods.registrar({ id: "mod/b" }, b, {
      ponto: "pessoa.cartao", modo: "substituir", prioridade: 5, conteudo: [{ forma: "texto", dentro: "B" }],
    });
    contribuicoesDosMods.registrar({ id: "mod/b" }, b, avatar("1"));
    contribuicoesDosMods.registrar({ id: "mod/b" }, b, avatar("2"));
    desenhar(testTable.snapshot);
  });
  await abrirOsModsDaConfiguracao(pagina);
  await pagina.click("#mods-aba-diagnostico");

  // A herança: o cartão é de mod/a por escolha, e o avatar segue essa escolha.
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", "mod/a"));
  await esperarALinha(
    pagina,
    "pessoa.avatar",
    /A escolha de «O cartão de cada pessoa» é mod\/a, que não muda as fotos: usando o visual padrão/,
    "o avatar herdou a escolha do cartão, mod/a, que está de pé e não desenha avatares, e a aba não disse isso",
  );
  await esperarALinha(pagina, "pessoa.cartao", /Visual de mod\/a/, "o cartão de mod/a, escolhido, não foi dito como quem desenha");

  // O revogado: mod/a tira o cartão e continua rodando.
  await pagina.evaluate(() => contribuicoesDosMods.revogar(cartaoDeA.handle));
  await esperarALinha(
    pagina,
    "pessoa.cartao",
    /Você escolheu mod\/a, que está ativo mas não muda esta parte: usando o visual padrão/,
    "mod/a, escolhido, revogou o cartão e continua de pé, e a aba não disse isso",
  );

  // Quem só acrescenta: mod/c põe um selo no cartão da Lia, e é o escolhido.
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/c" }, modsCarregados.get("mod/c"), {
      ponto: "pessoa.cartao", modo: "adicionar", alvo: "2", conteudo: [{ forma: "texto", dentro: "selo de C" }],
    });
    escolherApresentacao("pessoa.cartao", "mod/c");
  });
  await esperarALinha(
    pagina,
    "pessoa.cartao",
    /Você escolheu mod\/c, que está ativo mas não muda esta parte: usando o visual padrão.*Acrescentam: mod\/c/,
    "mod/c, escolhido, só acrescenta ao cartão e está de pé, e a aba não disse isso",
  );
  const naoEstaDePe = await pagina.evaluate(() => [...document.querySelectorAll("#lista-quem-pinta li")]
    .map((li) => li.textContent)
    .filter((texto) => texto.includes("não está ativo")));
  assert.deepEqual(
    naoEstaDePe,
    [],
    `com mod/a, mod/b e mod/c de pé, a aba disse de algum deles que não está de pé: ${naoEstaDePe.join(" || ")}`,
  );
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", ""));

  assert.deepEqual(erros, [], `a página lançou erro com o escolhido de pé: ${erros.join(" | ")}`);
  await pagina.close();
}

// ---------------------------------------------------------------------------
// «Quem desenha o que», na gestão de MODs.
// ---------------------------------------------------------------------------

/** O texto, a nota de quem perdeu e os botões da linha de um ponto em «quem desenha o que». */
function linhaDaGestao(pagina, ponto) {
  return pagina.evaluate((nome) => {
    desenharApresentacoes();
    const item = [...document.querySelectorAll("#lista-apresentacoes > li")]
      .find((li) => li.querySelector(".mods-id")?.textContent === nome);
    return {
      estado: item?.querySelector(".mods-versao")?.textContent ?? "(sem linha)",
      nota: item?.querySelector(".nota")?.textContent ?? "",
      // As ações oferecidas: as opções do seletor que não são a escolha em
      // vigor (0.19: um seletor por lugar, no lugar de um botão por ação).
      botoes: [...(item?.querySelectorAll("select.mods-seletor option:not([data-atual])") ?? [])].map((o) => o.dataset.rotulo),
    };
  }, ponto);
}

async function quemDesenhaOQueDizAEscolhaDestaMaquina(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  await pagina.evaluate(() => {
    const a = instancia("mod/a");
    const b = instancia("mod/b");
    contribuicoesDosMods.registrar({ id: "mod/a" }, a, {
      ponto: "pessoa.cartao", modo: "substituir", prioridade: 10, conteudo: [{ forma: "texto", dentro: "A" }],
    });
    contribuicoesDosMods.registrar({ id: "mod/b" }, b, {
      ponto: "pessoa.cartao", modo: "substituir", prioridade: 5, conteudo: [{ forma: "texto", dentro: "B" }],
    });
  });
  const cartao = "O cartão de cada pessoa";

  // **A escolha desta máquina é a deste servidor.** A preferência é gravada
  // com o destino na chave (`chaveDaPreferencia`), e a gestão a lia pelo ponto
  // só: dizia «(escolha automática)» de qualquer escolha, e o botão de voltar
  // ao automático nunca aparecia.
  let linha = await linhaDaGestao(pagina, cartao);
  assert.equal(
    linha.estado,
    "Visual de mod/a (automático)",
    `sem escolha, quem vale é o de maior prioridade, e a gestão disse outra coisa: ${linha.estado}`,
  );
  assert.ok(
    !linha.botoes.includes("Escolher automaticamente"),
    `no automático, a gestão ofereceu voltar ao automático: ${linha.botoes.join(", ")}`,
  );

  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", "mod/b"));
  linha = await linhaDaGestao(pagina, cartao);
  assert.equal(
    linha.estado,
    "Visual de mod/b",
    `com mod/b escolhido nesta máquina, a gestão não disse que ele apresenta por escolha: ${linha.estado}`,
  );
  assert.ok(
    linha.botoes.includes("Escolher automaticamente") && linha.botoes.includes("Usar mod/a"),
    `com mod/b escolhido, a gestão não ofereceu voltar ao automático nem trocar para mod/a: ${linha.botoes.join(", ")}`,
  );

  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", APRESENTACAO_NATIVA));
  linha = await linhaDaGestao(pagina, cartao);
  assert.equal(
    linha.estado,
    "Visual padrão do SEELE: nenhum mod muda esta parte",
    `com o SEELE escolhido nesta máquina, a gestão não disse que o SEELE desenha: ${linha.estado}`,
  );
  assert.ok(
    linha.botoes.includes("Escolher automaticamente") && !linha.botoes.includes("Usar visual padrão"),
    `com o SEELE escolhido, a gestão não ofereceu voltar ao automático, ou ofereceu o que já vale: ${linha.botoes.join(", ")}`,
  );
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", ""));

  // **«Usar» só quem pode desenhar o lugar** (I-3 da revisão ampla do Plano
  // 1D). mod/c e mod/d só acrescentam ao cartão: escolhê-los não os faz
  // desenhar nada, e o SEELE passa a desenhar. (Na API 3, o mod/d que dava
  // cartões por `SeeleUI.cartoes` ganhava «usar»; o caminho saiu com ela.)
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/c" }, instancia("mod/c"), {
      ponto: "pessoa.cartao", modo: "adicionar", alvo: "2", conteudo: [{ forma: "texto", dentro: "selo de C" }],
    });
    contribuicoesDosMods.registrar({ id: "mod/d" }, instancia("mod/d"), {
      ponto: "pessoa.cartao", modo: "adicionar", alvo: "2", conteudo: [{ forma: "texto", dentro: "selo de D" }],
    });
  });
  linha = await linhaDaGestao(pagina, cartao);
  assert.ok(
    !linha.botoes.includes("Usar mod/c") && !linha.botoes.includes("Usar mod/d") && linha.botoes.includes("Usar mod/b"),
    "a gestão ofereceu «usar» a um MOD que só acrescenta ao cartão, ou deixou de oferecer a quem o substitui: "
      + `${linha.botoes.join(", ")}`,
  );

  // E quem foi escolhido, está de pé e não substitui o lugar não é dito como
  // quem não está de pé — esse é só o escolhido que não está carregado.
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", "mod/c"));
  linha = await linhaDaGestao(pagina, cartao);
  assert.equal(
    linha.estado,
    "Você escolheu mod/c, que está ativo mas não muda esta parte: usando o visual padrão",
    `mod/c, escolhido, está de pé e só acrescenta, e a gestão disse outra coisa: ${linha.estado}`,
  );
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", "mod/z"));
  linha = await linhaDaGestao(pagina, cartao);
  assert.equal(
    linha.estado,
    "Você escolheu mod/z, mas ele não está ativo: usando o visual padrão",
    `mod/z, escolhido, não está carregado, e a gestão não disse que ele não está de pé: ${linha.estado}`,
  );

  // **O escolhido que desenha só quem declarou** (D-I1 da revisão do Lote
  // Diagnóstico). mod/e substitui só o cartão da Lia (2), e mod/a e mod/b o de
  // todos. A gestão oferece «USAR mod/e»; apertado, mod/e desenha a Lia e o
  // SEELE desenha os outros — e a gestão dizia que mod/e «não substitui este
  // lugar», escondendo «USAR APRESENTAÇÃO DO SEELE» e a nota de quem perdeu,
  // com a aba DIAGNÓSTICO logo abaixo dizendo que mod/e desenha a Lia.
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/e" }, instancia("mod/e"), {
      ponto: "pessoa.cartao", modo: "substituir", alvo: "2", conteudo: [{ forma: "texto", dentro: "E" }],
    });
    escolherApresentacao("pessoa.cartao", "");
  });
  linha = await linhaDaGestao(pagina, cartao);
  assert.ok(
    linha.botoes.includes("Usar mod/e"),
    `mod/e substitui o cartão da Lia, e a gestão não ofereceu escolhê-lo: ${linha.botoes.join(", ")}`,
  );
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", "mod/e"));
  linha = await linhaDaGestao(pagina, cartao);
  assert.equal(
    linha.estado,
    "Visual de mod/e, para as pessoas que o mod indicou; os outros veem o visual padrão",
    `mod/e, escolhido, desenha a Lia e o SEELE desenha os outros, e a gestão disse outra coisa: ${linha.estado}`,
  );
  assert.ok(
    linha.botoes.includes("Usar visual padrão")
      && linha.botoes.includes("Escolher automaticamente")
      && !linha.botoes.includes("Usar mod/e"),
    "com mod/e escolhido e desenhando a Lia, a gestão escondeu «usar apresentação do SEELE» ou «decidir "
      + `automaticamente», ou ofereceu de novo o que já vale: ${linha.botoes.join(", ")}`,
  );
  assert.match(
    linha.nota,
    /Outros mods também querem mudar esta parte: mod\/a, mod\/b\./,
    `com mod/e escolhido, mod/a e mod/b pediram o cartão e não o receberam, e a gestão não disse: «${linha.nota}»`,
  );
  // E a aba DIAGNÓSTICO, que lê o mesmo registro e a mesma escolha, diz o
  // mesmo: uma não desmente a outra.
  const naAba = await pagina.evaluate(() => frasesDeQuemPinta(
    quemPintaCadaPonto().find((l) => l.ponto === "pessoa.cartao"),
  )[0]);
  assert.equal(
    naAba,
    "Visual de mod/e, para as pessoas que o mod indicou; os outros veem o visual padrão",
    `com mod/e escolhido, a aba DIAGNÓSTICO não disse que ele desenha a Lia — a gestão e a aba se desmentem: ${naAba}`,
  );
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", ""));

  assert.deepEqual(erros, [], `a página lançou erro em «quem desenha o que»: ${erros.join(" | ")}`);
  await pagina.close();
}

// ---------------------------------------------------------------------------
// O modo de desenvolvedor contorna sem tomar nada.
// ---------------------------------------------------------------------------

async function oModoDeDesenvolvedorContornaSemTomarNada(navegador, servidor) {
  const { pagina, erros } = await abrirASessao(navegador, servidor);
  await pagina.evaluate(() => {
    // Um MOD que acrescenta ao item de canal: o contorno cerca o contêiner com
    // o conteúdo do MOD dentro, e o clique tem de atravessar os dois.
    contribuicoesDosMods.registrar({ id: "mod/a" }, instancia("mod/a"), {
      ponto: "canal.item",
      modo: "adicionar",
      conteudo: [{ forma: "texto", dentro: "A" }],
    });
    desenhar(testTable.snapshot);
  });
  assert.equal(
    await pagina.evaluate(() => $("contornos-dos-pontos").hidden),
    true,
    "os contornos apareceram sem ninguém ligar o modo",
  );

  // Liga pela configuração, como quem usa liga.
  await abrirOsModsDaConfiguracao(pagina);
  await pagina.click("#mods-aba-diagnostico");
  await pagina.click("#mods-modo-desenvolvedor");
  // E fecha como quem usa fecha, de volta à sessão.
  await pagina.evaluate(() => fecharServer());
  assert.equal(await pagina.evaluate(() => $("tela-server").hidden), true, "a configuração não fechou");
  await esperarQue(
    pagina,
    () => document.querySelectorAll('.contorno-de-ponto[data-ponto="canal.item"]').length === 2,
    "ligar o modo pela configuração não contornou os dois canais",
    () => [...document.querySelectorAll(".contorno-de-ponto")].map((c) => c.dataset.ponto),
  );
  const vistos = await pagina.evaluate(() => [
    ...new Set([...document.querySelectorAll(".contorno-de-ponto")].map((c) => c.dataset.ponto)),
  ]);
  for (const ponto of [
    "canal.cabecalho", "canal.item", "compositor.ferramentas", "pessoa.avatar",
    "pessoa.cartao", "pessoa.identidade", "sala.acoes", "servidor.aparencia",
  ]) {
    assert.ok(vistos.includes(ponto), `o contorno de «${ponto}» não apareceu; apareceram: ${vistos.join(", ")}`);
  }
  // **As ações sobre a pessoa moram na ficha dela** desde a 0.19 (`6445d953`:
  // a linha abre a pessoa num modal), e o contorno as acha lá quando a ficha
  // abre — o mesmo seletor de `CONTEINERES_DOS_PONTOS`.
  await pagina.evaluate(() => abrirFichaDaPessoa(2));
  await esperarQue(
    pagina,
    () => document.querySelector('.contorno-de-ponto[data-ponto="pessoa.acoes"]') !== null,
    "com a ficha aberta, o contorno de «pessoa.acoes» não apareceu",
    () => [...document.querySelectorAll(".contorno-de-ponto")].map((c) => c.dataset.ponto),
  );
  await pagina.evaluate(() => fecharFichaDaPessoa({ devolverOFoco: false }));
  assert.equal(
    await pagina.evaluate(() => localStorage.getItem("seele.mods.desenvolvedor")),
    "sim",
    "ligar o modo não ficou guardado nesta máquina",
  );

  // **Nada na camada é focável.** O `aria-hidden` tira os contornos do leitor
  // de tela, e não da tabulação: um botão ali dentro seria uma parada de Tab
  // invisível, e com o foco nele a barra de espaço deixa de falar.
  const focaveis = await pagina.evaluate(() => {
    const camada = $("contornos-dos-pontos");
    return [camada, ...camada.querySelectorAll("*")]
      .filter((no) => no.tabIndex >= 0)
      .map((no) => `${no.tagName.toLowerCase()}.${no.className}`);
  });
  assert.deepEqual(
    focaveis,
    [],
    `a camada dos contornos ganhou algo focável: ${focaveis.join(", ")}`,
  );

  // **O foco fica com quem escreve**, mesmo com a página mudando embaixo.
  await pagina.focus("#campo-mensagem");
  await pagina.evaluate(() => desenhar(testTable.snapshot));
  await pagina.evaluate(() => new Promise((pronto) => requestAnimationFrame(() => requestAnimationFrame(pronto))));
  assert.equal(
    await pagina.evaluate(() => document.activeElement?.id),
    "campo-mensagem",
    "redesenhar os contornos tirou o foco do campo de escrever — e com ele a barra de espaço, que fala",
  );

  // **O clique atravessa.** O meio do canal 2 é do canal, e apertar ali o abre.
  const alvo = await pagina.evaluate(() => {
    const botao = document.querySelector('#lista-linhas button[data-linha="2"]');
    const caixa = botao.getBoundingClientRect();
    const x = caixa.left + caixa.width / 2;
    const y = caixa.top + caixa.height / 2;
    const achado = document.elementFromPoint(x, y);
    return {
      x,
      y,
      de: achado?.closest?.('button[data-linha="2"]') ? "canal" : String(achado?.className ?? achado),
    };
  });
  assert.equal(alvo.de, "canal", `o meio do canal é de «${alvo.de}»: o contorno está pegando o clique`);
  await pagina.mouse.click(alvo.x, alvo.y);
  await esperarQue(
    pagina,
    () => testCalls.some((c) => c.cmd === "open_channel" && c.args?.channel === 2),
    "o clique no meio do canal 2, com o contorno por cima, não abriu o canal",
  );

  // **Guardado nesta máquina**: a janela reaberta volta com o modo ligado.
  await pagina.reload();
  await prepararASessao(pagina);
  assert.equal(
    await pagina.evaluate(() => $("mods-modo-desenvolvedor").checked),
    true,
    "a marca da configuração voltou desmarcada com o modo guardado como ligado",
  );
  await esperarQue(
    pagina,
    () => document.querySelectorAll(".contorno-de-ponto").length > 0,
    "a janela reaberta, com o modo guardado como ligado, não desenhou contorno nenhum",
  );

  // **O contorno é do que se vê.** Uma conversa longa, rolada até o fim: os
  // retratos que a rolagem levou para cima da lista continuam com caixa na
  // janela — sobre o cabeçalho do canal —, e só o recorte da lista os
  // esconde. Sem o recorte, o contorno de um retrato que ninguém vê fica
  // desenhado por cima do nome do canal.
  //
  // **Na 0.19 o computador não mostra o retrato na conversa** (as linhas são
  // «hora autor ▸ corpo», `.mensagem-avatar { display: none }`): o que fica na
  // lista com contorno é o corpo que um MOD desenha (`conversa.mensagem`,
  // `.mensagem-miolo`). Um MOD substitui o corpo de cada mensagem, e a prova
  // mede esses contornos — e os de retrato, onde a casca ainda os mostra.
  const rolada = await pagina.evaluate(async () => {
    const agora = Math.floor(Date.now() / 1000);
    const longa = Array.from({ length: 80 }, (_, i) => ({
      id: 100 + i,
      channel: 1,
      author: i % 2 ? 2 : 1,
      author_nickname: i % 2 ? "Lia" : "Alex",
      at_seconds: agora - (80 - i) * 900,
      body: `mensagem ${i}, com texto bastante para ocupar a linha`,
      own: i % 2 === 0,
      edited: false,
      attachment: null,
    }));
    // A mesma conversa para quem a buscar de novo: uma busca em voo não a
    // troca pela curta no meio da medida.
    testTable.messages = longa;
    for (const m of longa) {
      contribuicoesDosMods.registrar({ id: "mod/a" }, instancia("mod/a"), {
        ponto: "conversa.mensagem",
        modo: "substituir",
        alvo: String(m.id),
        conteudo: [{ forma: "texto", dentro: `corpo ${m.id} desenhado pelo MOD` }],
      });
    }
    mensagens = longa;
    desenharMensagens();
    const lista = $("lista-mensagens");
    lista.scrollTop = lista.scrollHeight;
    for (let volta = 0; volta < 2; volta += 1) {
      await new Promise((pronto) => requestAnimationFrame(() => requestAnimationFrame(pronto)));
    }
    const area = lista.getBoundingClientRect();
    const naJanela = (r) => r.width + r.height > 0 && r.bottom > 0 && r.top < innerHeight;
    const cortados = [...lista.querySelectorAll("[data-pessoa-do-avatar], .mensagem-miolo")]
      .map((no) => no.getBoundingClientRect())
      .filter((r) => naJanela(r) && (r.top < area.top || r.bottom > area.bottom));
    // Os contornos de retrato na faixa da lista: os da conversa, e não os da
    // lista de pessoas, que mora em outra coluna.
    const daLista = [...document.querySelectorAll(
      '.contorno-de-ponto[data-ponto="pessoa.avatar"], .contorno-de-ponto[data-ponto="conversa.mensagem"]',
    )]
      .map((c) => {
        const left = parseFloat(c.style.left);
        const top = parseFloat(c.style.top);
        return { left, top, right: left + parseFloat(c.style.width), bottom: top + parseFloat(c.style.height) };
      })
      .filter((c) => c.left >= area.left - 1 && c.right <= area.right + 1);
    const fora = daLista.filter((c) => c.top < area.top - 1 || c.bottom > area.bottom + 1);
    return {
      rolou: lista.scrollTop,
      area: `${Math.round(area.top)}–${Math.round(area.bottom)}px`,
      cortados: cortados.length,
      vistos: daLista.length - fora.length,
      fora: fora.map((c) => `${Math.round(c.top)}–${Math.round(c.bottom)}px`),
    };
  });
  assert.ok(rolada.rolou > 0, "a conversa longa não rolou: a prova do recorte não tem o que recortar");
  assert.ok(
    rolada.cortados > 0,
    `a lista rolada não deixou nenhum retrato cortado com caixa na janela (lista em ${rolada.area}): a prova do recorte não prova nada`,
  );
  assert.ok(
    rolada.vistos > 0,
    `nenhum retrato à vista na lista rolada ganhou contorno (lista em ${rolada.area}): o recorte apagou o que se vê`,
  );
  assert.deepEqual(
    rolada.fora,
    [],
    `com a lista rolada, contornos de retrato saíram dela (a lista vai de ${rolada.area}; fora dela: `
    + `${rolada.fora.join(", ")}): o contorno de um lugar que a rolagem escondeu fica desenhado por cima do `
    + "cabeçalho do canal",
  );

  // **Uma página de MOD aberta cobre a conversa**, e o que ela cobre não ganha
  // contorno (T7 M1 da revisão ampla do Plano 1D). A página mora na mesma
  // célula da conversa, por cima dela: os retratos, o cabeçalho do canal e as
  // ferramentas de escrever continuam no documento, com caixa, e eram
  // contornados por cima da página — o modo dizendo algo falso sobre a página
  // do próprio MOD. A lista de pessoas, ao lado, continua à vista e contornada.
  const comAPagina = await pagina.evaluate(async () => {
    const dono = instancia("mod/p");
    const conjunto = superficiesDoMod({ id: "mod/p", hash: "mod-p" }, dono);
    conjunto.criar({ id: "pagina", tipo: "pagina", titulo: "Página de P" });
    const superficie = conjunto.de("pagina");
    superficie.montar([{ forma: "texto", dentro: "conteúdo da página de P" }]);
    superficie.mostrar();
    conjunto.arrumarPalcos();
    for (let volta = 0; volta < 2; volta += 1) {
      await new Promise((pronto) => requestAnimationFrame(() => requestAnimationFrame(pronto)));
    }
    const palco = $("palco-de-paginas").getBoundingClientRect();
    const contornos = [...document.querySelectorAll(".contorno-de-ponto")].map((c) => ({
      ponto: c.dataset.ponto,
      left: parseFloat(c.style.left),
      top: parseFloat(c.style.top),
    }));
    const sobreAPagina = contornos
      .filter((c) => c.left >= palco.left && c.top >= palco.top && c.left < palco.right && c.top < palco.bottom)
      .map((c) => c.ponto);
    const resultado = {
      palcoVisivel: !$("palco-de-paginas").hidden && palco.width > 0 && palco.height > 0,
      sobreAPagina,
      cartoes: contornos.filter((c) => c.ponto === "pessoa.cartao").length,
    };
    superficie.pedirFechamento("saida-do-produto");
    return resultado;
  });
  assert.ok(comAPagina.palcoVisivel, "a página do MOD não abriu: a prova do que ela cobre não tem o que cobrir");
  assert.deepEqual(
    comAPagina.sobreAPagina,
    [],
    `com a página de um MOD aberta, os lugares da conversa que ela cobre ganharam contorno por cima dela: ${comAPagina.sobreAPagina.join(", ")}`,
  );
  assert.ok(
    comAPagina.cartoes > 0,
    "com a página de um MOD aberta, a lista de pessoas, que ela não cobre, perdeu os contornos",
  );

  // **Um nó com área que o recorte zera não ganha traço** (T7 M3 da revisão
  // ampla do Plano 1D), e **o vazio dentro do recorte continua contornado**.
  // Uma lista rolada até um item acabar rente ao topo dela: a caixa do item
  // encosta no recorte, a interseção tem altura zero, e o contorno saía como o
  // traço de 2 px do `min-height` da folha. O vazio, sem área, é o que mostra
  // onde um MOD entraria, e é contornado de propósito.
  //
  // **Nas quatro bordas, e no recorte sem altura** (M3 da revisão do K3): só a
  // de cima deixava esta prova verde com o critério só na borda de cima.
  const recorte = await pagina.evaluate(async () => {
    const quadros = async () => {
      for (let volta = 0; volta < 2; volta += 1) {
        await new Promise((pronto) => requestAnimationFrame(() => requestAnimationFrame(pronto)));
      }
    };
    const contornos = () => [...document.querySelectorAll('.contorno-de-ponto[data-ponto="pessoa.avatar"]')]
      .map((c) => `${c.style.left} ${c.style.top} ${c.style.width}×${c.style.height}`);
    await quadros();
    const antes = contornos();
    const no = (pessoa, estilo) => {
      const filho = document.createElement("span");
      filho.dataset.pessoaDoAvatar = pessoa;
      filho.style.cssText = `position: absolute; display: block; ${estilo}`;
      return filho;
    };
    // A lista vai de 1200 a 1320 px e de 300 a 400 px, rolada 20 px. Cada
    // item de 50×20 encosta numa borda dela por fora — em cima, embaixo, à
    // esquerda e à direita —, e o vazio fica dentro dela, a (1210, 330). O
    // resto da lista é o que dá o que rolar, e não é lugar nenhum.
    const lista = document.createElement("div");
    lista.style.cssText = "position: fixed; left: 1200px; top: 300px; width: 120px; height: 100px; overflow: hidden;";
    const resto = document.createElement("div");
    resto.style.cssText = "position: absolute; left: 0; top: 0; width: 10px; height: 400px;";
    lista.append(
      no("em-cima", "left: 0; top: 0; width: 50px; height: 20px;"),
      no("embaixo", "left: 60px; top: 120px; width: 50px; height: 20px;"),
      no("a-esquerda", "left: -50px; top: 40px; width: 50px; height: 20px;"),
      no("a-direita", "left: 120px; top: 60px; width: 50px; height: 20px;"),
      no("vazio", "left: 10px; top: 50px; width: 0; height: 0;"),
      resto,
    );
    // E um recorte sem altura, a 450 px: o item dentro dele tem área, e nada
    // dele se vê.
    const semAltura = document.createElement("div");
    semAltura.style.cssText = "position: fixed; left: 1200px; top: 450px; width: 120px; height: 0; overflow: hidden;";
    semAltura.append(no("sem-altura", "left: 0; top: 0; width: 50px; height: 20px;"));
    document.body.append(lista, semAltura);
    lista.scrollTop = 20;
    await quadros();
    const depois = contornos();
    const rolou = lista.scrollTop;
    lista.remove();
    semAltura.remove();
    await quadros();
    return { rolou, novos: depois.filter((c) => !antes.includes(c)) };
  });
  assert.equal(recorte.rolou, 20, "a lista da prova do recorte não rolou: os itens não encostam nas bordas dela");
  // Onde cada item ganharia o traço, se ganhasse.
  const bordas = {
    "em cima": "1200px 300px",
    embaixo: "1260px 400px",
    "à esquerda": "1200px 320px",
    "à direita": "1320px 340px",
    "no recorte sem altura": "1200px 450px",
  };
  const vazaram = Object.entries(bordas)
    .filter(([, onde]) => recorte.novos.some((c) => c.startsWith(`${onde} `)))
    .map(([borda]) => borda);
  assert.deepEqual(
    vazaram,
    [],
    "um item com área encostado no recorte, sem nada à vista, ganhou contorno — o traço de 2 px do recorte vazio — "
      + `${vazaram.join(", ")}: ${recorte.novos.join(", ")}`,
  );
  assert.deepEqual(
    recorte.novos,
    ["1210px 330px 0px×0px"],
    "o contêiner vazio dentro do recorte perdeu o contorno, que é o que mostra onde um MOD entraria — ou outro "
      + `contorno apareceu com ele: ${recorte.novos.join(", ")}`,
  );

  // **O teto diz quantos ficaram de fora** (T7 M2 da revisão ampla do Plano
  // 1D). Com mais de 300 lugares à vista, os do fim do mapa saíam sem contorno
  // e sem uma palavra: quem escreve o MOD concluía que o lugar dele não
  // existe. Trezentos e vinte retratos de 4 px no alto da janela, todos à
  // vista, somados aos que já tinham contorno.
  const teto = await pagina.evaluate(async () => {
    const quadros = async () => {
      for (let volta = 0; volta < 2; volta += 1) {
        await new Promise((pronto) => requestAnimationFrame(() => requestAnimationFrame(pronto)));
      }
    };
    const nota = () => document.querySelector(".contornos-dos-pontos-aviso .contornos-dos-pontos-nota")?.textContent ?? "";
    await quadros();
    const antes = document.querySelectorAll(".contorno-de-ponto").length;
    const notaAntes = nota();
    const muitos = document.createElement("div");
    muitos.style.cssText = "position: fixed; left: 0; top: 0; width: 400px; display: flex; flex-wrap: wrap;";
    for (let i = 0; i < 320; i += 1) {
      const retrato = document.createElement("span");
      retrato.dataset.pessoaDoAvatar = `muitos-${i}`;
      retrato.style.cssText = "display: block; width: 4px; height: 4px;";
      muitos.append(retrato);
    }
    document.body.append(muitos);
    await quadros();
    const comMuitos = { caixas: document.querySelectorAll(".contorno-de-ponto").length, nota: nota() };
    muitos.remove();
    await quadros();
    return { antes, notaAntes, ...comMuitos, notaDepois: nota() };
  });
  assert.ok(
    teto.antes > 0 && teto.antes < 300,
    `antes dos trezentos e vinte retratos havia ${teto.antes} contornos: a prova do teto precisa começar abaixo dele`,
  );
  assert.equal(teto.notaAntes, "", `sem nada passar do teto, a camada disse que cortou: «${teto.notaAntes}»`);
  assert.equal(teto.caixas, 300, `com mais lugares à vista que o teto, a camada desenhou ${teto.caixas} contornos, e não 300`);
  assert.equal(
    teto.nota,
    `${teto.antes + 320 - 300} pontos não contornados (teto de 300)`,
    `com ${teto.antes + 320} lugares à vista, o teto de 300 deixou ${teto.antes + 20} sem contorno, e a camada não `
      + `disse quantos — quem escreve o MOD conclui que o lugar dele não existe: «${teto.nota}»`,
  );
  assert.equal(teto.notaDepois, "", `os retratos saíram, todos voltaram a caber, e a nota ficou: «${teto.notaDepois}»`);

  // E desligar tira tudo, e esquece.
  await abrirOsModsDaConfiguracao(pagina);
  await pagina.click("#mods-aba-diagnostico");
  await pagina.click("#mods-modo-desenvolvedor");
  const desligado = await pagina.evaluate(() => ({
    oculta: $("contornos-dos-pontos").hidden,
    filhos: $("contornos-dos-pontos").childElementCount,
    guardado: localStorage.getItem("seele.mods.desenvolvedor"),
  }));
  assert.deepEqual(
    desligado,
    { oculta: true, filhos: 0, guardado: null },
    "desligar o modo deixou contorno na tela ou a escolha guardada",
  );

  // **E não redesenha à toa** (m-7 da revisão ampla do Plano 1D). Desenhar
  // mexe na camada, e a camada mora no `<body>` que o observador olha: sem o
  // filtro que ignora a própria camada, cada desenho pedia o seguinte, e o
  // laço não parava (medido: 120 desenhos num segundo, com a página parada). E
  // desligar desliga o observador: sem o `disconnect`, cada mudança da página
  // seguia pedindo um desenho (medido: 15). O modo fica guardado entre
  // aberturas, e os dois valeriam para toda sessão.
  const desenhos = await pagina.evaluate(async () => {
    const esperar = (ms) => new Promise((pronto) => setTimeout(pronto, ms));
    // A página parada: as configurações fechadas e sem o retrato periódico,
    // sobra o relógio da barra, uma mudança por segundo.
    $("tela-server").hidden = true;
    testTable.snapshot = () => Promise.reject("NotConnected");
    window.desenhosDosContornos = 0;
    const desenharDeVerdade = desenharContornos;
    window.desenharContornos = function contarODesenho(...args) {
      window.desenhosDosContornos += 1;
      return desenharDeVerdade.apply(this, args);
    };
    ligarModoDeDesenvolvedor(true);
    await esperar(300);
    window.desenhosDosContornos = 0;
    await esperar(1000);
    const parada = window.desenhosDosContornos;
    const contornos = document.querySelectorAll(".contorno-de-ponto").length;
    // Desligado, a página muda trinta vezes, e nada é desenhado.
    ligarModoDeDesenvolvedor(false);
    window.desenhosDosContornos = 0;
    for (let i = 0; i < 30; i += 1) {
      document.body.dataset.mudanca = String(i);
      await new Promise((pronto) => requestAnimationFrame(pronto));
    }
    return { parada, contornos, desligado: window.desenhosDosContornos };
  });
  assert.ok(desenhos.contornos > 0, "o modo ligado não desenhou contorno nenhum: a contagem dos desenhos não mede nada");
  assert.ok(
    desenhos.parada <= 2,
    `com a página parada, o modo de desenvolvedor desenhou ${desenhos.parada} vezes num segundo: desenhar a camada `
      + "pede outro desenho, e o laço não para",
  );
  assert.equal(
    desenhos.desligado,
    0,
    `com o modo desligado, a página mudou trinta vezes e os contornos foram desenhados ${desenhos.desligado} vezes: `
      + "o observador seguiu de pé",
  );
  assert.deepEqual(erros, [], `a página lançou erro durante o modo de desenvolvedor: ${erros.join(" | ")}`);
  await pagina.close();
}

// ---------------------------------------------------------------------------
// O som de MOD toca por WebAudio, sob a CSP do produto.
// ---------------------------------------------------------------------------

/** Um WAV de 440 Hz — por padrão de um segundo e meio —, feito aqui: nenhum binário no repositório. */
function wavDeTeste(segundos = 1.5) {
  const taxa = 8000;
  const amostras = Math.round(taxa * segundos);
  const bytes = Buffer.alloc(44 + amostras * 2);
  bytes.write("RIFF", 0, "ascii");
  bytes.writeUInt32LE(36 + amostras * 2, 4);
  bytes.write("WAVE", 8, "ascii");
  bytes.write("fmt ", 12, "ascii");
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(1, 20); // PCM
  bytes.writeUInt16LE(1, 22); // mono
  bytes.writeUInt32LE(taxa, 24);
  bytes.writeUInt32LE(taxa * 2, 28);
  bytes.writeUInt16LE(2, 32);
  bytes.writeUInt16LE(16, 34);
  bytes.write("data", 36, "ascii");
  bytes.writeUInt32LE(amostras * 2, 40);
  for (let i = 0; i < amostras; i += 1) {
    bytes.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 440 * i) / taxa) * 8000), 44 + i * 2);
  }
  return [...bytes];
}

/** Espera o MOD receber este estado da mídia `sino`, e diz o que veio se não vier. */
async function esperarOSino(pagina, estado, vezes = 1) {
  try {
    await pagina.waitForFunction(
      ([quer, quantas]) => eventosDoMod
        .filter((e) => e.nome === "midia" && e.chave === "sino" && e.estado === quer)
        .length >= quantas,
      [estado, vezes],
      { timeout: 8000 },
    );
  } catch {
    const vieram = await pagina.evaluate(() => eventosDoMod
      .filter((e) => e.nome === "midia")
      .map((e) => `${e.estado}${e.porque ? ` (${e.porque})` : ""}`));
    throw new Error(`o MOD esperava «${estado}» do som e recebeu: ${vieram.join(", ") || "nada"}`);
  }
}

async function oSomDeModTocaPorWebAudioSobACspDoProduto(navegador, servidor) {
  const { pagina, erros, recusasDaCsp } = await abrirASessao(navegador, servidor);
  // O som numa página — a única forma da 6 com o botão do produto (o cartão e
  // a contribuição não têm). Era a faixa da API 3, até ela sair.
  const declarar = (tocando) => pagina.evaluate((quer) => {
    const conjunto = superficiesDoMod({ id: "mod/a", hash: "mod-a" }, somA);
    if (!conjunto.de("mesa")) conjunto.criar({ id: "mesa", tipo: "pagina", titulo: "Mesa" });
    conjunto.de("mesa").montar([
      { forma: "midia", chave: "sino", fonte: "som/sino.wav", descricao: "Sino de teste", tocando: quer },
    ]);
  }, tocando);
  await pagina.evaluate((bytes) => {
    // Quantas fontes de som foram paradas: é o que prova que sair no meio do
    // som para o som, e não só o esconde.
    window.paradas = 0;
    const parar = AudioBufferSourceNode.prototype.stop;
    AudioBufferSourceNode.prototype.stop = function (...args) {
      window.paradas += 1;
      return parar.apply(this, args);
    };
    testTable.midia_do_mod = { papel: "som", bytes: bytes.length };
    // `som_do_mod` como ele chega pelo protocolo `ipc:`: um `ArrayBuffer` novo
    // a cada pedido. O `number[]` do `postMessage` é o que a bancada em `vm`
    // (`regiao-do-mod.cjs`) entrega; as duas formas ficam medidas.
    testTable.som_do_mod = () => new Uint8Array(bytes).buffer;
    window.somA = instancia("mod/a");
  }, wavDeTeste());
  await declarar(false);

  // Os bytes e a decodificação são duas voltas: espera-se a figura sair de
  // «carregando», e o que ela disse é o que se confere.
  await pagina.waitForFunction(() => {
    const estado = document.querySelector('.superficie-de-mod figure[data-chave-do-mod="sino"]')?.dataset.estado;
    return Boolean(estado) && estado !== "carregando";
  }, null, { timeout: 8000 });
  const montado = await pagina.evaluate(() => ({
    porque: eventosDoMod.find((e) => e.nome === "midia" && e.estado === "falhou")?.porque ?? "",
    audios: document.querySelectorAll("audio").length,
    botao: document.querySelector(".superficie-de-mod .regiao-de-mod-som")?.textContent ?? null,
    figura: document.querySelector('.superficie-de-mod figure[data-chave-do-mod="sino"]')?.dataset.estado ?? null,
    pedido: testCalls.find((c) => c.cmd === "som_do_mod")?.args ?? null,
    eventos: eventosDoMod.filter((e) => e.nome === "midia").length,
  }));
  assert.equal(montado.audios, 0, "um elemento <audio> voltou à página, e a CSP desta janela recusa o data: dele");
  assert.equal(montado.figura, "pronta", `o som não chegou a ficar pronto: ${montado.figura} (${montado.porque})`);
  assert.equal(montado.botao, "Tocar", `o botão do produto não começou em Tocar: ${montado.botao}`);
  assert.equal(montado.eventos, 0, "o som tocou sem que o MOD declarasse e sem que alguém apertasse");
  assert.deepEqual(
    montado.pedido,
    { geracao: 1, id: "mod/a", hash: "mod-a", caminho: "som/sino.wav" },
    "os bytes do som não foram pedidos ao Rust pelo contrato de `som_do_mod`: a geração de pé, "
    + "o id e o hash do MOD e o caminho declarado",
  );

  // Quem aperta o botão do produto ouve, e o fim é dito ao MOD.
  await pagina.click(".superficie-de-mod .regiao-de-mod-som");
  await esperarOSino(pagina, "tocando");
  assert.equal(
    await pagina.textContent(".superficie-de-mod .regiao-de-mod-som"),
    "Pausar",
    "o som começou e o botão do produto não passou a Pausar",
  );
  await esperarOSino(pagina, "terminou");
  assert.equal(
    await pagina.textContent(".superficie-de-mod .regiao-de-mod-som"),
    "Tocar",
    "o som terminou e o botão do produto ficou em Pausar",
  );

  // A declaração do MOD toca **na mudança**; e sair no meio do som para o som.
  await declarar(true);
  await esperarOSino(pagina, "tocando", 2);
  const antes = await pagina.evaluate(() => window.paradas);
  // A saída da página pelo descarte que a instância registrou — o mesmo que
  // roda quando o MOD sai.
  const registrado = await pagina.evaluate(() => {
    const saida = somA.recursos.find((recurso) => recurso.porque === "mod/a: as superfícies");
    saida?.descartar();
    return Boolean(saida);
  });
  assert.ok(registrado, "as superfícies de mod/a não estão registradas na instância, e a saída do MOD não as alcança");
  assert.equal(
    await pagina.evaluate(() => window.paradas),
    antes + 1,
    "sair no meio do som não parou a fonte, e o som continua tocando sem dono",
  );
  assert.equal(await pagina.locator(".regiao-de-mod-som").count(), 0, "o botão do som ficou na tela depois de a página sair");

  // **E numa contribuição.** Ela é montada uma vez por destino — um
  // `canal.item` sem alvo, num retrato de dois canais, monta duas vezes —, e
  // cada montagem pede os bytes com o mesmo contrato: sem o `hash`, o Tauri
  // recusa o pedido («missing required key hash») e o som nunca chega ao
  // WebAudio. Conferido em **todo** pedido de mídia da página, e não no
  // primeiro: o primeiro é o da página, que já tinha o hash.
  //
  // E o som mora **num destino só**: um pede os bytes, decodifica e toca, e
  // o outro mostra a figura sem tocador (`montarSom`). Por destino, dois
  // canais eram dois sinos ao mesmo tempo, o MOD ouvia «tocando» duas vezes de
  // um som que declarou uma, e cada canal segurava a sua cópia decodificada —
  // numa sala de 64 pessoas, 64.
  const pedidosAntes = await pagina.evaluate(() => testCalls.length);
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/a" }, somA, {
      ponto: "canal.item",
      modo: "adicionar",
      conteudo: [{ forma: "midia", chave: "sino-do-canal", fonte: "som/sino.wav", tocando: true }],
    });
    desenhar(testTable.snapshot);
  });
  await esperarQue(
    pagina,
    () => {
      const figuras = [...document.querySelectorAll('.contribuicao-de-mod figure[data-chave-do-mod="sino-do-canal"]')];
      return figuras.length === 2 && figuras.every((f) => f.dataset.estado && f.dataset.estado !== "carregando");
    },
    "o som da contribuição sem alvo não assentou nos dois canais",
    () => [...document.querySelectorAll('.contribuicao-de-mod figure[data-chave-do-mod="sino-do-canal"]')]
      .map((f) => f.dataset.estado),
  );
  await pagina.evaluate(() => new Promise((pronto) => requestAnimationFrame(() => requestAnimationFrame(pronto))));
  const daContribuicao = await pagina.evaluate((desde) => ({
    figuras: [...document.querySelectorAll('.contribuicao-de-mod figure[data-chave-do-mod="sino-do-canal"]')]
      .map((f) => f.dataset.estado),
    eventos: eventosDoMod
      .filter((e) => e.nome === "midia" && e.chave === "sino-do-canal")
      .map((e) => `${e.estado}${e.porque ? ` (${e.porque})` : ""}`),
    semHash: testCalls
      .filter((c) => c.cmd === "midia_do_mod" || c.cmd === "som_do_mod")
      .filter((c) => c.args?.hash !== "mod-a")
      .map((c) => `${c.cmd} ${JSON.stringify(c.args)}`),
    bytesPedidos: testCalls.slice(desde).filter((c) => c.cmd === "som_do_mod").length,
  }), pedidosAntes);
  assert.deepEqual(
    daContribuicao.figuras,
    ["pronta", "pronta"],
    `o som da contribuição sem alvo não assentou nos dois canais: ${daContribuicao.figuras.join(", ")}`,
  );
  assert.equal(
    daContribuicao.bytesPedidos,
    1,
    `os bytes do som da contribuição sem alvo foram pedidos ${daContribuicao.bytesPedidos} vez(es), e não `
    + "uma — a mais é um canal a mais decodificando e segurando a sua cópia; nenhuma, um som que nunca toca",
  );
  assert.deepEqual(
    daContribuicao.semHash,
    [],
    "a mídia de uma contribuição foi pedida sem o hash do MOD, e o Tauri recusa o pedido — "
    + `o som de contribuição nunca chega ao WebAudio: ${daContribuicao.semHash.join(" | ")}`,
  );
  assert.deepEqual(
    daContribuicao.eventos.filter((e) => e === "tocando"),
    ["tocando"],
    "o som da contribuição sem alvo tocou uma vez por canal, todos juntos, e não uma vez: "
    + `${daContribuicao.eventos.join(", ") || "nada"}`,
  );

  // Nenhuma mídia passou pela CSP: os bytes foram para o WebAudio.
  assert.deepEqual(recusasDaCsp, [], `a CSP recusou mídia: ${recusasDaCsp.join(" | ")}`);
  assert.deepEqual(erros, [], `a página lançou erro durante o som de MOD: ${erros.join(" | ")}`);
  await pagina.close();
}

// ---------------------------------------------------------------------------
// O som que sai da tela para, como o `<audio>` parava.
// ---------------------------------------------------------------------------

/**
 * Os caminhos em que o produto tira um nó de MOD da tela **sem** descartá-lo,
 * no Chromium, com o WebAudio de verdade (I-1 da revisão ampla do Plano 1D,
 * medido na sonda «som solto»): a página fechada pela saída do produto, o som
 * novo que uma página fechada declara `tocando`, a contribuição que perde a
 * disputa para «o SEELE desenha», e o destino de quem saiu do servidor. (O
 * quarto, o cartão da API 3 que deixa a lista, saiu com ela.)
 *
 * Antes, nos cinco, a fonte seguia até o fim fora da tela, e o MOD não ouvia
 * `pausada`. Um `<audio>` tirado do documento pausava sozinho.
 */
async function oSomQueSaiDaTelaPara(navegador, servidor) {
  const { pagina, erros, recusasDaCsp } = await abrirASessao(navegador, servidor);
  await pagina.evaluate((bytes) => {
    // Quantas fontes pararam, e quantas estão tocando agora.
    window.paradas = 0;
    window.ativas = 0;
    const parar = AudioBufferSourceNode.prototype.stop;
    AudioBufferSourceNode.prototype.stop = function (...args) {
      window.paradas += 1;
      return parar.apply(this, args);
    };
    const comecar = AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start = function (...args) {
      window.ativas += 1;
      this.addEventListener("ended", () => {
        window.ativas -= 1;
      });
      return comecar.apply(this, args);
    };
    testTable.midia_do_mod = { papel: "som", bytes: bytes.length };
    testTable.som_do_mod = () => new Uint8Array(bytes).buffer;
    window.somA = instancia("mod/a");
    window.somB = instancia("mod/b");
  }, wavDeTeste(6));
  const doSom = (chave) => pagina.evaluate((c) => eventosDoMod
    .filter((e) => e.nome === "midia" && e.chave === c)
    .map((e) => `${e.estado}${e.porque ? ` (${e.porque})` : ""}`), chave);
  const esperarOSom = (chave, estado, oQueQuebra) => esperarQue(
    pagina,
    ([c, quer]) => eventosDoMod.some((e) => e.nome === "midia" && e.chave === c && e.estado === quer),
    oQueQuebra,
    // O `comoFicou` roda na página, sem os argumentos: lê o que o MOD ouviu.
    () => eventosDoMod.filter((e) => e.nome === "midia").map((e) => `${e.chave}: ${e.estado}`),
    [chave, estado],
  );
  const contagem = () => pagina.evaluate(() => ({ paradas: window.paradas, ativas: window.ativas }));

  // 1. A página fechada pela saída do produto, com a trilha tocando.
  await pagina.evaluate(() => {
    const conjunto = superficiesDoMod({ id: "mod/a", hash: "mod-a" }, somA);
    conjunto.criar({ id: "mesa", tipo: "pagina", titulo: "Mesa" });
    conjunto.de("mesa").montar([{ forma: "midia", chave: "trilha", fonte: "som/trilha.wav", descricao: "Trilha" }]);
  });
  await esperarQue(
    pagina,
    () => document.querySelector('figure[data-chave-do-mod="trilha"] .regiao-de-mod-som'),
    "a trilha da página não ficou de pé, com o botão do produto",
  );
  await pagina.click('figure[data-chave-do-mod="trilha"] .regiao-de-mod-som');
  await esperarOSom("trilha", "tocando", "o botão do produto não tocou a trilha da página");
  const antesDeFechar = await contagem();
  await pagina.evaluate(() => superficiesDoMod({ id: "mod/a", hash: "mod-a" }, somA).de("mesa").pedirFechamento("saida-do-produto"));
  await esperarOSom(
    "trilha",
    "pausada",
    "a página fechou pela saída do produto e o MOD não ouviu «pausada»: a trilha segue tocando fora da tela",
  );
  await esperarQue(pagina, () => window.ativas === 0, "a página fechou e a fonte da trilha continuou tocando", () => window.ativas);
  const depoisDeFechar = await contagem();
  assert.equal(
    depoisDeFechar.paradas,
    antesDeFechar.paradas + 1,
    "a página fechou e a fonte da trilha não foi parada: o som segue até o fim, sem controle à vista",
  );

  // 2. A página fechada recebe um som novo declarado `tocando`: ele não toca,
  // e a recusa, com o motivo, vai ao MOD e ao registro.
  await pagina.evaluate(() => superficiesDoMod({ id: "mod/a", hash: "mod-a" }, somA).de("mesa").montar([
    { forma: "midia", chave: "trilha", fonte: "som/trilha.wav", descricao: "Trilha" },
    { forma: "midia", chave: "combate", fonte: "som/combate.wav", tocando: true },
  ]));
  await esperarOSom(
    "combate",
    "recusada",
    "a página fechada recebeu um som novo declarado `tocando`, e ele não foi recusado",
  );
  const recusa = await doSom("combate");
  assert.ok(
    recusa.some((e) => /tela/.test(e)) && !recusa.some((e) => e.startsWith("tocando")),
    `o som novo da página fechada tocou, ou foi recusado sem dizer por quê ao MOD: ${recusa.join(", ")}`,
  );
  const linha = await pagina.evaluate(() => testCalls
    .filter((c) => c.cmd === "registrar_da_janela" && String(c.args?.oQue ?? "").includes("«combate»"))
    .map((c) => c.args.oQue));
  assert.ok(
    linha.some((texto) => /tela/.test(texto)),
    `a recusa do som da página fechada não chegou ao registro: ${JSON.stringify(linha)}`,
  );
  assert.equal((await contagem()).ativas, 0, "um som começou a tocar dentro da página fechada");

  // 3. A contribuição que perde a disputa para «o SEELE desenha».
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/a" }, somA, {
      ponto: "pessoa.cartao",
      modo: "substituir",
      alvo: "2",
      conteudo: [{ forma: "texto", dentro: "Lia (mod/a)" }, { forma: "midia", chave: "vinheta", fonte: "som/v.wav", tocando: true }],
    });
    desenhar(testTable.snapshot);
  });
  await esperarOSom("vinheta", "tocando", "a vinheta da substituição de `pessoa.cartao` não tocou");
  // **Sem o retrato periódico, daqui até o fim do caso 5** (S-m2 da revisão
  // do Lote Som). A página roda `atualizar()` a cada meio segundo, e cada volta
  // é um `desenhar` que também varre: com ele de pé, tirar a varredura de
  // `redesenharAsPessoas` deixava esta prova verde. Parado, cada caso tem uma
  // porta só: a escolha (3 e 4) e o registro (4b) calam o som pela varredura do
  // fim de `redesenharAsPessoas`, que `escolherApresentacao` e o `aoMudar`
  // chamam; quem saiu do servidor (5), pela do fim de `desenhar`.
  await pagina.evaluate(() => {
    window.retratoDaSessao = testTable.snapshot;
    testTable.snapshot = () => Promise.reject("NotConnected");
  });
  const antesDoNativo = await contagem();
  await pagina.evaluate(() => escolherApresentacao("pessoa.cartao", APRESENTACAO_NATIVA));
  await esperarOSom(
    "vinheta",
    "pausada",
    "«o SEELE desenha» o cartão, a substituição saiu da tela, e o MOD não ouviu «pausada»: a vinheta segue tocando",
  );
  assert.equal(
    (await contagem()).paradas,
    antesDoNativo.paradas + 1,
    "«o SEELE desenha» o cartão e a fonte da vinheta não foi parada: o som de quem perdeu a disputa segue até o fim",
  );
  await pagina.evaluate(() => {
    escolherApresentacao("pessoa.cartao", "");
    contribuicoesDosMods.revogarDoMod("mod/a");
  });

  // 4b. A substituição que perde para outra, registrada depois: quem tira o
  // nó da lista é o `aoMudar` do registro, pelo `redesenharAsPessoas` que ele
  // chama, e não uma escolha nem um retrato.
  await pagina.evaluate(() => contribuicoesDosMods.registrar({ id: "mod/a" }, somA, {
    ponto: "pessoa.cartao",
    modo: "substituir",
    alvo: "2",
    prioridade: 0,
    conteudo: [{ forma: "texto", dentro: "Lia (mod/a)" }, { forma: "midia", chave: "abertura", fonte: "som/ab.wav", tocando: true }],
  }));
  await esperarOSom("abertura", "tocando", "a abertura da substituição de `pessoa.cartao` não tocou");
  const antesDaOutra = await contagem();
  await pagina.evaluate(() => contribuicoesDosMods.registrar({ id: "mod/b" }, somB, {
    ponto: "pessoa.cartao",
    modo: "substituir",
    alvo: "2",
    prioridade: 10,
    conteudo: [{ forma: "texto", dentro: "Lia (mod/b)" }],
  }));
  await esperarOSom(
    "abertura",
    "pausada",
    "outra substituição tomou o cartão da Lia, a de mod/a saiu da lista, e o MOD não ouviu «pausada»",
  );
  assert.equal(
    (await contagem()).paradas,
    antesDaOutra.paradas + 1,
    "outra substituição tomou o cartão da Lia e a fonte da abertura de mod/a não foi parada",
  );
  await pagina.evaluate(() => {
    contribuicoesDosMods.revogarDoMod("mod/a");
    contribuicoesDosMods.revogarDoMod("mod/b");
  });

  // 5. Quem sai: a contribuição continua montada para o destino de quem saiu
  // do servidor (`montadas` não encolhe), e o nó sai do documento no retrato
  // seguinte — que é só um `desenhar`, sem escolha nem registro mudando. Com o
  // periódico ainda parado, o retrato sem Lia é desenhado à mão, uma vez.
  await pagina.evaluate(() => {
    contribuicoesDosMods.registrar({ id: "mod/a" }, somA, {
      ponto: "pessoa.cartao",
      modo: "adicionar",
      alvo: "2",
      conteudo: [{ forma: "midia", chave: "chegada", fonte: "som/chegada.wav", tocando: true }],
    });
    desenhar(window.retratoDaSessao);
  });
  await esperarOSom("chegada", "tocando", "o som que a contribuição dá a Lia não tocou");
  const antesDeSair = await contagem();
  await pagina.evaluate(() => {
    const semLia = structuredClone(window.retratoDaSessao);
    for (const sala of semLia.voice_rooms) sala.people = sala.people.filter((pessoa) => pessoa.id !== 2);
    semLia.presentes = semLia.presentes.filter((pessoa) => pessoa.id !== 2);
    desenhar(semLia);
  });
  await esperarOSom(
    "chegada",
    "pausada",
    "Lia saiu do servidor, o nó dela saiu da lista, e o MOD não ouviu «pausada»: o som segue tocando para ninguém",
  );
  assert.equal(
    (await contagem()).paradas,
    antesDeSair.paradas + 1,
    "Lia saiu do servidor e a fonte do som dela não foi parada",
  );
  await pagina.evaluate(() => {
    contribuicoesDosMods.revogarDoMod("mod/a");
    testTable.snapshot = window.retratoDaSessao;
    desenhar(testTable.snapshot);
  });

  assert.deepEqual(recusasDaCsp, [], `a CSP recusou mídia: ${recusasDaCsp.join(" | ")}`);
  assert.deepEqual(erros, [], `a página lançou erro durante o som que sai da tela: ${erros.join(" | ")}`);
  await pagina.close();
}

/**
 * **O avatar contribuído ouve, do som recusado pelo teto, o que ouvia** (M5 da
 * revisão do K4). A leitura por volume que traz um som grande demais
 * decodificado chega recusada pelo Rust, antes de o papel chegar à janela; o
 * avatar só mostra imagem, e o «não é imagem» dele vem antes da recusa do som.
 * O que o MOD ouve é contrato da API: a prova compara a resposta de antes do
 * lote — o som chegando com o papel — e a de agora — a recusa do Rust —, no
 * evento ao MOD e no motivo da aba.
 */
async function oAvatarOuveDoSomRecusadoOQueOuvia(navegador, servidor) {
  const ouvido = async (resposta) => {
    const { pagina, erros } = await abrirASessao(navegador, servidor);
    await pagina.evaluate((comoResponde) => {
      testTable.ler_imagem_mod = () => (comoResponde.recusa
        ? Promise.reject({ Recusado: { motivo: comoResponde.recusa } })
        : Promise.resolve(comoResponde.midia));
      contribuicoesDosMods.registrar({ id: "mod/a" }, instancia("mod/a"), {
        ponto: "pessoa.avatar",
        modo: "substituir",
        alvo: "1",
        conteudo: { doServidor: { canal: 1, campo: "image", pedido: { transporte: "volume", path: "volume:som" } } },
      });
      desenhar(testTable.snapshot);
    }, resposta);
    await esperarQue(
      pagina,
      () => midiasDoPonto("pessoa.avatar").recusada === 1 && eventosDoMod.some((e) => e.mod === "mod/a"),
      "o avatar que chegou como som não foi recusado, ou o MOD não ouviu nada",
      () => ({ aba: midiasDoPonto("pessoa.avatar"), mod: eventosDoMod }),
    );
    const ouviu = await pagina.evaluate(() => JSON.stringify({
      mod: eventosDoMod.filter((e) => e.mod === "mod/a"),
      aba: midiasDoPonto("pessoa.avatar").motivos,
    }));
    assert.deepEqual(erros, [], `a página lançou erro no avatar que chegou como som: ${erros.join(" | ")}`);
    await pagina.close();
    return ouviu;
  };
  const antes = await ouvido({ midia: { papel: "som", uri: "data:audio/wav;base64,UklGRg==", bytes: 4 } });
  const agora = await ouvido({
    recusa: "som-grande-demais-decodificado: decodificado a 48000 Hz, o som ocupa ao menos 251657180 bytes, "
      + "acima do teto de 67108864 bytes de som",
  });
  assert.match(antes, /não é imagem/, `o som que chega ao avatar deixou de ser recusado por não ser imagem: ${antes}`);
  assert.equal(
    agora,
    antes,
    "o avatar ouviu da recusa do som pelo teto outra coisa que ouvia do som — o contrato com o MOD mudou",
  );
}

const PROVAS = [
  aMidiaDeCadaPontoEContadaEDita,
  quemPintaCadaLugar,
  asPaginasDeCadaModAparecemNaAba,
  aRecusaPeloTetoDeBytesDizOsNumeros,
  oEscolhidoDePeNaoEDitoComoQuemNaoEstaDePe,
  quemDesenhaOQueDizAEscolhaDestaMaquina,
  oModoDeDesenvolvedorContornaSemTomarNada,
  oSomDeModTocaPorWebAudioSobACspDoProduto,
  oSomQueSaiDaTelaPara,
  oAvatarOuveDoSomRecusadoOQueOuvia,
];

(async () => {
  const servidor = servir();
  await new Promise((pronto) => servidor.listen(0, "127.0.0.1", pronto));
  const falhas = [];
  let navegador = null;
  // **O navegador sobe dentro do `try`.** Fora dele, um Playwright ausente
  // lançava com o servidor de arquivos ainda escutando, e o processo não
  // terminava nunca — no CI, um job pendurado até o prazo em vez de uma falha.
  try {
    navegador = await chromium().launch({ headless: true });
    for (const prova of PROVAS) {
      try {
        await prova(navegador, servidor);
      } catch (falha) {
        falhas.push(`${prova.name}: ${falha?.stack ?? falha}`);
      }
    }
  } finally {
    await navegador?.close();
    await new Promise((pronto) => servidor.close(pronto));
  }
  if (falhas.length > 0) {
    for (const falha of falhas) console.error(`FALHOU — ${falha}`);
    process.exitCode = 1;
    return;
  }
  console.log(`diagnóstico de MODs: ${PROVAS.map((prova) => prova.name).join(", ")} — no Chromium, com a CSP do produto.`);
})().catch((erro) => {
  console.error(erro);
  process.exitCode = 1;
});
