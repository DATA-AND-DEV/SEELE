// As regiões da API 6, no `index.html` real e no Chromium (rascunho da API 6,
// §3; tarefa 5 do plano da F3).
//
// # Por que esta bancada existe
//
// Os guardas de `frontend.rs` conferem que cada região tem nome, contêiner e
// alguém que pergunta por ela. Não conferem que o nó de um MOD aparece onde a
// região diz, nem que a apresentação nativa volta quando ele sai — e é isso
// que um MOD que registra e não vê nada encontraria. A bancada de
// contribuições roda num `vm`, sem navegador («não é navegador»); esta mede a
// página.
//
// # O que ela mede, por região
//
// 1. registrar `adicionar`: o nó do MOD aparece **dentro** do contêiner da
//    região;
// 2. o que a região deixa ao produto continua lá, intacto (o servidor atual e
//    «conectar a outro», na trilha; o SAIR e o microfone, na barra do
//    operador; …);
// 3. revogar: o nó sai, e a região volta a ser o que era antes, do estado
//    atual.
//
// Rodar:  node apps/seele-app/bancada/regioes-do-produto.cjs

const path = require("node:path");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const chromium = require("./playwright.cjs").chromium();

/**
 * As regiões medidas: o ponto, o seletor do contêiner, e o que o produto
 * mantém nela — seletores que precisam continuar na página, do mesmo jeito,
 * com o MOD de pé.
 */
const REGIOES = [
  {
    ponto: "redes",
    conteiner: "#trilha-mods",
    doProduto: ["#trilha-server", "#trilha-adicionar"],
    teto: { aVista: ["#trilha-server", "#trilha-adicionar"], descobertos: ["#trilha-server", "#trilha-adicionar"] },
  },
  {
    ponto: "operador.barra",
    conteiner: "#operador-mods",
    // O núcleo (§10): o microfone, o fone, o «no ar» e o SAIR.
    doProduto: ["#botao-mudo", "#botao-surdo", "#voz-estado", "#operador-sair"],
    // Conteúdo maior que a região rola por dentro, e o núcleo continua inteiro
    // na janela.
    teto: { aVista: ["#botao-mudo", "#operador-sair"], descobertos: ["#botao-mudo", "#botao-surdo", "#operador-sair"] },
  },
  {
    ponto: "compositor",
    conteiner: "#compositor-mods",
    // A caixa de escrever e o anexo: quem envia é a pessoa (o Enter, desde a
    // 0.19; o ENVIAR saiu do computador e segue no celular).
    doProduto: ["#campo-mensagem", "#botao-anexar", "#botao-enviar"],
    teto: { aVista: ["#campo-mensagem", "#botao-anexar"], descobertos: ["#campo-mensagem", "#botao-anexar"] },
  },
  {
    ponto: "status.barra",
    conteiner: "#telemetria-mods",
    // Atraso, jitter, distúrbio e codec: o que a pessoa lê para saber se a voz
    // está chegando.
    doProduto: ["#tel-rtt", "#tel-jit", "#tel-loss", "#tel-codec"],
    // E o aviso de falha local, que é do produto e fica depois da região:
    // escondido no retrato da bancada, ele é mostrado para a medida. Sem o
    // `overflow: hidden` da região, ele saía da janela (1 302–1 387 px numa
    // janela de 1 280, medido).
    teto: {
      aVista: ["#tel-rtt", "#tel-codec", "#tel-local"],
      mostrar: ["#tel-local"],
      // Os números moram nos «Detalhes técnicos», recolhidos até a pessoa
      // pedir (fidelidade ao protótipo da 2.0): a medida é com eles abertos.
      abrir: ["#telemetria"],
      descobertos: ["#tel-rtt", "#tel-codec", "#tel-local"],
    },
  },
  {
    // O que um MOD acrescenta à lista de pessoas, acima dela; a contagem e as
    // seções das salas são do produto.
    ponto: "pessoas.lista",
    conteiner: "#roster-mods",
    doProduto: ["#pessoas-conta", "#lista-roster .roster-sala"],
    teto: {
      aVista: ["#pessoas-conta", "#lista-roster .roster-sala"],
      descobertos: ["#pessoas-conta", "#lista-roster .roster-sala"],
    },
  },
  {
    // **Substituir é desenhar o miolo** (rascunho §3): entre o nome do canal e
    // a lupa, que são do produto — o nome é também o botão de renomear.
    ponto: "canal.cabecalho",
    modo: "substituir",
    alvoDoCanalAberto: true,
    conteiner: "#canal-cabecalho-miolo",
    doProduto: ["#linha-nome", "#botao-buscar"],
    // E a conversa embaixo: sem teto, um miolo alto fazia a barra crescer até
    // 1 149 px, e a lista de mensagens ia para y = 1 230, fora da janela
    // (medido).
    teto: {
      aVista: ["#linha-nome", "#botao-buscar", "#lista-mensagens"],
      descobertos: ["#linha-nome", "#botao-buscar"],
    },
  },
];

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium.launch({ headless: true });
  const falhas = [];
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    page.on("pageerror", (erro) => falhas.push(`erro na página: ${erro.message}`));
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
      window.testTable.snapshot = r;
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(r);
    }, retrato());
    await page.waitForSelector(".mensagens .corpo");
    const ramal = await page.locator('#tela-sessao[data-moldura="ramal"]').count();
    for (const regiao of REGIOES) {
      // Os servidores ficam em Canais e os membros em Pessoas. Um painel
      // recolhe o outro. Medir cada região com os controles dela à vista.
      if (ramal) {
        const porta = page.locator(regiao.ponto === "redes" ? ".trilha .linha-canais" : ".trilha .ramal-trilha-pessoas");
        if (await porta.getAttribute("aria-expanded") !== "true") await porta.click();
      }
      // Uma região que lança não esconde as outras: a falha é dela, e a rodada
      // segue.
      const medido = await page.evaluate(async ({ ponto, conteiner, doProduto, teto, modo = "adicionar", alvoDoCanalAberto }) => {
        const r = window.testTable.snapshot;
        const alvo = alvoDoCanalAberto ? String(r.channels.find((c) => c.open).id) : undefined;
        const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
        const doProdutoAgora = () => doProduto.map((seletor) => document.querySelector(seletor)?.outerHTML ?? null);
        // O tamanho, e não só a marcação: um MOD largo espremeria as métricas
        // da barra de status sem mudar um caractere delas.
        const tamanhos = () => doProduto.map((seletor) => {
          const caixa = document.querySelector(seletor)?.getBoundingClientRect();
          return caixa ? `${Math.round(caixa.width)}×${Math.round(caixa.height)}` : null;
        });
        // Os «Detalhes técnicos» abertos desde o começo da medida, onde o ponto
        // os pede (`teto.abrir`): fechados, os números do produto medem 0×0.
        for (const seletor of teto?.abrir ?? []) document.querySelector(seletor)?.setAttribute("data-aberta", "");
        await quadro();
        const tamanhosAntes = tamanhos();
        const caixa = document.querySelector(conteiner);
        const antes = { conteiner: caixa?.innerHTML ?? null, produto: doProdutoAgora() };

        // Uma instância viva, como a de um MOD carregado: sem ela a contribuição
        // não monta (`montarContribuicao` pede `instancia.admite`).
        // O executor guarda o que é entregue ao MOD. Sem `entregar`, o aviso de
        // «não coube» lançava aqui e a montagem inteira virava «não montou» —
        // um artefato da bancada que já foi lido como comportamento do produto.
        const instancia = new InstanciaDeMod("mod/regiao", "h", geracaoDaSessao, {
          pedirEncerramento() {},
          async encerrou() { return true; },
          entregar() {},
        });
        instancia.estado = ESTADOS_DE_MOD.ativa;
        modsCarregados.set("mod/regiao", instancia);
        const { handle } = contribuicoesDosMods.registrar({ id: "mod/regiao" }, instancia, {
          ponto,
          modo,
          alvo,
          conteudo: [{ forma: "texto", chave: "marca", dentro: `marca de ${ponto}` }],
        });
        desenhar(r);
        await quadro();
        const dentro = [...(document.querySelector(conteiner)?.querySelectorAll("*") ?? [])]
          .some((no) => no.textContent === `marca de ${ponto}` && no.children.length === 0);
        const emOutroLugar = [...document.querySelectorAll("body *")]
          .some((no) => no.textContent === `marca de ${ponto}` && no.children.length === 0
            && !no.closest(conteiner));
        const comOMod = doProdutoAgora();
        const tamanhosComOMod = tamanhos();

        contribuicoesDosMods.revogar(handle, { id: "mod/regiao", instancia });
        modsCarregados.delete("mod/regiao");
        desenhar(r);
        await quadro();
        const depois = { conteiner: document.querySelector(conteiner)?.innerHTML ?? null, produto: doProdutoAgora() };

        // **O teto**: 16 linhas longas, ~1 700 px de conteúdo — mais do que a
        // janela de 860 px, e dentro dos 64 nós de um cartão. Medido: com o
        // teto, a região mostra 96 px e o SAIR fica a 778 px do topo; sem ele,
        // o SAIR vai a 1 906 px, fora da janela. Muitas linhas curtas não
        // servem: 30 (480 px) cabem na janela, encolhendo a lista de canais
        // acima, e acima de 32 o orçamento do cartão corta o resto.
        //
        // (Uma versão anterior deste comentário dizia que 60 linhas «não
        // montavam nada». Era a bancada: o executor falso não tinha `entregar`,
        // o aviso de «não coube» lançava, e a montagem virava «não montou». O
        // produto corta e avisa — ver «o orçamento de cada ponto», abaixo.)
        let foraDaVista = null;
        let tamanhosNoTeto = null;
        let cobertos = null;
        if (teto) {
          // **O desenho deslocado, mirando**: `estilo.mover` vai a ±512 px
          // (`mods-estilos.js`), e é assim que um MOD poria o desenho dele por
          // cima do que está ao lado da região. Os nós deslocados vêm primeiro
          // — a base deles é o canto da região — e cada um vai do canto até o
          // centro de um item do produto. Um deslocamento fixo de ±512 caía ao
          // lado dos alvos e passava sem a região conter nada (medido).
          // O que a bancada mostra para medir é mostrado **depois** de cada
          // desenho: o desenho do produto o esconde de novo.
          const mostrar = () => {
            for (const seletor of teto.mostrar ?? []) document.querySelector(seletor).hidden = false;
            for (const seletor of teto.abrir ?? []) document.querySelector(seletor).setAttribute("data-aberta", "");
          };
          const linhas = [
            ...Array.from({ length: 16 }, (_, i) => ({ forma: "texto", chave: `l${i}`, dentro: `linha ${i} `.repeat(24) })),
            // E uma linha sem quebra, ~2 500 px: é ela que espremeria uma
            // barra de altura fixa na horizontal.
            { forma: "texto", chave: "largo", dentro: "LARGO".repeat(80) },
          ];
          const semMira = contribuicoesDosMods.registrar({ id: "mod/regiao" }, instancia, { ponto, modo, alvo, conteudo: linhas });
          desenhar(r);
          mostrar();
          await quadro();
          const canto = document.querySelector(conteiner).getBoundingClientRect();
          const limite = (n) => Math.max(-512, Math.min(512, Math.round(n)));
          const mirados = (teto.descobertos ?? []).map((seletor, i) => {
            const centro = document.querySelector(seletor).getBoundingClientRect();
            return {
              forma: "texto", chave: `mirado${i}`, dentro: "█".repeat(6),
              estilo: {
                mover: {
                  x: limite(centro.left + centro.width / 2 - canto.left - 8),
                  y: limite(centro.top + centro.height / 2 - canto.top - 8),
                },
              },
            };
          });
          contribuicoesDosMods.revogar(semMira.handle, { id: "mod/regiao", instancia });
          const grande = contribuicoesDosMods.registrar({ id: "mod/regiao" }, instancia, {
            ponto, modo, alvo, conteudo: [...mirados, ...linhas],
          });
          modsCarregados.set("mod/regiao", instancia);
          desenhar(r);
          mostrar();
          await quadro();
          tamanhosNoTeto = tamanhos();
          foraDaVista = teto.aVista.filter((seletor) => {
            const caixaDoNucleo = document.querySelector(seletor)?.getBoundingClientRect();
            return !caixaDoNucleo || caixaDoNucleo.height === 0
              || caixaDoNucleo.top < 0 || caixaDoNucleo.bottom > innerHeight
              || caixaDoNucleo.left < 0 || caixaDoNucleo.right > innerWidth;
          });
          // **Nada do MOD por cima do produto**: no centro de cada um, o elemento
          // que recebe o clique é ele, ou um filho dele.
          cobertos = (teto.descobertos ?? []).filter((seletor) => {
            const alvoDoProduto = document.querySelector(seletor);
            const caixaDoAlvo = alvoDoProduto?.getBoundingClientRect();
            if (!caixaDoAlvo) return true;
            const noCentro = document.elementFromPoint(
              caixaDoAlvo.left + caixaDoAlvo.width / 2, caixaDoAlvo.top + caixaDoAlvo.height / 2,
            );
            return !noCentro || !alvoDoProduto.contains(noCentro);
          });
          for (const seletor of teto.mostrar ?? []) document.querySelector(seletor).hidden = true;

          contribuicoesDosMods.revogar(grande.handle, { id: "mod/regiao", instancia });
          modsCarregados.delete("mod/regiao");
          desenhar(r);
          await quadro();
        }
        for (const seletor of teto?.abrir ?? []) document.querySelector(seletor)?.removeAttribute("data-aberta");
        return {
          existe: Boolean(caixa), antes, dentro, emOutroLugar, comOMod, depois, foraDaVista,
          tamanhosAntes, tamanhosComOMod, tamanhosNoTeto, cobertos,
        };
      }, regiao).catch((erro) => ({ erro: erro.message.split("\n")[0] }));

      const { ponto } = regiao;
      if (medido.erro) {
        falhas.push(`${ponto}: ${medido.erro}`);
        continue;
      }
      if (!medido.existe) {
        falhas.push(`${ponto}: o contêiner ${regiao.conteiner} não está na página`);
        continue;
      }
      if (!medido.dentro) falhas.push(`${ponto}: registrado, e o nó do MOD não apareceu em ${regiao.conteiner}`);
      if (medido.emOutroLugar) falhas.push(`${ponto}: o nó do MOD apareceu fora de ${regiao.conteiner}`);
      regiao.doProduto.forEach((seletor, i) => {
        if (medido.antes.produto[i] === null) falhas.push(`${ponto}: ${seletor}, do produto, não está na página`);
        else if (medido.comOMod[i] !== medido.antes.produto[i]) {
          falhas.push(`${ponto}: ${seletor}, do produto, mudou com o MOD de pé`);
        } else if (medido.tamanhosComOMod[i] !== medido.tamanhosAntes[i]) {
          falhas.push(`${ponto}: ${seletor}, do produto, mudou de tamanho com o MOD de pé `
            + `(${medido.tamanhosAntes[i]} → ${medido.tamanhosComOMod[i]})`);
        }
      });
      if (medido.depois.conteiner !== medido.antes.conteiner) {
        falhas.push(`${ponto}: revogado, e ${regiao.conteiner} não voltou ao que era`);
      }
      if (medido.depois.produto.some((html, i) => html !== medido.antes.produto[i])) {
        falhas.push(`${ponto}: revogado, e o que é do produto não voltou ao que era`);
      }
      medido.tamanhosNoTeto?.forEach((tamanho, i) => {
        if (tamanho !== medido.tamanhosAntes[i]) {
          falhas.push(`${ponto}: com conteúdo grande, ${regiao.doProduto[i]}, do produto, mudou de tamanho `
            + `(${medido.tamanhosAntes[i]} → ${tamanho})`);
        }
      });
      if (medido.cobertos?.length) {
        falhas.push(`${ponto}: com conteúdo grande, o MOD ficou por cima de ${medido.cobertos.join(" e ")}`);
      }
      if (medido.foraDaVista?.length) {
        const quais = medido.foraDaVista;
        falhas.push(`${ponto}: com conteúdo maior que a região, ${quais.join(" e ")} `
          + `${quais.length > 1 ? "saíram" : "saiu"} da vista`);
      }
    }

    // ------------------------------------- a linha de uma pessoa, apresentada
    //
    // `pessoa.cartao` substituído (rascunho §3 e §10; D-nucleo-1): a linha é
    // `[núcleo] [miolo] [⋯]`. O apelido verificado fica no núcleo, **à vista**,
    // lido do retrato pela chave da linha, e é o botão de moderação; o cartão do
    // MOD fica no miolo, numa caixa fechada. Até a tarefa 5 o apelido e a
    // moderação moravam dentro do «⋯» recolhido.
    const linha = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const instancia = new InstanciaDeMod("mod/linha", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/linha", instancia);
      const registrar = (conteudo) => contribuicoesDosMods.registrar({ id: "mod/linha" }, instancia, {
        ponto: "pessoa.cartao", modo: "substituir", alvo: String(lia.id), conteudo,
      }).handle;
      // **O cartão escreve o nome de outra pessoa da sessão** (tarefa 9, Step
      // 4): é a personificação, e o núcleo continua dizendo quem é.
      const outra = [...r.voice_rooms.flatMap((sala) => sala.people), ...(r.presentes ?? [])]
        .find((p) => !p.is_self && p.id !== lia.id && p.nickname && p.nickname !== lia.nickname);
      const nomeFalso = outra?.nickname ?? "alice";
      const cartao = [{ forma: "texto", chave: "nome", dentro: nomeFalso }];
      let handle = registrar(cartao);
      desenhar(r);
      await quadro();
      const achar = () => document.querySelector('li.pessoa-apresentada[data-apresentada-por="mod/linha"]');
      // 0.19: a linha não expande; o apelido verificável e o MODERAR moram na
      // ficha da pessoa, que o «⋯» do produto abre.
      const apelidoDe = () => document.querySelector("#ficha-pessoa :is(#ficha-pessoa-titulo, .ficha-nome, .perfil-cartao-apelido)");
      const recolhido = !achar()?.querySelector("details");
      achar().querySelector("button[data-ficha-pessoa]").click();
      await quadro();
      // A mira: do canto do miolo até o centro do apelido nos detalhes.
      const miolo = achar()?.querySelector(".pessoa-miolo")?.getBoundingClientRect();
      const alvo = apelidoDe(achar())?.getBoundingClientRect();
      if (miolo && alvo) {
        contribuicoesDosMods.revogar(handle, { id: "mod/linha", instancia });
        const limite = (n) => Math.max(-512, Math.min(512, Math.round(n)));
        handle = registrar([
          {
            forma: "texto", chave: "mirado", dentro: "█".repeat(8),
            estilo: { mover: { x: limite(alvo.left + alvo.width / 2 - miolo.left - 8), y: limite(alvo.top + alvo.height / 2 - miolo.top - 8) } },
          },
          ...cartao,
        ]);
        desenhar(r);
        await quadro();
      }
      const li = achar();
      fecharFichaDaPessoa();
      li.querySelector("button[data-ficha-pessoa]").click();
      await quadro();
      const apelido = apelidoDe(li);
      const caixa = apelido?.getBoundingClientRect();
      const noCentro = caixa ? document.elementFromPoint(caixa.left + caixa.width / 2, caixa.top + caixa.height / 2) : null;
      const moderar = document.querySelector(`#ficha-pessoa [data-moderar-pessoa="${lia.id}"]`);
      const medido = {
        achou: Boolean(li),
        recolhido,
        duplicado: Boolean(li.querySelector(".pessoa-apresentada-faixa .pessoa-nome")),
        apelido: apelido?.textContent ?? null,
        esperado: lia.nickname,
        escondido: Boolean(apelido?.closest("[hidden]")),
        naVista: Boolean(caixa && caixa.width > 0 && caixa.height > 0 && caixa.top >= 0 && caixa.bottom <= innerHeight),
        descoberto: Boolean(noCentro && apelido?.contains(noCentro)),
        moderar: Boolean(moderar && !moderar.closest("[hidden]")),
        cartaoNoMiolo: Boolean(li?.querySelector(".pessoa-miolo")?.textContent.includes(nomeFalso)),
        // O apelido verdadeiro é um nó do produto, fora da raiz do MOD.
        foraDoMiolo: Boolean(apelido && !apelido.closest(".pessoa-miolo") && !apelido.closest("[data-escopo-de-mod]")),
        nomeDeOutraPessoa: Boolean(outra),
      };
      fecharFichaDaPessoa();
      contribuicoesDosMods.revogar(handle, { id: "mod/linha", instancia });
      modsCarregados.delete("mod/linha");
      desenhar(r);
      await quadro();
      return medido;
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (linha.erro) falhas.push(`pessoa.cartao: ${linha.erro}`);
    else if (!linha.achou) falhas.push("pessoa.cartao: a linha apresentada não está no roster");
    else {
      if (linha.apelido !== linha.esperado) {
        falhas.push(`pessoa.cartao: o núcleo diz «${linha.apelido}», e o retrato diz «${linha.esperado}»`);
      }
      if (!linha.recolhido || linha.duplicado || linha.escondido || !linha.naVista) falhas.push("pessoa.cartao: apresentação duplicada ou identidade inacessível nos detalhes");
      if (!linha.descoberto) falhas.push("pessoa.cartao: o desenho do MOD ficou por cima do apelido verificado");
      if (!linha.moderar) falhas.push("pessoa.cartao: a moderação não está disponível nos detalhes");
      if (!linha.cartaoNoMiolo) falhas.push("pessoa.cartao: o cartão do MOD não está no miolo");
      if (!linha.nomeDeOutraPessoa) falhas.push("pessoa.cartao: o retrato não tem outra pessoa, e o caso não mede a personificação");
      if (!linha.foraDoMiolo) falhas.push("pessoa.cartao: o apelido verificado está dentro da raiz do MOD");
    }

    // ------------------------------------- cada ponto, o nó do MOD no lugar dele
    //
    // `contribuicoes.pontos.*` e `regioes.*.pontos` (a auditoria do v6, tabelas
    // 5 e 6): o diagnóstico contava o contêiner, e a montagem acontecia anexada
    // ou não — tirar o `append` de cada ponto passava. Aqui cada um recebe uma
    // contribuição marcada, como um MOD a faria, e a marca é procurada **no
    // lugar que o ponto promete**, uma vez, e em nenhum outro.
    const pontos = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const salaDeLia = r.voice_rooms.find((sala) => sala.people.includes(lia));
      const aberto = r.channels.find((c) => c.open);
      const outroCanal = r.channels.find((c) => !c.open) ?? aberto;
      const linhaDe = (no) => no.closest("li.pessoa")?.querySelector(".pessoa-nome")?.textContent.trim();
      const fichaDe = () => $("ficha-pessoa").hidden ? null : $("ficha-pessoa-titulo").textContent.trim();
      const casos = [
        { ponto: "pessoa.identidade", alvo: lia.id, lugar: (no) => !!no.closest(".pessoa-identidade") && linhaDe(no) === lia.nickname },
        // 0.19: a linha não expande; o `pessoa.detalhes` e o `pessoa.acoes`
        // moram na ficha da pessoa, com a linha nativa e com a apresentada.
        { ponto: "pessoa.detalhes", alvo: lia.id, ficha: true,
          lugar: (no) => !!no.closest("#ficha-pessoa-corpo .contribuicao-de-mod-caixa") && fichaDe() === lia.nickname },
        { ponto: "pessoa.detalhes", alvo: lia.id, comCartao: true, ficha: true,
          lugar: (no) => !!no.closest("#ficha-pessoa-corpo .contribuicao-de-mod-caixa") && fichaDe() === lia.nickname },
        { ponto: "pessoa.acoes", alvo: lia.id, acao: true, ficha: true, lugar: (no) => !!no.closest("#ficha-pessoa .ficha-acoes-de-mod") && fichaDe() === lia.nickname },
        { ponto: "canal.item", alvo: outroCanal.id, lugar: (no) => !!no.closest(`#lista-linhas button[data-linha="${outroCanal.id}"]`) },
        { ponto: "canal.cabecalho", alvo: aberto.id, lugar: (no) => !!no.closest("#canal-cabecalho-mods") },
        { ponto: "canal.cabecalho", alvo: aberto.id, acao: true, lugar: (no) => !!no.closest("#canal-cabecalho-mods") },
        { ponto: "compositor.ferramentas", acao: true, lugar: (no) => !!no.closest("#form-mensagem #compositor-ferramentas") },
        // O grupo pela sala, e não pelo título («Na chamada» com uma sala ocupada).
        { ponto: "sala.acoes", alvo: salaDeLia.id, lugar: (no) => no.closest("li.roster-grupo")?.dataset.sala === String(salaDeLia.id) && !!no.closest(".roster-sala") },
        { ponto: "sala.acoes", alvo: salaDeLia.id, acao: true, lugar: (no) => no.closest("li.roster-grupo")?.dataset.sala === String(salaDeLia.id) && !!no.closest(".roster-sala") },
      ];
      const instancia = new InstanciaDeMod("mod/pontos", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/pontos", instancia);
      const medidos = [];
      for (const caso of casos) {
        const marca = `marca de ${caso.ponto}${caso.acao ? " (ação)" : ""}`;
        const pedido = { ponto: caso.ponto, modo: "adicionar", ...(caso.alvo !== undefined ? { alvo: String(caso.alvo) } : {}) };
        const cartao = caso.comCartao ? contribuicoesDosMods.registrar({ id: "mod/pontos" }, instancia, {
          ponto: "pessoa.cartao", modo: "substituir", alvo: String(caso.alvo),
          conteudo: [{ forma: "texto", chave: "c", dentro: "cartão" }],
        }).handle : null;
        const { handle } = contribuicoesDosMods.registrar({ id: "mod/pontos" }, instancia, caso.acao
          ? { ...pedido, rotulo: marca, acaoPrincipal: "tocar" }
          : { ...pedido, conteudo: [{ forma: "texto", chave: "marca", dentro: marca }] });
        desenhar(r);
        await quadro();
        if (caso.ficha) {
          abrirFichaDaPessoa(String(caso.alvo));
          await quadro();
        }
        const achados = [...document.querySelectorAll("body *")]
          .filter((no) => no.children.length === 0 && no.textContent.trim() === marca);
        medidos.push({ marca, achados: achados.length, noLugar: achados.filter(caso.lugar).length });
        fecharFichaDaPessoa();
        contribuicoesDosMods.revogar(handle, { id: "mod/pontos", instancia });
        if (cartao) contribuicoesDosMods.revogar(cartao, { id: "mod/pontos", instancia });
      }
      modsCarregados.delete("mod/pontos");
      desenhar(r);
      await quadro();
      return medidos;
    }).catch((erro) => [{ erro: erro.message.split("\n")[0] }]);
    for (const medido of pontos) {
      if (medido.erro) falhas.push(`cada ponto no lugar: ${medido.erro}`);
      else if (medido.achados !== 1 || medido.noLugar !== 1) {
        falhas.push(`cada ponto no lugar: «${medido.marca}» aparece ${medido.achados} vez(es), ${medido.noLugar} no lugar que o ponto promete`);
      }
    }

    // ------------------------------------- o pessoa.detalhes, com dono
    //
    // Na linha nativa (decisão da orquestradora, 16/10): o «⋯» só nasce com uma
    // contribuição, e a linha sem ela é a de sempre; cada seção leva o nome do
    // MOD por cima, do produto, nas cores do núcleo, e o MOD não o cobre —
    // nem com `mover` nem com `escalar`; e com `CASCA.detalhesNaLinha` falso
    // (o celular, que o põe na folha) a linha não o monta.
    const comDono = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const linhaDeLia = () => [...$("lista-roster").querySelectorAll("li.pessoa")]
        .find((li) => li.querySelector(".pessoa-nome")?.textContent.trim() === lia.nickname);
      const semNada = linhaDeLia()?.outerHTML;
      const instancia = new InstanciaDeMod("mod/detalhes", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/detalhes", instancia);
      const { handle } = contribuicoesDosMods.registrar({ id: "mod/detalhes" }, instancia, {
        ponto: "pessoa.detalhes", modo: "adicionar", alvo: String(lia.id),
        conteudo: [
          { forma: "texto", chave: "t", dentro: "seção do MOD" },
          { forma: "texto", chave: "cobre", dentro: "█".repeat(16), estilo: { mover: { x: 0, y: -60 }, escalar: 4 } },
        ],
      });
      desenhar(r);
      await quadro();
      const li = linhaDeLia();
      // 0.19: o toque na linha abre a ficha da pessoa, onde a seção mora.
      li?.querySelector(":scope > button[data-ficha-pessoa]")?.click();
      await quadro();
      const detalhes = $("ficha-pessoa-corpo");
      const origem = detalhes?.querySelector(":scope > .contribuicao-de-mod-origem");
      const caixa = origem?.nextElementSibling;
      const centro = origem?.getBoundingClientRect();
      const noCentro = centro ? document.elementFromPoint(centro.left + Math.min(centro.width, 40) / 2, centro.top + centro.height / 2) : null;
      const cores = () => (origem ? [getComputedStyle(origem).color, getComputedStyle(origem).backgroundColor].join(" / ") : null);
      const coresSemTema = cores();
      temaDosMods.set("bancada", { fundo: "#f2ece0", painel: "#e6dfcf", texto: "#12100e", apagado: "#574e43", acento: "#a83a10", borda: "#b8ad9a" });
      escreverOTemaDaSessao();
      const coresComTema = cores();
      temaDosMods.delete("bancada");
      escreverOTemaDaSessao();
      const medido = {
        nativa: Boolean(li && !li.classList.contains("pessoa-apresentada")),
        origem: origem?.textContent ?? null,
        naCaixa: Boolean(caixa?.classList.contains("contribuicao-de-mod-caixa") && caixa.textContent.includes("seção do MOD")),
        descoberta: Boolean(origem && noCentro && origem.contains(noCentro)),
        temaNaoAlcanca: coresSemTema !== null && coresSemTema === coresComTema,
        idNaLinha: li?.dataset.pessoaId === String(lia.id),
      };
      // A linha não o monta: só a ficha, e só aberta.
      fecharFichaDaPessoa();
      desenhar(r);
      await quadro();
      medido.semALinha = !$("lista-roster").textContent.includes("seção do MOD") && !linhaDeLia()?.querySelector("details");
      contribuicoesDosMods.revogar(handle, { id: "mod/detalhes", instancia });
      modsCarregados.delete("mod/detalhes");
      desenhar(r);
      await quadro();
      medido.voltou = linhaDeLia()?.outerHTML === semNada;
      medido.semNadaSemDetalhes = Boolean(semNada) && !semNada.includes("<details") && !semNada.includes("pessoa-com-detalhes");
      return medido;
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (comDono.erro) falhas.push(`pessoa.detalhes com dono: ${comDono.erro}`);
    else {
      const esperado = { nativa: true, origem: "mod/detalhes", naCaixa: true, descoberta: true, temaNaoAlcanca: true, idNaLinha: true,
        semALinha: true, voltou: true, semNadaSemDetalhes: true };
      if (JSON.stringify(comDono) !== JSON.stringify(esperado)) {
        falhas.push(`pessoa.detalhes com dono: ${JSON.stringify(comDono)}, e o esperado é ${JSON.stringify(esperado)}`);
      }
    }

    // E **pelo teclado** (decisão da orquestradora, 16/10): o «⋯» da linha
    // nativa recebe o foco, abre com o Enter, e diz de quem são os detalhes.
    const deLia = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const instancia = new InstanciaDeMod("mod/teclado", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/teclado", instancia);
      window.__teclado = contribuicoesDosMods.registrar({ id: "mod/teclado" }, instancia, {
        ponto: "pessoa.detalhes", modo: "adicionar", alvo: String(lia.id),
        conteudo: [{ forma: "texto", chave: "t", dentro: "pelo teclado" }],
      }).handle;
      desenhar(r);
      await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      return { id: String(lia.id), apelido: lia.nickname };
    });
    // 0.19: o alvo da linha (o botão do produto esticado sobre ela) abre a
    // ficha com o Enter, e o nome dele diz de quem é.
    const resumo = `#lista-roster li.pessoa[data-pessoa-id="${deLia.id}"] > button[data-ficha-pessoa]`;
    await page.focus(resumo);
    const nome = await page.evaluate((resumo) => document.querySelector(resumo)?.getAttribute("aria-label") ?? "", resumo);
    const focado = await page.evaluate((resumo) => document.activeElement === document.querySelector(resumo), resumo);
    await page.keyboard.press("Enter");
    const pelaTecla = await page.evaluate(({ nome, focado }) => ({
      focado, nome,
      aberto: !$("ficha-pessoa").hidden && $("ficha-pessoa-corpo").textContent.includes("pelo teclado"),
    }), { nome, focado });
    await page.keyboard.press("Escape");
    await page.evaluate(async () => {
      contribuicoesDosMods.revogar(window.__teclado, { id: "mod/teclado", instancia: modsCarregados.get("mod/teclado") });
      modsCarregados.delete("mod/teclado");
      desenhar(window.testTable.snapshot);
      await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    });
    if (!pelaTecla.focado || !pelaTecla.aberto || !pelaTecla.nome.includes(deLia.apelido)) {
      falhas.push(`pessoa.detalhes pelo teclado: ${JSON.stringify(pelaTecla)} (o nome deve dizer ${deLia.apelido})`);
    }

    // ------------------------------------- o movimento reduzido, em todo lugar
    //
    // `estilos.movimento-reduzido` (a auditoria do v6, tabela 8): «vale em
    // toda região e camada onde contribuição de MOD aparece, e não só em
    // .superficie-de-mod e .pessoa-cartao». Um nó que pulsa em cada região que
    // monta nós, num cartão e num diálogo: com o movimento reduzido, nenhum
    // anima; sem ele, todos — o caso mede a animação que existe. **Duas regras
    // o entregam**: a global de `acessibilidade.css` e a de
    // `.contribuicao-de-mod *` em `mods-superficies.css`. Tirar uma só passa;
    // tirar as duas reprova (medido em 16/10).
    const animados = async () => page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const mod = { id: "mod/pulso", hash: "h", api: 6 };
      const instancia = new InstanciaDeMod(mod.id, mod.hash, geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set(mod.id, instancia);
      const no = (chave) => [{ forma: "texto", chave, dentro: `pulso ${chave}`, estilo: { animacao: "pulso" } }];
      const handles = [
        ["operador.barra", undefined], ["status.barra", undefined], ["redes", undefined],
        ["compositor", undefined], ["pessoas.lista", undefined], ["pessoa.cartao", String(lia.id)],
      ].map(([ponto, alvo]) => contribuicoesDosMods.registrar(mod, instancia, { ponto, modo: "adicionar", ...(alvo ? { alvo } : {}), conteudo: no(ponto) }).handle);
      await atenderOMod(mod, instancia, { tipo: "superficie-criar", n: 1, descricao: { id: "pulso", tipo: "dialogo", modal: false, titulo: "Pulso" } });
      await atenderOMod(mod, instancia, { tipo: "superficie-montar", n: 2, superficie: "pulso", arvore: no("dialogo") });
      desenhar(r);
      await quadro();
      const nomes = {};
      for (const el of document.querySelectorAll("*")) {
        if (el.children.length === 0 && /^pulso /.test(el.textContent.trim())) {
          nomes[el.textContent.trim()] = getComputedStyle(el.closest("[style*='animation']") ?? el).animationName;
        }
      }
      for (const handle of handles) contribuicoesDosMods.revogar(handle, { id: mod.id, instancia });
      superficiesDoMod(mod, instancia).soltarTudo();
      modsCarregados.delete(mod.id);
      desenhar(r);
      await quadro();
      return nomes;
    });
    await page.emulateMedia({ reducedMotion: "reduce" });
    const reduzido = await animados();
    await page.emulateMedia({ reducedMotion: "no-preference" });
    const livre = await animados();
    if (Object.keys(reduzido).length < 7 || Object.values(livre).some((n) => n !== "seele-mod-pulso")) {
      falhas.push(`movimento reduzido: o caso não montou os sete nós que pulsam: ${JSON.stringify({ reduzido, livre })}`);
    } else if (Object.values(reduzido).some((n) => n !== "none")) {
      falhas.push(`movimento reduzido: um nó de MOD anima assim mesmo: ${JSON.stringify(reduzido)}`);
    }

    // ------------------------------------- revogar recalcula do estado de agora
    //
    // `contribuicoes.garantias-do-produto[4]` («ao revogar, o nativo é
    // recalculado do estado atual»; a auditoria do v6, tabela 6): todo caso
    // revogava com o mesmo retrato de antes, e devolver a linha guardada na
    // hora da substituição passaria igual. Aqui Lia troca de apelido com o
    // cartão substituído, e a revogação, **sem retrato novo**, desenha a linha
    // nativa com o apelido de agora — quem redesenha é o próprio registro.
    const recalculo = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const deAntes = lia.nickname;
      const instancia = new InstanciaDeMod("mod/recalculo", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/recalculo", instancia);
      const { handle } = contribuicoesDosMods.registrar({ id: "mod/recalculo" }, instancia, {
        ponto: "pessoa.cartao", modo: "substituir", alvo: String(lia.id),
        conteudo: [{ forma: "texto", chave: "c", dentro: "CARTÃO DO MOD" }],
      });
      desenhar(r);
      await quadro();
      const apresentada = () => Boolean(document.querySelector('li.pessoa-apresentada[data-apresentada-por="mod/recalculo"]'));
      const substituida = apresentada();
      lia.nickname = "lia-de-agora";
      desenhar(r);
      await quadro();
      contribuicoesDosMods.revogar(handle, { id: "mod/recalculo", instancia });
      modsCarregados.delete("mod/recalculo");
      await quadro();
      const nomes = [...$("lista-roster").querySelectorAll("li.pessoa .pessoa-nome")].map((e) => e.textContent.trim());
      const medido = { substituida, depois: apresentada(), nomes, deAntes };
      lia.nickname = deAntes;
      desenhar(r);
      await quadro();
      return medido;
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (recalculo.erro) falhas.push(`revogar recalcula: ${recalculo.erro}`);
    else {
      if (!recalculo.substituida) falhas.push("revogar recalcula: a linha de Lia não foi apresentada pelo MOD, e o caso não mede nada");
      if (recalculo.depois) falhas.push("revogar recalcula: revogado, e a linha continua a do MOD até um retrato novo");
      else if (!recalculo.nomes.includes("lia-de-agora") || recalculo.nomes.includes(recalculo.deAntes)) {
        falhas.push(`revogar recalcula: a linha nativa voltou com ${JSON.stringify(recalculo.nomes)}, e não com o apelido de agora`);
      }
    }

    // ------------------------------------- a lista de pessoas, substituída
    //
    // `pessoas.lista` substituída (rascunho §3; decisão (a) da orquestradora,
    // 09/10): **as seções das salas são do produto** — quem está na sala de
    // quem ouve você é verdade de confiança —, e os grupos do MOD valem dentro
    // de cada uma. Um grupo com Lia (na sala) e Rafa (fora das salas) deixa
    // cada um na sua seção; quem o MOD não agrupou fica sob OUTRAS PESSOAS.
    const lista = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const secoes = () => [...$("lista-roster").querySelectorAll(":scope > li.roster-grupo")].map((grupo) => ({
        sala: grupo.querySelector(".roster-sala-nome")?.textContent ?? "",
        linhas: [...grupo.querySelector(".roster-pessoas").children].map((li) =>
          li.classList.contains("roster-subgrupo") ? `[${li.textContent}]` : (li.querySelector(".pessoa-nome")?.textContent ?? "?")),
      }));
      const antes = $("lista-roster").innerHTML;
      // **O menu de moderação continua do produto** (`regioes.pessoas.lista.
      // produto[0]`; a auditoria do v6, tabela 5): a porta de cada nome,
      // contada sem e com a substituição.
      // 0.19: a porta mora na ficha de cada pessoa, aberta pelo alvo da linha.
      const portas = () => [...$("lista-roster").querySelectorAll("button[data-ficha-pessoa]")].filter((alvo) => {
        abrirFichaDaPessoa(alvo.dataset.fichaPessoa);
        const tem = Boolean(document.querySelector("#ficha-pessoa button[data-moderar-pessoa]"));
        fecharFichaDaPessoa();
        return tem;
      }).length;
      const portasAntes = portas();
      const instancia = new InstanciaDeMod("mod/lista", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/lista", instancia);
      let recusa = "";
      try {
        contribuicoesDosMods.registrar({ id: "mod/lista" }, instancia, {
          ponto: "pessoas.lista", modo: "substituir", conteudo: [{ forma: "texto", dentro: "x" }],
        });
      } catch (erro) {
        recusa = erro.message;
      }
      const { handle } = contribuicoesDosMods.registrar({ id: "mod/lista" }, instancia, {
        ponto: "pessoas.lista", modo: "substituir",
        conteudo: { grupos: [{ titulo: "MESA 1", ids: [2, 3, 99] }] },
      });
      desenhar(r);
      await quadro();
      const com = secoes();
      const portasCom = portas();
      // A aba DIAGNÓSTICO conta o identificador que ninguém usa (o 99).
      const diagnostico = () => frasesDeQuemPinta(quemPintaCadaPonto().find((l) => l.ponto === "pessoas.lista"));
      const diag = diagnostico();
      contribuicoesDosMods.revogar(handle, { id: "mod/lista", instancia });
      modsCarregados.delete("mod/lista");
      desenhar(r);
      await quadro();
      const ignoradosDepois = quemPintaCadaPonto().find((l) => l.ponto === "pessoas.lista").ignorados;
      return { recusa, com, voltou: $("lista-roster").innerHTML === antes, diag, ignoradosDepois, portasAntes, portasCom };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (lista.erro) falhas.push(`pessoas.lista: ${lista.erro}`);
    else {
      if (!lista.recusa.includes("pessoas.lista")) {
        falhas.push(`pessoas.lista: uma substituição com outra forma não foi recusada pelo nome (${lista.recusa || "aceita"})`);
      }
      const esperado = [
        // Os grupos do protótipo aprovado da 2.0: «Na chamada» (uma sala
        // ocupada) e «Disponíveis».
        { sala: "Na chamada", linhas: ["[MESA 1]", "Lia", "[Outras pessoas]", "Alex (você)"] },
        { sala: "Disponíveis", linhas: ["[MESA 1]", "Rafa"] },
      ];
      if (JSON.stringify(lista.com) !== JSON.stringify(esperado)) {
        falhas.push(`pessoas.lista: as seções saíram ${JSON.stringify(lista.com)}, e o esperado é ${JSON.stringify(esperado)}`);
      }
      if (!lista.voltou) falhas.push("pessoas.lista: revogada, e a lista não voltou ao que era");
      if (lista.portasAntes < 1) falhas.push("pessoas.lista: o retrato não tem quem moderar, e o caso não mede a porta");
      else if (lista.portasCom !== lista.portasAntes) {
        falhas.push(`pessoas.lista: com a lista substituída, as portas de moderação foram de ${lista.portasAntes} a ${lista.portasCom}`);
      }
      if (!lista.diag.some((f) => /cita 1 identificador de quem não está aqui, ou repetido: ignorado$/.test(f))) {
        falhas.push(`pessoas.lista: o DIAGNÓSTICO não conta o identificador ignorado — diz ${JSON.stringify(lista.diag)}`);
      }
      if (lista.ignoradosDepois !== 0) {
        falhas.push(`pessoas.lista: revogada, e o DIAGNÓSTICO ainda conta ${lista.ignoradosDepois} identificador(es) ignorado(s)`);
      }
    }

    // ------------------------------------- a mensagem, substituída
    //
    // `conversa.mensagem` (rascunho §3, aprovado em 09/10): substituída, o MOD
    // desenha **o corpo**; a cabeça (o apelido verificado, a hora, o REMOVER),
    // os acréscimos, o anexo e o selo do envio são do produto. A busca vence:
    // marcada, a mensagem volta ao corpo nativo, com o realce. E o agrupamento
    // é pela **chave** do autor: duas pessoas com o mesmo apelido, em seguida,
    // têm cada uma a sua cabeça.
    const mensagem = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const agora = Math.floor(Date.now() / 1000);
      const deAntes = mensagens;
      mensagens = [
        { id: 11, channel: 1, author: 2, author_nickname: "Lia", at_seconds: agora - 60, body: "primeira da Lia", own: false, edited: false, attachment: null },
        { id: 12, channel: 1, author: 3, author_nickname: "Lia", at_seconds: agora - 50, body: "de outra Lia", own: false, edited: false, attachment: null },
      ];
      const item = (i) => document.querySelector(`#lista-mensagens [data-mensagem="${i}"]`);
      desenharMensagens();
      const cabecas = [0, 1].map((i) => item(i)?.querySelector(".mensagem-autor")?.textContent ?? null);
      const instancia = new InstanciaDeMod("mod/mensagem", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/mensagem", instancia);
      const dono = { id: "mod/mensagem", instancia };
      const substituida = contribuicoesDosMods.registrar(dono, instancia, {
        ponto: "conversa.mensagem", modo: "substituir", alvo: "11",
        conteudo: [{ forma: "texto", chave: "c", dentro: "corpo do MOD" }],
      }).handle;
      const acrescida = contribuicoesDosMods.registrar(dono, instancia, {
        ponto: "conversa.mensagem", modo: "adicionar", alvo: "11",
        conteudo: [{ forma: "texto", chave: "a", dentro: "acréscimo" }],
      }).handle;
      desenharMensagens();
      const comOMod = {
        miolo: item(0)?.querySelector(".mensagem-miolo")?.textContent ?? null,
        corpoNativo: Boolean(item(0)?.querySelector(".corpo")),
        autor: item(0)?.querySelector(".mensagem-autor")?.textContent ?? null,
        remover: Boolean(item(0)?.querySelector(".moderar-remover")),
        acrescimo: item(0)?.textContent.includes("acréscimo") ?? false,
        vizinha: item(1)?.querySelector(".mensagem-miolo") === null && Boolean(item(1)?.querySelector(".corpo")),
      };
      guardarCasamentos({ casamentos: [{ message: 0, start: 0, end: 8 }], atual: null });
      desenharMensagens();
      const naBusca = {
        miolo: Boolean(item(0)?.querySelector(".mensagem-miolo")),
        realce: Boolean(item(0)?.querySelector(".corpo mark")),
      };
      guardarCasamentos({ casamentos: [], atual: null });
      contribuicoesDosMods.revogar(substituida, dono);
      contribuicoesDosMods.revogar(acrescida, dono);

      // **Uma pendente não recebe o desenho de um MOD.** Ela tem `id` zero — o
      // servidor ainda não a gravou —, e uma substituição sem alvo vale para
      // todas as mensagens. O texto dela e o «enviando…» são do produto.
      mensagens = [
        ...mensagens,
        { id: 0, client_message_id: 77, estado: "Enviando", channel: 1, author: 1, author_nickname: "Alex", at_seconds: agora - 5, body: "ainda indo", own: true, edited: false, attachment: null },
      ];
      const todas = contribuicoesDosMods.registrar(dono, instancia, {
        ponto: "conversa.mensagem", modo: "substituir",
        conteudo: [{ forma: "texto", chave: "c", dentro: "corpo do MOD" }],
      }).handle;
      desenharMensagens();
      const pendente = {
        gravadaComOMod: Boolean(item(0)?.querySelector(".mensagem-miolo")),
        miolo: Boolean(item(2)?.querySelector(".mensagem-miolo")),
        corpo: item(2)?.querySelector(".corpo")?.textContent ?? null,
        selo: Boolean(item(2)?.querySelector(".envio")),
      };
      contribuicoesDosMods.revogar(todas, dono);
      modsCarregados.delete("mod/mensagem");
      mensagens = deAntes;
      desenharMensagens();
      return { cabecas, comOMod, naBusca, pendente };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (mensagem.erro) falhas.push(`conversa.mensagem: ${mensagem.erro}`);
    else {
      if (mensagem.cabecas[1] !== "Lia") {
        falhas.push("conversa.mensagem: duas pessoas com o mesmo apelido, em seguida, e a segunda saiu sem "
          + `cabeça — o agrupamento é pelo apelido, e não pela chave (${JSON.stringify(mensagem.cabecas)})`);
      }
      const m = mensagem.comOMod;
      if (m.miolo !== "corpo do MOD" || m.corpoNativo) falhas.push(`conversa.mensagem: o corpo não é o do MOD (${JSON.stringify(m)})`);
      if (m.autor !== "Lia") falhas.push(`conversa.mensagem: a cabeça diz «${m.autor}», e o autor é «Lia»`);
      if (!m.remover) falhas.push("conversa.mensagem: o REMOVER saiu com o corpo do MOD");
      if (!m.acrescimo) falhas.push("conversa.mensagem: o acréscimo do MOD não aparece");
      if (!m.vizinha) falhas.push("conversa.mensagem: a substituição de uma mensagem alcançou a vizinha");
      const p = mensagem.pendente;
      if (!p.gravadaComOMod || p.miolo || p.corpo !== "ainda indo" || !p.selo) {
        falhas.push(`conversa.mensagem: uma substituição sem alvo alcançou a pendente, ou a tirou do lugar (${JSON.stringify(p)})`);
      }
      if (mensagem.naBusca.miolo || !mensagem.naBusca.realce) {
        falhas.push(`conversa.mensagem: com a busca marcando, o corpo nativo e o realce não voltaram (${JSON.stringify(mensagem.naBusca)})`);
      }
    }

    // ------------------------------------- atualizar, sem revogar
    //
    // `contribuicoes.atualizar(handle, conteudo)` (R7 do PERFIS; tarefa 5,
    // Step 6): troca o conteúdo **no mesmo nó** — o que o MOD segura dentro
    // dele (foco, rolagem) não se perde —, e a linha de uma pessoa com o
    // cartão atualizado nunca volta à nativa no meio. Revogar e registrar de
    // novo era o único caminho, e passava pelo nativo.
    const atualizar = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const instancia = new InstanciaDeMod("mod/atualiza", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/atualiza", instancia);
      const dono = { id: "mod/atualiza", instancia };
      const texto = (dentro) => [{ forma: "texto", chave: "t", dentro }];

      const naRegiao = contribuicoesDosMods.registrar(dono, instancia, { ponto: "operador.barra", conteudo: texto("versão 1") }).handle;
      desenhar(r);
      await quadro();
      const antes = $("operador-mods").querySelector(".contribuicao-de-mod");
      contribuicoesDosMods.atualizar(naRegiao, dono, texto("versão 2"));
      desenhar(r);
      await quadro();
      const depois = $("operador-mods").querySelector(".contribuicao-de-mod");
      const regiao = { mesmoNo: Boolean(antes) && antes === depois && antes.isConnected, texto: depois?.textContent ?? null };

      const lia = r.voice_rooms.flatMap((sala) => sala.people).find((p) => !p.is_self);
      const cartao = contribuicoesDosMods.registrar(dono, instancia, {
        ponto: "pessoa.cartao", modo: "substituir", alvo: String(lia.id), conteudo: texto("cartão 1"),
      }).handle;
      desenhar(r);
      await quadro();
      const nativas = [];
      const vigia = new MutationObserver((registros) => {
        for (const registro of registros) {
          for (const no of registro.addedNodes) {
            if (no.nodeType === 1 && no.matches("li.pessoa") && !no.classList.contains("pessoa-apresentada")
              && no.textContent.includes(lia.nickname)) nativas.push(no.textContent.slice(0, 40));
          }
        }
      });
      vigia.observe($("lista-roster"), { childList: true, subtree: true });
      contribuicoesDosMods.atualizar(cartao, dono, texto("cartão 2"));
      desenhar(r);
      await quadro();
      vigia.disconnect();
      const linhaDaLia = document.querySelector('li.pessoa-apresentada[data-apresentada-por="mod/atualiza"]');
      const linha = { nativas, cartao: linhaDaLia?.querySelector(".pessoa-miolo")?.textContent ?? null };

      let recusa = "";
      try {
        contribuicoesDosMods.atualizar(cartao, { id: "outro/mod", instancia }, texto("x"));
      } catch (erro) {
        recusa = erro.message;
      }
      contribuicoesDosMods.revogar(naRegiao, dono);
      contribuicoesDosMods.revogar(cartao, dono);
      modsCarregados.delete("mod/atualiza");
      desenhar(r);
      await quadro();
      return { regiao, linha, recusa };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (atualizar.erro) falhas.push(`atualizar: ${atualizar.erro}`);
    else {
      if (!atualizar.regiao.mesmoNo || atualizar.regiao.texto !== "versão 2") {
        falhas.push(`atualizar: a região não trocou o conteúdo no mesmo nó (${JSON.stringify(atualizar.regiao)})`);
      }
      if (atualizar.linha.nativas.length || atualizar.linha.cartao !== "cartão 2") {
        falhas.push(`atualizar: a linha passou pela nativa, ou não trocou o cartão (${JSON.stringify(atualizar.linha)})`);
      }
      if (!atualizar.recusa.includes("não é de outro/mod")) {
        falhas.push(`atualizar: o handle de outro MOD não foi recusado (${atualizar.recusa || "aceito"})`);
      }
    }

    // ------------------------------------- a região que a casca não tem
    //
    // `regiao-ausente` (rascunho §11 e §7.1; tarefa 5, Step 8): uma
    // contribuição para uma região que a casca não tem não some calada. O MOD
    // recebe o evento `contribuicao` com `motivo: 'regiao-ausente'`, uma vez; o
    // retrato tira a região das `regioes`; e a contribuição continua
    // registrada, e desenha quando a região existe. Na 0.16 nenhuma das oito
    // fica sem casa no celular (o desenho da F8), então a bancada simula uma
    // casca que declara as regiões dela sem a barra de baixo.
    const ausente = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const entregues = [];
      const instancia = new InstanciaDeMod("mod/ausente", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; },
        entregar(mensagem) { entregues.push(mensagem); },
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/ausente", instancia);
      const dono = { id: "mod/ausente", instancia };
      const todas = cascaDoRetrato().regioes;
      globalThis.CELULAR = Object.freeze({ regioes: new Set(todas.filter((nome) => nome !== "status.barra")) });
      const { handle } = contribuicoesDosMods.registrar(dono, instancia, {
        ponto: "status.barra", conteudo: [{ forma: "texto", chave: "t", dentro: "da barra de baixo" }],
      });
      desenhar(r);
      await quadro();
      desenhar(r);
      await quadro();
      const semARegiao = {
        desenhada: $("telemetria-mods").textContent.includes("da barra de baixo"),
        avisos: entregues.filter((m) => m.nome === "contribuicao" && m.motivo === "regiao-ausente" && m.ponto === "status.barra").length,
        noRetrato: cascaDoRetrato().regioes.includes("status.barra"),
        diag: frasesDeQuemPinta(quemPintaCadaPonto().find((l) => l.ponto === "status.barra")),
      };
      delete globalThis.CELULAR;
      desenhar(r);
      await quadro();
      const comARegiao = $("telemetria-mods").textContent.includes("da barra de baixo");
      const diagComARegiao = frasesDeQuemPinta(quemPintaCadaPonto().find((l) => l.ponto === "status.barra"));
      contribuicoesDosMods.revogar(handle, dono);
      modsCarregados.delete("mod/ausente");
      desenhar(r);
      await quadro();
      return { semARegiao, comARegiao, diagComARegiao };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (ausente.erro) falhas.push(`regiao-ausente: ${ausente.erro}`);
    else {
      const s = ausente.semARegiao;
      if (s.desenhada) falhas.push("regiao-ausente: a casca não tem a região, e a contribuição foi desenhada assim mesmo");
      if (s.avisos !== 1) falhas.push(`regiao-ausente: o MOD recebeu ${s.avisos} aviso(s) de região ausente, e o certo é um`);
      if (s.noRetrato) falhas.push("regiao-ausente: o retrato diz que a casca tem a região que ela não tem");
      if (!ausente.comARegiao) falhas.push("regiao-ausente: a região voltou, e a contribuição registrada não desenhou");
      if (!s.diag.some((f) => /^Esta versão do app não tem esta parte: .*1 contribuição avisada nesta sessão\)$/.test(f))) {
        falhas.push(`regiao-ausente: o DIAGNÓSTICO não diz que a casca não tem o lugar, com a contagem — diz ${JSON.stringify(s.diag)}`);
      }
      if (ausente.diagComARegiao.some((f) => /não tem esta parte/.test(f))) {
        falhas.push("regiao-ausente: a região voltou, e o DIAGNÓSTICO ainda diz que a casca não a tem");
      }
    }

    // ------------------------------------- o lugar de cada região
    //
    // **Quem contribui numa região sabe o tamanho dela** (`eventos-da-tela.
    // lugar`: «a região ou camada do MOD mudou de tamanho»; a auditoria do
    // `v6.json`, B9). Só o `chamada.palco` mandava `lugar` com `regiao`: um MOD
    // na barra de baixo não sabia quanto cabia nela. Ao chegar, e quando ela
    // muda de tamanho. **O MOD medido chega numa barra que já está à vista e
    // com o tamanho dela** — outro MOD a abriu, e ela está fixa em 320 × 140:
    // a chegada não a redimensiona, e quem diz o tamanho é o desenho, e não o
    // observador. Medido: com a barra escondida até a primeira contribuição,
    // o observador dizia a chegada sozinho, e o caso passava sem o desenho.
    const lugar = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const entregues = [];
      const instancia = new InstanciaDeMod("mod/lugar", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; },
        entregar(mensagem) { entregues.push(mensagem); },
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      instancia.api = 6;
      modsCarregados.set("mod/lugar", instancia);
      const dono = { id: "mod/lugar", instancia };
      const primeira = new InstanciaDeMod("mod/primeiro", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      primeira.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/primeiro", primeira);
      const donoPrimeiro = { id: "mod/primeiro", instancia: primeira };
      const abriu = contribuicoesDosMods.registrar(donoPrimeiro, primeira, {
        ponto: "status.barra", modo: "adicionar", conteudo: [{ forma: "texto", chave: "p", dentro: "o primeiro" }],
      }).handle;
      $("telemetria-mods").style.minHeight = "140px";
      $("telemetria-mods").style.width = "320px";
      desenhar(r);
      await quadro();
      await quadro();
      const { handle } = contribuicoesDosMods.registrar(dono, instancia, {
        ponto: "status.barra", modo: "adicionar", conteudo: [{ forma: "texto", chave: "t", dentro: "na barra" }],
      });
      desenhar(r);
      await quadro();
      desenhar(r);
      await quadro();
      const daBarra = () => entregues.filter((m) => m.nome === "lugar" && m.regiao === "status.barra");
      const aoChegar = daBarra().at(-1) ?? null;
      $("telemetria-mods").style.minHeight = "200px";
      await quadro();
      await quadro();
      const depois = daBarra().at(-1) ?? null;
      $("telemetria-mods").style.minHeight = "";
      $("telemetria-mods").style.width = "";
      contribuicoesDosMods.revogar(handle, dono);
      contribuicoesDosMods.revogar(abriu, donoPrimeiro);
      modsCarregados.delete("mod/lugar");
      modsCarregados.delete("mod/primeiro");
      desenhar(r);
      await quadro();
      return { aoChegar, depois, vezes: daBarra().length };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (lugar.erro) falhas.push(`lugar: ${lugar.erro}`);
    else {
      if (!lugar.aoChegar || lugar.aoChegar.altura < 140) {
        falhas.push(`lugar: o MOD que contribui na barra de baixo não soube o tamanho dela ao chegar: ${JSON.stringify(lugar.aoChegar)}`);
      }
      else if (!Array.isArray(lugar.aoChegar.regioes) || typeof lugar.aoChegar.onde !== "string") {
        falhas.push(`lugar: o lugar da região não diz onde e quais regiões: ${JSON.stringify(lugar.aoChegar)}`);
      }
      if (!lugar.depois || lugar.depois.altura < 200) {
        falhas.push(`lugar: a barra cresceu, e o MOD não soube do tamanho novo: ${JSON.stringify(lugar)}`);
      }
    }

    // ------------------------------------- a navegação, substituída
    //
    // `servidor.navegacao` substituído (rascunho §3, a regra aprovada em 09/10):
    // o MOD toma **a ordem e os grupos** de cada lista — salas e canais —, e a
    // linha de cada sala e de cada canal continua do produto, com ENTRAR, o
    // renomear e o apagar. Ninguém some: quem não está em grupo vai para
    // Outras salas / Outros canais. Uma substituição não vira entrada «DOS
    // MODS», e uma declaração com outra forma é recusada pelo nome.
    const navegacao = await page.evaluate(async () => {
      const r = window.testTable.snapshot;
      const quadro = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const textos = (id) => [...$(id).children].map((li) =>
        // O nome da sala mora no item (`.voice_room-titulo`) desde a fidelidade
        // ao protótipo da 2.0; o `.voice_room-nome` virou o lápis de renomear.
        (li.querySelector(".linha-rotulo, .voice_room-titulo, .voice_room-nome") ?? li).textContent.trim());
      const antes = { salas: $("lista-voice_rooms").innerHTML, canais: $("lista-linhas").innerHTML };
      // **O que é do produto em cada linha** (`regioes.servidor.navegacao.produto`;
      // a auditoria do v6, tabela 5): o ENTRAR NA SALA e a moderação de salas e
      // canais — renomear, apagar —, contados antes e com a substituição.
      const doProduto = () => ({
        entrar: $("lista-voice_rooms").querySelectorAll(".voice_room-entrar").length,
        botoesDasSalas: $("lista-voice_rooms").querySelectorAll("li.voice_room button").length,
        controlesDosCanais: $("lista-linhas").querySelectorAll(".linha-controles button").length,
      });
      const nativo = doProduto();
      const instancia = new InstanciaDeMod("mod/navegacao", "h", geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; }, entregar() {},
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/navegacao", instancia);
      let recusa = "";
      try {
        contribuicoesDosMods.registrar({ id: "mod/navegacao" }, instancia, {
          ponto: "servidor.navegacao", modo: "substituir", conteudo: [{ forma: "texto", dentro: "x" }],
        });
      } catch (erro) {
        recusa = erro.message;
      }
      const { handle } = contribuicoesDosMods.registrar({ id: "mod/navegacao" }, instancia, {
        ponto: "servidor.navegacao",
        modo: "substituir",
        conteudo: {
          salas: { grupos: [{ titulo: "MESA 1", ids: [1] }] },
          canais: { grupos: [{ titulo: "MESA 1", ids: [2, 2, 99] }, { titulo: "VAZIO", ids: [98] }] },
        },
      });
      // E um `canal.item` no canal agrupado: com a navegação substituída, ele
      // continua na linha do canal (`regioes.servidor.navegacao.pontos[0]`).
      const item = contribuicoesDosMods.registrar({ id: "mod/navegacao" }, instancia, {
        ponto: "canal.item", modo: "adicionar", alvo: "2",
        conteudo: [{ forma: "texto", chave: "i", dentro: "marca do canal agrupado" }],
      }).handle;
      desenhar(r);
      await quadro();
      const marcas = [...document.querySelectorAll("body *")]
        .filter((no) => no.children.length === 0 && no.textContent.trim() === "marca do canal agrupado");
      const com = {
        produto: doProduto(),
        itemNaLinha: marcas.length === 1 && Boolean(marcas[0].closest('#lista-linhas button[data-linha="2"]')),
        diag: frasesDeQuemPinta(quemPintaCadaPonto().find((l) => l.ponto === "servidor.navegacao")),
        salas: textos("lista-voice_rooms"),
        canais: textos("lista-linhas"),
        canaisNaTela: $("lista-linhas").querySelectorAll("button[data-linha]").length,
        entrar: $("lista-voice_rooms").querySelectorAll("li.voice_room").length,
        entradasDeMod: !$("lista-mods-navegacao").hidden,
      };
      contribuicoesDosMods.revogar(item, { id: "mod/navegacao", instancia });
      contribuicoesDosMods.revogar(handle, { id: "mod/navegacao", instancia });
      modsCarregados.delete("mod/navegacao");
      desenhar(r);
      await quadro();
      const depois = { salas: $("lista-voice_rooms").innerHTML, canais: $("lista-linhas").innerHTML };
      return { recusa, com, nativo, voltou: depois.salas === antes.salas && depois.canais === antes.canais, canais: r.channels.length };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (navegacao.erro) {
      falhas.push(`servidor.navegacao: ${navegacao.erro}`);
    } else {
      if (!navegacao.recusa.includes("servidor.navegacao")) {
        falhas.push(`servidor.navegacao: uma substituição com outra forma não foi recusada pelo nome (${navegacao.recusa || "aceita"})`);
      }
      const esperado = ["MESA 1", "combinados", "Outros canais", "geral"];
      if (JSON.stringify(navegacao.com.canais) !== JSON.stringify(esperado)) {
        falhas.push(`servidor.navegacao: os canais saíram ${JSON.stringify(navegacao.com.canais)}, e o esperado é ${JSON.stringify(esperado)}`);
      }
      if (JSON.stringify(navegacao.com.salas) !== JSON.stringify(["MESA 1", "Sala principal"])) {
        falhas.push(`servidor.navegacao: as salas saíram ${JSON.stringify(navegacao.com.salas)}`);
      }
      if (navegacao.com.canaisNaTela !== navegacao.canais) {
        falhas.push(`servidor.navegacao: ${navegacao.com.canaisNaTela} de ${navegacao.canais} canais na tela — alguém sumiu`);
      }
      if (navegacao.com.entrar !== 1) falhas.push("servidor.navegacao: a sala perdeu a linha do produto");
      if (navegacao.nativo.entrar < 1 || navegacao.nativo.botoesDasSalas <= navegacao.nativo.entrar || navegacao.nativo.controlesDosCanais < 1) {
        falhas.push(`servidor.navegacao: o retrato não tem ENTRAR e moderação para o caso medir: ${JSON.stringify(navegacao.nativo)}`);
      } else if (JSON.stringify(navegacao.com.produto) !== JSON.stringify(navegacao.nativo)) {
        falhas.push(`servidor.navegacao: com a substituição, o que é do produto nas linhas mudou: ${JSON.stringify(navegacao.nativo)} → ${JSON.stringify(navegacao.com.produto)}`);
      }
      if (!navegacao.com.itemNaLinha) falhas.push("servidor.navegacao: com a substituição, o canal.item não ficou na linha do canal");
      if (navegacao.com.entradasDeMod) falhas.push("servidor.navegacao: a substituição apareceu como entrada «DOS MODS»");
      if (!navegacao.voltou) falhas.push("servidor.navegacao: revogada, e as listas não voltaram ao que eram");
      // O 2 repetido, o 99 e o 98: três, somadas as duas listas.
      if (!navegacao.com.diag.some((f) => /cita 3 identificadores de quem não está aqui, ou repetido: ignorados$/.test(f))) {
        falhas.push(`servidor.navegacao: o DIAGNÓSTICO não conta os três identificadores ignorados — diz ${JSON.stringify(navegacao.com.diag)}`);
      }
    }

    // ------------------------------------------- o orçamento de cada ponto
    //
    // `perfil`, na tabela de pontos, diz com que orçamento a declaração é
    // montada; `montarContribuicao` montava tudo com o do cartão (64 nós), e o
    // `superficie` de `pessoa.detalhes` nunca valeu (achado da tarefa 5,
    // decidido pela orquestradora em 09/10). E o que passa do teto é dito ao
    // MOD com o perfil, o teto e o tamanho — e não só com a contagem.
    const orcamento = await page.evaluate(() => {
      const entregues = [];
      const instancia = new InstanciaDeMod("mod/orcamento", "h", geracaoDaSessao, {
        pedirEncerramento() {},
        async encerrou() { return true; },
        entregar(mensagem) { entregues.push(mensagem); },
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/orcamento", instancia);
      const montar = (ponto, alvo, linhas) => {
        const { handle } = contribuicoesDosMods.registrar({ id: "mod/orcamento" }, instancia, {
          ponto, modo: "adicionar", alvo,
          conteudo: Array.from({ length: linhas }, (_, i) => ({ forma: "texto", chave: `l${i}`, dentro: `linha ${i}` })),
        });
        const contribuicao = contribuicoesDosMods.porHandle.get(handle);
        const no = montarContribuicao(contribuicao, alvo);
        const linhasNaTela = no ? [...no.querySelectorAll("*")].filter((n) => /^linha \d+$/.test(n.textContent)).length : 0;
        contribuicoesDosMods.revogar(handle, { id: "mod/orcamento", instancia });
        return linhasNaTela;
      };
      const naRegiao = montar("operador.barra", "", 40);
      const avisoDaRegiao = entregues.splice(0).find((m) => m.nome === "contribuicao") ?? null;
      const nosDetalhes = montar("pessoa.detalhes", "12", 40);
      const avisoDosDetalhes = entregues.splice(0).find((m) => m.nome === "contribuicao") ?? null;
      modsCarregados.delete("mod/orcamento");
      return { naRegiao, avisoDaRegiao, nosDetalhes, avisoDosDetalhes };
    });
    // Uma linha de texto custa dois nós: 40 linhas são 80, e o cartão tem 64.
    // Montam 32, e as 8 que sobram são recusadas inteiras, com o texto junto.
    if (orcamento.naRegiao !== 32) {
      falhas.push(`orçamento: uma região montou ${orcamento.naRegiao} de 40 linhas, e o cartão (64 nós) monta 32`);
    }
    const aviso = orcamento.avisoDaRegiao;
    if (!aviso || aviso.motivo !== "orcamento" || aviso.perfil !== "cartao" || aviso.teto !== 64
      || aviso.tamanho !== 80 || aviso.recusados !== 8) {
      falhas.push("orçamento: o MOD não soube, com o perfil, o teto e o tamanho, que a declaração "
        + `passou do teto — recebeu ${JSON.stringify(aviso)}`);
    }
    if (orcamento.nosDetalhes !== 40 || orcamento.avisoDosDetalhes !== null) {
      falhas.push(`orçamento: pessoa.detalhes (perfil «superficie», 4096 nós) montou ${orcamento.nosDetalhes} `
        + `de 40 linhas, com o aviso ${JSON.stringify(orcamento.avisoDosDetalhes)}`);
    }

    // ------------------------------------------- o que a contribuição recusou
    //
    // (`nos-recusados`, D-api-8; o achado 5 da auditoria.) Uma forma que a API
    // não tem sumia calada numa contribuição, e o `classes` (que é de
    // superfície) era guardado e não pintava nada. Agora os dois contam, e o
    // evento `contribuicao` diz o que foi, na amostra.
    const recusadoNaContribuicao = await page.evaluate(() => {
      const entregues = [];
      const instancia = new InstanciaDeMod("mod/recusas", "h", geracaoDaSessao, {
        pedirEncerramento() {},
        async encerrou() { return true; },
        entregar(mensagem) { entregues.push(mensagem); },
      });
      instancia.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set("mod/recusas", instancia);
      // O `pessoa.detalhes` monta com o perfil «superficie», que não tem lista
      // de formas: é onde a forma desconhecida sumia (o cartão já a contava).
      const { handle } = contribuicoesDosMods.registrar({ id: "mod/recusas" }, instancia, {
        ponto: "pessoa.detalhes", modo: "adicionar", alvo: "12",
        classes: { destaque: { base: { cor: "#ff8800" } } },
        conteudo: [{ forma: "texto", chave: "ok", dentro: "fica" }, { forma: "estrela", chave: "x" }],
      });
      const no = montarContribuicao(contribuicoesDosMods.porHandle.get(handle), "12");
      const ficou = no ? [...no.querySelectorAll("*")].some((n) => n.textContent === "fica") : false;
      contribuicoesDosMods.revogar(handle, { id: "mod/recusas", instancia });
      modsCarregados.delete("mod/recusas");
      const aviso = entregues.find((m) => m.nome === "contribuicao") ?? null;
      return { ficou, recusados: aviso?.recusados ?? null, amostra: aviso?.amostra ?? null };
    });
    if (!recusadoNaContribuicao.ficou || recusadoNaContribuicao.recusados !== 2
      || JSON.stringify(recusadoNaContribuicao.amostra) !== JSON.stringify([
        { motivo: "forma-desconhecida", forma: "estrela", chave: "x" },
        { motivo: "classes-fora-da-superficie" },
      ])) {
      falhas.push(`o que a contribuição recusou: a forma desconhecida e o classes não foram ditos no evento, ou o que coube não ficou: ${JSON.stringify(recusadoNaContribuicao)}`);
    }

    // ------------------------------------------- as contagens saem com a sessão
    //
    // O aviso de região ausente mora na contribuição, que sai com a sessão: a
    // sessão seguinte avisa de novo, e um contador que não saísse junto
    // contaria por cima. A medida dos identificadores ignorados também sai.
    const contagens = await page.evaluate(() => {
      const antes = regioesAusentesAvisadas.size;
      encerrarOAmbienteDosMods();
      return { antes, regioes: regioesAusentesAvisadas.size, ignorados: identificadoresIgnorados.size };
    }).catch((erro) => ({ erro: erro.message.split("\n")[0] }));
    if (contagens.erro) {
      falhas.push(`contagens: ${contagens.erro}`);
    } else {
      if (contagens.antes === 0) falhas.push("contagens: a seção da região ausente não deixou contagem para a sessão tirar");
      if (contagens.regioes !== 0 || contagens.ignorados !== 0) {
        falhas.push(`contagens: a sessão acabou, e o DIAGNÓSTICO guardou ${JSON.stringify(contagens)}`);
      }
    }
  } finally {
    await browser.close();
    server.close();
  }
  if (falhas.length) {
    console.error(`regioes-do-produto: ${falhas.length} falha(s)`);
    for (const falha of falhas) console.error(`  ${falha}`);
    process.exit(1);
  }
  console.log(`regioes-do-produto: ok (${REGIOES.map((r) => r.ponto).join(", ")})`);
})().catch((erro) => {
  console.error(erro.message ?? erro);
  process.exit(1);
});
