// **A lista de pessoas reconciliada pelo id** (pendência 63, a parte (b); lote
// AX da F5).
//
// Cada pessoa manda um `PersonState` por segundo, e a janela respondia a cada
// retrato refazendo a lista inteira: todos os nós trocados a cada quadro. Na
// árvore de acessibilidade isso é a lista sumindo e voltando — medido no app
// pela F3 em 11/10, com 50 pessoas a lista inteira estava na árvore em 18 de 38
// consultas (`docs/evidencias/m3-custo-dos-mods/arvore-ax.py`). A sonda mede o
// sintoma no app de verdade; esta bancada prende a causa, no navegador, com o
// HTML, o CSS e o registro reais e só a ponte simulada.
//
// # O que ela mede, com 50 pessoas (20 numa sala, 30 fora das salas)
//
// 1. **Um `PersonState` mexe só na linha daquela pessoa**, pelo caminho do
//    evento (`RosterChanged` e o `atualizar()` do quadro): toda mutação da lista
//    cai dentro da linha dela, cada linha é o mesmo nó (`===`), a linha dela diz
//    o estado novo, e o foco de quem navega pela lista fica onde estava.
// 2. **O mesmo retrato não mexe em nada**: com o tique de 500 ms redesenhando
//    duas vezes, nenhuma mutação na lista — e o retrato desenhado é outro
//    objeto no fim, senão um tique parado passaria sem medir nada.
// 3. **Quem entra numa sala leva o próprio nó**: a linha é movida para o grupo
//    da sala, e não recriada; as outras ficam.
// 4. **Quem sai perde o nó, e quem chega ganha um**; as outras ficam.
// 5. **Os nós de MOD, ponto de montagem por ponto**, cada um numa página nova:
//    `pessoa.cartao` substituir com conteúdo, o mesmo sem conteúdo com o
//    cartão de uma região da API 3 (o caminho do PERFIS), os cartões da API 3
//    na linha nativa (nos três ramos: FORA DE SALA, as salas, o saguão),
//    `pessoa.cartao` adicionar, `pessoa.identidade` e `sala.acoes` (o
//    `pessoa.detalhes` mora na ficha da pessoa desde a 0.19). Um `PersonState` não tira nenhum nó de MOD do documento —
//    o observador vê os removidos —, cada um é o mesmo nó na mesma linha, e
//    nenhuma mutação cai fora da linha da pessoa. Um marcador tirado de um
//    ponto só reprova aqui.
// 6. **A coluna de salas**, que também lista quem está em cada sala e tem o
//    ENTRAR NA SALA: um `PersonState` mexe só na linha da pessoa nela, o
//    ENTRAR NA SALA de outra sala é o mesmo nó, e o mesmo retrato não mexe em
//    nada. Com 100 pessoas, a sonda viu o botão sair da árvore com a coluna
//    refeita a cada quadro.
// 7. **Ainda nela**: quem sai de uma sala tira só a linha dela, e o nome de
//    uma sala renomeada — botão com ouvinte próprio, que agora atravessa os
//    retratos — abre o RENOMEAR com o nome de agora, e não o do quadro em que
//    o botão nasceu.
// 8. **A ordem é a do retrato** — depois de um PersonState, de uma entrada,
//    de uma saída e de uma chegada, e depois de uma reordenação (a primeira da
//    sala vai para o fim), na lista e na coluna de salas —, e cada linha é o
//    mesmo nó. Com dois vizinhos trocando de lugar, quem tem o foco fica, e
//    o outro se move.
// 9. **A ficha da pessoa, aberta, continua aberta** através do tique (0.19).
// 10. **A coluna de canais** (pendência 64): o foco do teclado no botão do
//    segundo canal atravessa o tique — com o mesmo retrato, com outro canal
//    mudando de nome, e quando ele vira o aberto —, o botão é o mesmo nó e
//    continua no documento; um canal que entra ganha um nó, um que sai perde o
//    dele, os outros ficam; e o nó de MOD do `canal.item` não sai do documento.
// 11. **Um id repetido num grupo do MOD** de `servidor.navegacao` não duplica
//    a fileira da sala, com o ENTRAR NA SALA, nem a do canal.
//
// E o resto da pendência 63 (lote R63), numa seção própria no fim:
//
// 12. **O texto que não mudou não é reescrito**: o contador `#pessoas-conta`,
//    a telemetria do rodapé e o `#voz-estado` (região viva) atravessam o tique
//    com o retrato igual sem mutação nenhuma, com o mesmo nó de texto e com a
//    seleção; o que muda (o ATRASO, o UPTIME, a média, o contador, o «no ar»)
//    muda no mesmo nó, e a seleção num número vizinho fica.
// 13. **As regiões de MOD** (`#roster-mods`, `#telemetria-mods`, e o
//    `#compositor-mods`, pelo mesmo `aplicarARegiao`): sem MOD, o tique não
//    mexe nelas; com um MOD, o retrato igual não tira nem põe nó, o conteúdo e
//    o botão da ação são os mesmos nós, o foco fica no botão e a seleção no
//    texto do MOD; a ação que sai tira só o botão dela; o clique depois de
//    um retrato que muda o dado da ação (o canal aberto) age com o de agora;
//    e a mesma ação contribuída duas vezes guarda o foco no segundo botão.
// 14. **A conversa reconciliada pelo id da mensagem**: alguém que chega ao
//    servidor não muda nada nela; um retrato novo muda o avatar no lugar, e a
//    imagem aparece (o `style` pelo CSSOM, que a CSP aceita); uma mensagem
//    nova entra sem tirar nem mudar as outras, com a rolagem onde estava, ou
//    seguindo o fim; a que sai leva só o nó dela; o REMOVER e o link de
//    mensagens editadas são os mesmos nós e agem com o dado de agora; e os nós
//    de MOD da conversa não saem do documento. O foco no link de uma mensagem
//    e a seleção no corpo de outra atravessam tudo isso. E, com duas pendentes
//    sem resposta, a gravação da primeira não tira o foco do TENTAR DE NOVO da
//    segunda; com a hora voltando atrás, os dois divisores do mesmo dia ficam.
//    E a própria mensagem, gravada, fica no nó da pendente (lote ECO): o foco
//    no link, a seleção no corpo e o REMOVER atravessam a gravação, e o
//    REMOVER remove o id de agora; a de outra pessoa, sem chave, e a própria
//    relida do histórico ganham um nó cada, sem tomar o de ninguém. E a
//    própria que, gravada, vai para antes de uma mensagem que já estava na
//    tela (a pendente sem resposta) fica no lugar, com o foco e a seleção, e
//    quem se move é a outra.
//
// E o grupo FORA DO AR (lote FORA), numa seção própria no fim:
//
// 15. **As linhas do FORA DO AR têm a chave do membro** (`membro:<id>`), e não
//    casam pela posição. A lista vem do acessor `membros_fora_do_ar`, quando o
//    retrato anda a `fora_do_ar_revision`. Com `[A, B, C] → [B, C]` (o A se
//    conectou), os nós de B e de C são os mesmos e seguem no documento, nenhuma
//    mutação cai nas linhas que ficaram, o nó que sai é o do A, e a seleção no
//    nome do C é a mesma. Com `[A, C] → [A, B, C]`, os nós de A e de C ficam, o
//    do C continua dizendo o nome do C, e só o B ganha um nó. Com o retrato
//    igual, nenhuma mutação. E a chave é de um espaço só dela: com a Ana
//    conectada e o acessor ainda com a lista velha (a janela real entre o
//    retrato e a resposta), ela é uma `li.pessoa` e uma
//    `li.membro-fora-do-ar` ao mesmo tempo, com o mesmo id, e nenhuma leva o nó
//    da outra.
//
// Com o conserto revertido (a lista repovoada a cada retrato), o caso 1 conta
// mutações fora da linha e nós trocados em todas as outras; com a coluna de
// salas repovoada, o caso 6; com a de canais, o caso 10; com o `textContent`
// de volta, o caso 12; com a região de MOD repovoada, o caso 13; com a
// conversa repovoada, o caso 14; com as linhas do FORA DO AR sem a chave do
// membro, o caso 15.
//
// Rodar:  node apps/seele-app/bancada/linhas-pelo-id.cjs

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const PESSOAS = 50;
const NA_SALA = 20;

const apelido = (id) => `p-${String(id).padStart(3, "0")}`;
const pessoa = (id, extra = {}) => ({
  id,
  nickname: apelido(id),
  speaking: false,
  muted: false,
  total_isolation: false,
  signal: 92,
  sync_band: "Nominal",
  is_self: id === 1,
  ...extra,
});

/** O retrato com quem está em cada sala e quem está no servidor. */
function retratoCom({ sala1, sala2 = [], presentes }) {
  const sala = (id, name, people, nossa, channel) => ({
    id, name, limit: 64, password_required: false, occupied_by_us: nossa, channel, people, sync: null,
  });
  return retrato({
    voice_rooms: [
      sala(1, "Sala principal", sala1, true, 1),
      sala(2, "Sala dois", sala2, false, 2),
    ],
    presentes,
  });
}

const todas = Array.from({ length: PESSOAS }, (_, i) => pessoa(i + 1));
const BASE = retratoCom({ sala1: todas.slice(0, NA_SALA), presentes: todas });

/**
 * Uma página nova, com a ponte simulada, os ajudantes dos casos e a sessão
 * desenhada a partir de `r`. Os casos de MOD abrem uma cada: um ponto de
 * montagem por vez, sem o registro de um caso anterior.
 */
async function abrir(browser, url, r) {
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.addInitScript((table) => {
      window.testTable = table;
      const ouvintes = new Map();
      window.emitir = (payload) => {
        for (const fn of ouvintes.get("seele://event") ?? []) fn({ payload });
      };
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            // O que a página pediu, para o caso 14 conferir o link da conversa.
            window.chamadas?.push({ cmd, args });
            if (cmd === "snapshot") return JSON.parse(JSON.stringify(testTable.snapshot));
            // A conversa também é um objeto novo a cada pedido, como a ponte a manda.
            if (cmd === "messages" && Array.isArray(testTable.messages)) {
              return JSON.parse(JSON.stringify(testTable.messages));
            }
            return testTable[cmd] ?? null;
          },
        },
        event: {
          listen: async (nome, fn) => {
            if (!ouvintes.has(nome)) ouvintes.set(nome, []);
            ouvintes.get(nome).push(fn);
            return () => ouvintes.set(nome, ouvintes.get(nome).filter((f) => f !== fn));
          },
        },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };

      // Na moldura do Ramal (2.0.7, ea23f3ce) Pessoas é um modal: aberto, o
      // resto da sessão fica inerte; fechado, as linhas não têm caixa e não
      // recebem foco. Cada medida abre ou fecha Pessoas conforme o que mede.
      // Fora do Ramal a lista é um painel, e isto não faz nada.
      window.pessoasAbertas = (sim) => { if (typeof CASCA !== "undefined") CASCA.modaisDoServidor?.pessoas(sim); };

      // As linhas pelo apelido, que nesta bancada é único.
      window.linhasPorApelido = () => {
        const linhas = new Map();
        for (const li of document.querySelectorAll("#lista-roster li.pessoa")) {
          const nome = li.querySelector(".pessoa-nome")?.textContent ?? "";
          linhas.set(nome.replace(" (você)", ""), li);
        }
        return linhas;
      };
      // Toda mutação da lista, de agora até `parar()`.
      window.observarALista = () => {
        const registros = [];
        const observador = new MutationObserver((rs) => registros.push(...rs));
        observador.observe(document.getElementById("lista-roster"), {
          subtree: true, childList: true, attributes: true, characterData: true,
        });
        return () => {
          registros.push(...observador.takeRecords());
          observador.disconnect();
          return registros;
        };
      };
      // De quem é a linha em que uma mutação caiu, ou `null` fora de linha.
      window.donoDaMutacao = (registro) => {
        const alvo = registro.target.nodeType === Node.ELEMENT_NODE
          ? registro.target
          : registro.target.parentElement;
        const linha = alvo?.closest?.("li.pessoa");
        if (!linha) return null;
        return (linha.querySelector(".pessoa-nome")?.textContent ?? "?").replace(" (você)", "");
      };
      // Um MOD de pé com estas contribuições, pelo registro de verdade.
      window.registrarMod = (id, contribuicoes) => {
        if (typeof geracaoDaSessao !== "number" || geracaoDaSessao < 1) entrarNaGeracao(1);
        const instancia = new InstanciaDeMod(id, "hash", geracaoDaSessao, {
          entregar: async () => {},
          encerrar: async () => {},
        });
        instancia.estado = ESTADOS_DE_MOD.ativa;
        modsCarregados.set(id, instancia);
        for (const c of contribuicoes) contribuicoesDosMods.registrar({ id }, instancia, c);
        return instancia;
      };
      // A ordem das linhas que o retrato pede: FORA DE SALA, as salas com
      // gente, e quem está no servidor fora delas.
      window.ordemDoRetrato = (r) => {
        const sentados = new Set(r.voice_rooms.flatMap((s) => s.people.map((p) => p.id)));
        const eu = r.presentes.find((p) => p.is_self);
        return [
          ...(r.voice_rooms.some((s) => s.occupied_by_us) || !eu ? [] : [eu.nickname]),
          ...r.voice_rooms.flatMap((s) => s.people.map((p) => p.nickname)),
          ...r.presentes.filter((p) => !sentados.has(p.id) && !p.is_self).map((p) => p.nickname),
        ];
      };
      window.ordemNaTela = () => [...document.querySelectorAll("#lista-roster li.pessoa")]
        .map((li) => (li.querySelector(".pessoa-nome")?.textContent ?? "").replace(" (você)", ""));
      window.ordemNaColuna = () => [...document.querySelectorAll("#lista-voice_rooms .voice_room-pessoa-nome")]
        .map((n) => n.textContent);
      window.quadros = async (n) => {
        for (let i = 0; i < n; i += 1) await new Promise((ok) => requestAnimationFrame(() => ok()));
      };
      // Um retrato novo pelo caminho do evento, e espera até ele ser o desenhado.
      window.pelaPonte = async (retrato, chegou) => {
        testTable.snapshot = retrato;
        emitir("RosterChanged");
        for (let i = 0; i < 60 && !chegou(desenhado); i += 1) await quadros(1);
        await quadros(2);
        return chegou(desenhado);
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.goto(url);
    await page.evaluate((r) => {
      testTable.snapshot = r;
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(r);
    }, r);
    // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
    // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
    // trilha. Abre-se antes de ler; as afirmações são as mesmas.
    if (await page.locator('#tela-sessao[data-moldura="ramal"]').count()) await page.click(".trilha .ramal-trilha-pessoas");
    return { page, errors };
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium().launch({ headless: true });
  try {
    const { page, errors } = await abrir(browser, url, BASE);
    const contadas = await page.evaluate(() => linhasPorApelido().size);
    assert.equal(contadas, PESSOAS, `a lista desenhou ${contadas} linhas, e o retrato tem ${PESSOAS} pessoas`);

    // 1. Um PersonState de uma pessoa da sala, pelo caminho do evento.
    const caso1 = await page.evaluate(async ({ base, alvo, foco }) => {
      const antes = linhasPorApelido();
      // O foco de quem navega pela lista, no nome de outra pessoa.
      const botao = antes.get(foco).querySelector("button[data-ficha-pessoa]");
      botao?.focus();
      const focado = document.activeElement === botao;
      const parar = observarALista();
      const novo = structuredClone(base);
      const quem = novo.voice_rooms[0].people.find((p) => p.nickname === alvo);
      quem.speaking = true;
      quem.signal = 61;
      quem.sync_band = "Degraded";
      novo.presentes.find((p) => p.nickname === alvo).speaking = true;
      const chegou = await pelaPonte(novo, (d) =>
        d?.voice_rooms?.[0]?.people?.find((p) => p.nickname === alvo)?.speaking === true);
      const registros = parar();
      const depois = linhasPorApelido();
      const donos = registros.map(donoDaMutacao);
      return {
        chegou,
        focado,
        focoFicou: focado && document.activeElement === botao,
        mutacoes: registros.length,
        foraDaLinha: donos.filter((d) => d !== alvo).length,
        linhasDeOutros: [...new Set(donos.filter((d) => d !== null && d !== alvo))],
        trocadas: [...antes].filter(([nome, li]) => depois.get(nome) !== li).map(([nome]) => nome),
        estado: depois.get(alvo)?.querySelector(".pastilha")?.textContent ?? null,
        // O sinal saiu da linha (0.19); a faixa dele continua escrita nela.
        faixa: depois.get(alvo)?.dataset.faixa ?? null,
      };
    }, { base: BASE, alvo: apelido(7), foco: apelido(3) });
    assert.ok(caso1.chegou, "o PersonState não chegou à tela pelo caminho do evento");
    assert.ok(caso1.focado, "a bancada não conseguiu pôr o foco no nome de uma pessoa da lista");
    assert.ok(caso1.mutacoes > 0, "o PersonState não mudou nada na lista: a linha da pessoa ficou velha");
    assert.equal(
      caso1.foraDaLinha, 0,
      `um PersonState de ${apelido(7)} mexeu fora da linha dela: ${caso1.foraDaLinha} de ` +
        `${caso1.mutacoes} mutações, e ${caso1.trocadas.length} linhas trocaram de nó ` +
        `(outras linhas tocadas por dentro: ${caso1.linhasDeOutros.length}). ` +
        "A lista está sendo repovoada, e o leitor de tela a vê sumir e voltar",
    );
    assert.deepEqual(
      caso1.trocadas, [],
      `${caso1.trocadas.length} linhas trocaram de nó com um PersonState de uma pessoa só`,
    );
    assert.equal(caso1.estado, "Falando", `a linha de ${apelido(7)} não diz que ela fala`);
    assert.equal(caso1.faixa, "Degraded", `a linha de ${apelido(7)} não diz a faixa nova do sinal`);
    assert.ok(caso1.focoFicou, "o foco que estava no nome de outra pessoa saiu dele com o PersonState");

    // A ordem na tela é a do retrato.
    const ordem1 = await page.evaluate(() => ({ tela: ordemNaTela(), retrato: ordemDoRetrato(desenhado) }));
    assert.deepEqual(ordem1.tela, ordem1.retrato, "depois de um PersonState, a ordem da lista não é a do retrato");

    // 2. O mesmo retrato, de novo: o tique de 500 ms o redesenha, e nada muda.
    //    O retrato desenhado tem de ser outro objeto no fim: sem isso, um tique
    //    parado passaria aqui sem medir nada.
    const caso2 = await page.evaluate(async () => {
      const antes = desenhado;
      const parar = observarALista();
      await new Promise((ok) => setTimeout(ok, 1200));
      return { mutacoes: parar().length, redesenhou: desenhado !== antes && desenhado !== null };
    });
    assert.ok(caso2.redesenhou, "o tique não redesenhou em 1,2 s: o caso 2 não mediu nada");
    assert.equal(caso2.mutacoes, 0, `o mesmo retrato, redesenhado pelo tique, fez ${caso2.mutacoes} mutações na lista`);

    // 3. Alguém de fora das salas entra na sala dois: o nó vai junto.
    const caso3 = await page.evaluate(async ({ alvo }) => {
      // Pela sala, e não pelo título: com uma sala ocupada o grupo dela se
      // chama «Na chamada», e com duas leva o nome da sala (protótipo aprovado
      // da 2.0) — o mesmo grupo, com outro título.
      const grupos = () => new Map([...document.querySelectorAll("#lista-roster li.roster-grupo")]
        .map((g) => [g.dataset.sala ? `sala:${g.dataset.sala}` : g.querySelector(".roster-sala-nome")?.textContent, g]));
      const antes = linhasPorApelido();
      const gruposAntes = grupos();
      const novo = structuredClone(testTable.snapshot);
      const quem = novo.presentes.find((p) => p.nickname === alvo);
      novo.voice_rooms[1].people.push(quem);
      const chegou = await pelaPonte(novo, (d) => d?.voice_rooms?.[1]?.people?.length === 1);
      const depois = linhasPorApelido();
      const gruposDepois = grupos();
      const grupo = depois.get(alvo)?.closest("li.roster-grupo")?.querySelector(".roster-sala-nome")?.textContent;
      return {
        chegou,
        mesmoNo: antes.get(alvo) === depois.get(alvo),
        grupo,
        trocadas: [...antes].filter(([nome, li]) => nome !== alvo && depois.get(nome) !== li).length,
        gruposTrocados: [...gruposAntes].filter(([nome, g]) => gruposDepois.get(nome) !== g).map(([nome]) => nome),
        grupos: gruposDepois.size,
      };
    }, { alvo: apelido(40) });
    assert.ok(caso3.chegou, "a entrada na sala não chegou à tela");
    assert.equal(caso3.grupo, "Sala dois", `a linha de ${apelido(40)} não foi para o grupo da sala`);
    assert.ok(caso3.mesmoNo, `${apelido(40)} entrou numa sala e a linha dela foi recriada, e não movida`);
    assert.equal(caso3.trocadas, 0, `${caso3.trocadas} outras linhas trocaram de nó com uma entrada na sala`);
    const ordem3 = await page.evaluate(() => ({ tela: ordemNaTela(), retrato: ordemDoRetrato(desenhado) }));
    assert.deepEqual(ordem3.tela, ordem3.retrato, "depois de uma entrada na sala, a ordem da lista não é a do retrato");
    assert.equal(caso3.grupos, 3, `a lista ficou com ${caso3.grupos} grupos, e são três: as duas salas e fora delas`);
    assert.deepEqual(caso3.gruposTrocados, [], "um grupo que já existia trocou de nó quando uma sala ganhou alguém");

    // 4. Alguém sai do servidor, e alguém chega.
    const caso4 = await page.evaluate(async ({ sai, chega }) => {
      const antes = linhasPorApelido();
      const sem = structuredClone(testTable.snapshot);
      sem.presentes = sem.presentes.filter((p) => p.nickname !== sai);
      sem.voice_rooms[0].people = sem.voice_rooms[0].people.filter((p) => p.nickname !== sai);
      const saiu = await pelaPonte(sem, (d) => !d?.presentes?.some((p) => p.nickname === sai));
      const meio = linhasPorApelido();
      const com = structuredClone(sem);
      com.presentes.push({ ...com.presentes[1], id: 999, nickname: chega, is_self: false });
      const chegou = await pelaPonte(com, (d) => d?.presentes?.some((p) => p.nickname === chega));
      const depois = linhasPorApelido();
      return {
        saiu,
        chegou,
        foiEmbora: !antes.get(sai).isConnected && !meio.has(sai),
        nasceu: depois.has(chega),
        trocadas: [...antes].filter(([nome, li]) => nome !== sai && depois.get(nome) !== li).length,
      };
    }, { sai: apelido(12), chega: "recem-chegada" });
    assert.ok(caso4.saiu && caso4.chegou, "a saída ou a chegada não chegou à tela");
    assert.ok(caso4.foiEmbora, `${apelido(12)} saiu do servidor e a linha dela ficou`);
    assert.ok(caso4.nasceu, "quem chegou ao servidor não ganhou linha");
    assert.equal(caso4.trocadas, 0, `${caso4.trocadas} outras linhas trocaram de nó com uma saída e uma chegada`);
    const ordem4 = await page.evaluate(() => ({ tela: ordemNaTela(), retrato: ordemDoRetrato(desenhado) }));
    assert.deepEqual(ordem4.tela, ordem4.retrato, "depois de uma entrada na sala, uma saída e uma chegada, a ordem da lista não é a do retrato");

    // 8. A ordem muda: a primeira da sala principal vai para o fim. A lista e a
    //    coluna de salas ficam na ordem do retrato, e cada linha é o mesmo nó.
    //    Só a que mudou de lugar se move: um nó inserido no grupo da sala e um
    //    na coluna, e o foco no nome de quem está no meio fica (M1 da revisão:
    //    mandar uma linha para trás movia todas as do meio, e o foco caía).
    const caso8 = await page.evaluate(async ({ meio }) => {
      const antes = linhasPorApelido();
      const botao = antes.get(meio)?.querySelector("button[data-ficha-pessoa]");
      botao?.focus();
      const focado = Boolean(botao) && document.activeElement === botao;
      const ulDaSala = antes.get(meio)?.closest("ul.roster-pessoas");
      const ulDaColuna = [...document.querySelectorAll("#lista-voice_rooms li.voice_room-pessoa")]
        .find((li) => li.querySelector(".voice_room-pessoa-nome")?.textContent === meio)?.closest("ul");
      const registros = [];
      const observador = new MutationObserver((rs) => registros.push(...rs));
      for (const ul of [ulDaSala, ulDaColuna]) if (ul) observador.observe(ul, { childList: true });
      const novo = structuredClone(testTable.snapshot);
      const sala = novo.voice_rooms[0].people;
      sala.push(sala.shift());
      const ultimo = sala[sala.length - 1].nickname;
      const chegou = await pelaPonte(novo, (d) => d?.voice_rooms?.[0]?.people?.at(-1)?.nickname === ultimo);
      registros.push(...observador.takeRecords());
      observador.disconnect();
      const inseridos = (ul) => registros.filter((r) => r.target === ul).reduce((n, r) => n + r.addedNodes.length, 0);
      const depois = linhasPorApelido();
      return {
        chegou,
        focado,
        focoFicou: focado && document.activeElement === botao,
        inseridosNaSala: inseridos(ulDaSala),
        inseridosNaColuna: inseridos(ulDaColuna),
        naSala: sala.length,
        tela: ordemNaTela(),
        retrato: ordemDoRetrato(desenhado),
        coluna: ordemNaColuna(),
        colunaDoRetrato: desenhado.voice_rooms.flatMap((s) => s.people.map((p) => p.nickname)),
        trocadas: [...antes].filter(([nome, li]) => depois.get(nome) !== li).length,
      };
    }, { meio: apelido(10) });
    assert.ok(caso8.chegou, "a ordem nova não chegou à tela");
    assert.ok(caso8.focado, `a bancada não conseguiu pôr o foco no nome de ${apelido(10)}`);
    assert.equal(
      caso8.inseridosNaSala, 1,
      `a primeira de ${caso8.naSala} pessoas foi para o fim e ${caso8.inseridosNaSala} linhas foram tiradas e ` +
        "postas de novo no grupo da sala: só a que mudou de lugar se move",
    );
    assert.equal(caso8.inseridosNaColuna, 1, `na coluna de salas, ${caso8.inseridosNaColuna} linhas foram tiradas e postas de novo`);
    assert.ok(caso8.focoFicou, `o foco no nome de ${apelido(10)} caiu com a reordenação`);
    assert.deepEqual(caso8.tela, caso8.retrato, "depois de uma reordenação, a ordem da lista não é a do retrato");
    assert.deepEqual(caso8.coluna, caso8.colunaDoRetrato, "depois de uma reordenação, a ordem da coluna de salas não é a do retrato");
    assert.equal(caso8.trocadas, 0, `${caso8.trocadas} linhas trocaram de nó com uma reordenação`);

    //    E dois vizinhos trocam de lugar, com o foco no nome do que vem para a
    //    frente (lote ECO, rodada 1, M1). Numa troca, qualquer um dos dois pode
    //    ser o que se move, e o que se move perde o foco: fica o que tem o
    //    foco, e o outro se move. Antes do conserto, o que se movia era este.
    const caso8b = await page.evaluate(async () => {
      const novo = structuredClone(testTable.snapshot);
      const sala = novo.voice_rooms[0].people;
      const [tras, frente] = [sala[4].nickname, sala[5].nickname];
      [sala[4], sala[5]] = [sala[5], sala[4]];
      const antes = linhasPorApelido();
      const botao = antes.get(frente)?.querySelector("button[data-ficha-pessoa]");
      botao?.focus();
      const focado = Boolean(botao) && document.activeElement === botao;
      const ul = antes.get(frente)?.closest("ul.roster-pessoas");
      const registros = [];
      const observador = new MutationObserver((rs) => registros.push(...rs));
      if (ul) observador.observe(ul, { childList: true });
      const chegou = await pelaPonte(novo, (d) => d?.voice_rooms?.[0]?.people?.[4]?.nickname === frente);
      registros.push(...observador.takeRecords());
      observador.disconnect();
      const movidos = registros.filter((r) => r.target === ul).flatMap((r) => [...r.addedNodes])
        .map((li) => (li.querySelector(".pessoa-nome")?.textContent ?? "?").replace(" (você)", ""));
      const depois = linhasPorApelido();
      return {
        chegou,
        focado,
        frente,
        tras,
        focoFicou: focado && botao.isConnected && document.activeElement === botao,
        focoEm: document.activeElement?.className || document.activeElement?.tagName,
        movidos,
        tela: ordemNaTela(),
        retrato: ordemDoRetrato(desenhado),
        trocadas: [...antes].filter(([nome, li]) => depois.get(nome) !== li).length,
      };
    });
    assert.ok(caso8b.chegou, "caso 8: a troca de dois vizinhos não chegou à tela");
    assert.ok(caso8b.focado, `caso 8: a bancada não conseguiu pôr o foco no nome de ${caso8b.frente}`);
    assert.ok(
      caso8b.focoFicou,
      `${caso8b.frente} e ${caso8b.tras} trocaram de lugar e o foco no nome de ${caso8b.frente} caiu (está em ` +
        `${caso8b.focoEm}): moveu-se ${JSON.stringify(caso8b.movidos)}, e quem tem o foco fica`,
    );
    assert.deepEqual(caso8b.movidos, [caso8b.tras], `dois vizinhos trocaram de lugar e se moveram ${JSON.stringify(caso8b.movidos)}`);
    assert.deepEqual(caso8b.tela, caso8b.retrato, "depois de dois vizinhos trocarem, a ordem da lista não é a do retrato");
    assert.equal(caso8b.trocadas, 0, `${caso8b.trocadas} linhas trocaram de nó com dois vizinhos trocando de lugar`);

    // 6. A coluna de salas, que também lista quem está em cada sala e tem o
    //    ENTRAR NA SALA: um PersonState mexe só na linha da pessoa nela, o
    //    botão é o mesmo nó, e o mesmo retrato não mexe em nada.
    const caso6 = await page.evaluate(async ({ alvo }) => {
      const coluna = document.getElementById("lista-voice_rooms");
      // O nome acessível do ramal agora começa como a linha que se lê e
      // inclui o verbo «Conectar» e o limite. Procurar a segunda sala mesmo.
      const entrar = () => coluna.querySelector('button.voice_room-entrar[data-voice_room="2"][data-dentro="nao"]');
      const linhaNaSala = (nome) => [...coluna.querySelectorAll("li.voice_room-pessoa")]
        .find((li) => li.querySelector(".voice_room-pessoa-nome")?.textContent === nome) ?? null;
      const botao = entrar();
      const linha = linhaNaSala(alvo);
      const registros = [];
      const observador = new MutationObserver((rs) => registros.push(...rs));
      observador.observe(coluna, { subtree: true, childList: true, attributes: true, characterData: true });
      const novo = structuredClone(testTable.snapshot);
      novo.voice_rooms[0].people.find((p) => p.nickname === alvo).speaking = true;
      const chegou = await pelaPonte(novo, (d) =>
        d?.voice_rooms?.[0]?.people?.find((p) => p.nickname === alvo)?.speaking === true);
      registros.push(...observador.takeRecords());
      const doEvento = registros.length;
      const fora = registros.filter((r) => {
        const no = r.target.nodeType === Node.ELEMENT_NODE ? r.target : r.target.parentElement;
        return no?.closest?.("li.voice_room-pessoa") !== linha;
      }).length;
      registros.length = 0;
      await new Promise((ok) => setTimeout(ok, 1200));
      registros.push(...observador.takeRecords());
      observador.disconnect();
      return {
        chegou,
        achou: Boolean(botao && linha),
        nomeAcessivel: botao?.getAttribute("aria-label"),
        doEvento,
        fora,
        doTique: registros.length,
        mesmoBotao: botao !== null && entrar() === botao,
        mesmaLinha: linha !== null && linhaNaSala(alvo) === linha,
        marca: linhaNaSala(alvo)?.querySelector(".voice_room-pessoa-marca")?.textContent ?? null,
      };
    }, { alvo: apelido(9) });
    assert.ok(caso6.chegou, "o PersonState não chegou à coluna de salas");
    assert.ok(caso6.achou, "a coluna de salas não tem o ENTRAR NA SALA da sala dois, ou a linha da pessoa");
    assert.match(caso6.nomeAcessivel, /^Sala dois, (?:Vazia|1 pessoa|\d+ pessoas), Conectar\. Limite de 64 pessoas$/);
    assert.ok(caso6.doEvento > 0, "o PersonState não mudou nada na coluna de salas");
    assert.equal(
      caso6.fora, 0,
      `um PersonState de ${apelido(9)} mexeu fora da linha dela na coluna de salas: ${caso6.fora} de ` +
        `${caso6.doEvento} mutações. O ENTRAR NA SALA sai da árvore de acessibilidade a cada quadro`,
    );
    assert.ok(caso6.mesmoBotao, "o ENTRAR NA SALA trocou de nó com um PersonState de outra pessoa");
    assert.ok(caso6.mesmaLinha, `a linha de ${apelido(9)} na coluna de salas trocou de nó`);
    assert.equal(caso6.marca, "fala", `a linha de ${apelido(9)} na coluna de salas não diz que ela fala`);
    assert.equal(caso6.doTique, 0, `o mesmo retrato, redesenhado pelo tique, fez ${caso6.doTique} mutações na coluna de salas`);

    // 7. Ainda na coluna de salas: quem sai de uma sala tira só a linha dela, e
    //    o nome de uma sala renomeada, que é botão com ouvinte próprio e
    //    atravessa os retratos, abre o RENOMEAR com o nome de agora.
    const caso7 = await page.evaluate(async ({ sai, nomeNovo }) => {
      const coluna = document.getElementById("lista-voice_rooms");
      const linhasNaColuna = () => new Map([...coluna.querySelectorAll("li.voice_room-pessoa")]
        .map((li) => [li.querySelector(".voice_room-pessoa-nome")?.textContent, li]));
      const antes = linhasNaColuna();
      const novo = structuredClone(testTable.snapshot);
      novo.voice_rooms[0].people = novo.voice_rooms[0].people.filter((p) => p.nickname !== sai);
      novo.voice_rooms[1].name = nomeNovo;
      const chegou = await pelaPonte(novo, (d) => d?.voice_rooms?.[1]?.name === nomeNovo);
      const depois = linhasNaColuna();
      // O renomear é o lápis da sala (protótipo aprovado da 2.0), com o nome
      // no rótulo acessível.
      const botao = [...coluna.querySelectorAll("button.voice_room-nome")].find((b) => b.getAttribute("aria-label") === `Renomear ${nomeNovo}`);
      botao?.click();
      await quadros(2);
      const valor = document.getElementById("nomear-valor")?.value ?? null;
      document.getElementById("nomear-cancelar")?.click();
      return {
        chegou,
        saiu: antes.has(sai) && !depois.has(sai),
        trocadas: [...antes].filter(([nome, li]) => nome !== sai && depois.get(nome) !== li).length,
        achouBotao: Boolean(botao),
        valor,
      };
    }, { sai: apelido(15), nomeNovo: "Sala dois, renomeada" });
    assert.ok(caso7.chegou, "a saída da sala e o nome novo não chegaram à coluna de salas");
    assert.ok(caso7.saiu, `${apelido(15)} saiu da sala e a linha dela ficou na coluna de salas`);
    assert.equal(caso7.trocadas, 0, `${caso7.trocadas} outras linhas da coluna de salas trocaram de nó com uma saída`);
    assert.ok(caso7.achouBotao, "o nome da sala renomeada não está na coluna de salas como botão");
    assert.equal(
      caso7.valor, "Sala dois, renomeada",
      `o RENOMEAR abriu com ${JSON.stringify(caso7.valor)}: o botão atravessou os retratos e ` +
        "ficou com o nome do quadro em que nasceu",
    );

    assert.deepEqual(errors, []);
    await page.close();

    // 5. Os nós de MOD, um ponto de montagem por vez, cada um numa página
    //    nova. Um PersonState de uma pessoa não tira nenhum nó de MOD do
    //    documento — nem por um instante: o observador vê os nós removidos —,
    //    cada nó é o mesmo, na mesma linha (ou no mesmo grupo), e nenhuma
    //    mutação cai fora da linha da pessoa. Quem usa está fora das salas, para
    //    os três ramos de `desenharPessoas` (FORA DE SALA, as salas, o saguão)
    //    montarem linhas, e as duas salas têm gente, para o `sala.acoes`.
    const RETRATO_MOD = (() => {
      const r = retratoCom({ sala1: todas.slice(1, NA_SALA), sala2: todas.slice(NA_SALA, NA_SALA + 5), presentes: todas });
      r.voice_rooms[0].occupied_by_us = false;
      return r;
    })();
    const PONTOS = [
      { tipo: "substituir", nome: "pessoa.cartao substituir, com conteúdo", seletor: '.contribuicao-de-mod[data-ponto="pessoa.cartao"]' },
      { tipo: "adicionar", nome: "pessoa.cartao adicionar", seletor: '.contribuicao-de-mod[data-ponto="pessoa.cartao"]' },
      { tipo: "identidade", nome: "pessoa.identidade", seletor: '.contribuicao-de-mod[data-ponto="pessoa.identidade"]' },
      // `pessoa.detalhes` saiu da lista na 0.19: ele mora na ficha da pessoa,
      // que só existe aberta (`regioes-do-produto.cjs` mede o lugar dele).
      { tipo: "sala", nome: "sala.acoes", seletor: '.contribuicao-de-mod[data-ponto="sala.acoes"]', grupos: true },
      // M2 da revisão: numa linha apresentada por MOD, quem começa a falar muda
      // a classe do detalhe nativo do «⋯» (`pessoa` → `pessoa falando`), e ele
      // não pode ser refeito — com a identidade do MOD dentro, ela sairia do
      // documento.
      {
        tipo: "identidade-apresentada", nome: "pessoa.identidade numa linha apresentada, com a pessoa começando a falar",
        seletor: '.contribuicao-de-mod[data-ponto="pessoa.identidade"]', campo: "speaking", estado: "Falando",
      },
    ];
    const caso5 = [];
    for (const ponto of PONTOS) {
      const aberta = await abrir(browser, url, RETRATO_MOD);
      const r = await aberta.page.evaluate(async ({ tipo, seletor, grupos, alvo, campo }) => {
        const conteudo = (texto) => [{ forma: "texto", chave: "c", dentro: texto }];
        const porPessoa = (ponto, modo) => testTable.snapshot.presentes.map((p) => ({
          ponto, modo, alvo: String(p.id), prioridade: 0,
          conteudo: conteudo(`${ponto} de ${p.nickname}`),
        }));
        if (tipo === "substituir") registrarMod("bancada/substituir", porPessoa("pessoa.cartao", "substituir"));
        if (tipo === "adicionar") registrarMod("bancada/adicionar", porPessoa("pessoa.cartao", "adicionar"));
        if (tipo === "identidade") registrarMod("bancada/identidade", porPessoa("pessoa.identidade", "adicionar"));
        if (tipo === "identidade-apresentada") {
          registrarMod("bancada/identidade-apresentada", [
            ...porPessoa("pessoa.cartao", "substituir"),
            ...porPessoa("pessoa.identidade", "adicionar"),
          ]);
        }
        if (tipo === "detalhes") {
          registrarMod("bancada/detalhes", [
            ...porPessoa("pessoa.cartao", "substituir"),
            ...porPessoa("pessoa.detalhes", "adicionar"),
          ]);
        }
        if (tipo === "sala") {
          registrarMod("bancada/sala", testTable.snapshot.voice_rooms.map((s) => ({
            ponto: "sala.acoes", modo: "adicionar", alvo: String(s.id), prioridade: 0, conteudo: conteudo(`ações de ${s.name}`),
          })));
        }
        await quadros(3);
        desenhar(testTable.snapshot);

        const lista = document.getElementById("lista-roster");
        const dono = (no) => grupos
          ? no.closest("li.roster-grupo")?.querySelector(".roster-sala-nome")?.textContent ?? null
          : (no.closest("li.pessoa")?.querySelector(".pessoa-nome")?.textContent ?? "").replace(" (você)", "") || null;
        const nos = [...lista.querySelectorAll(seletor)];
        const donos = new Map(nos.map((no) => [no, dono(no)]));
        const esperados = grupos
          ? testTable.snapshot.voice_rooms.filter((s) => s.people.length > 0).length
          : lista.querySelectorAll("li.pessoa").length;

        // O «⋯» do produto, quando a linha é apresentada por um MOD (0.19: um
        // botão que abre a ficha, e não mais um `<details>`).
        const detalheDe = () => linhasPorApelido().get(alvo)?.querySelector(":scope > button[data-ficha-pessoa]") ?? null;
        const detalhe = detalheDe();
        const parar = observarALista();
        const novo = structuredClone(testTable.snapshot);
        novo.voice_rooms[0].people.find((p) => p.nickname === alvo)[campo] = true;
        novo.presentes.find((p) => p.nickname === alvo)[campo] = true;
        const chegou = await pelaPonte(novo, (d) =>
          d?.voice_rooms?.[0]?.people?.find((p) => p.nickname === alvo)?.[campo] === true);
        const registros = parar();
        const removidos = registros.flatMap((reg) => [...reg.removedNodes]);
        const depois = new Set(lista.querySelectorAll(seletor));
        const linhaDoAlvo = linhasPorApelido().get(alvo);
        return {
          chegou,
          detalheTrocado: detalhe !== null && detalheDe() !== detalhe,
          nos: nos.length,
          esperados,
          foraDaLinha: registros.map(donoDaMutacao).filter((d) => d !== alvo).length,
          mutacoes: registros.length,
          trocados: nos.filter((no) => !depois.has(no) || !no.isConnected || dono(no) !== donos.get(no)).length,
          saiuDoDocumento: nos.filter((no) => removidos.some((m) => m === no || m.contains?.(no))).length,
          estado: linhaDoAlvo?.querySelector(".pastilha")?.textContent ?? null,
        };
      }, {
        tipo: ponto.tipo, seletor: ponto.seletor, grupos: Boolean(ponto.grupos), alvo: apelido(5),
        campo: ponto.campo ?? "muted",
      });
      assert.deepEqual(aberta.errors, [], `${ponto.nome}: erros na página`);
      await aberta.page.close();
      assert.ok(r.chegou, `${ponto.nome}: o PersonState não chegou à tela`);
      assert.ok(r.nos > 0 && r.nos === r.esperados, `${ponto.nome}: ${r.nos} nós de MOD na lista, e eram ${r.esperados}`);
      assert.equal(
        r.saiuDoDocumento, 0,
        `${ponto.nome}: ${r.saiuDoDocumento} de ${r.nos} nós de MOD saíram do documento com um PersonState de ` +
          `${apelido(5)}: ou o marcador deste ponto não está na linha montada, ou um nó do produto com ` +
          "o nó de MOD dentro foi refeito",
      );
      assert.equal(r.foraDaLinha, 0, `${ponto.nome}: ${r.foraDaLinha} de ${r.mutacoes} mutações fora da linha de ${apelido(5)}`);
      assert.equal(r.trocados, 0, `${ponto.nome}: ${r.trocados} nós de MOD trocaram de nó, de lugar, ou saíram da lista`);
      assert.equal(r.estado, ponto.estado ?? "Microfone desligado", `${ponto.nome}: a linha de ${apelido(5)} não diz o estado novo`);
      assert.ok(!r.detalheTrocado, `${ponto.nome}: o detalhe nativo do «⋯» de ${apelido(5)} foi refeito`);
      caso5.push(`${ponto.nome} (${r.nos})`);
    }

    // 9. **A ficha que a pessoa abre continua aberta** através do tique (0.19:
    //    a linha não expande mais; o «⋯» de uma linha apresentada por MOD e o
    //    alvo de uma linha nativa abrem a ficha da pessoa). Aberta, ela
    //    atravessa o tique com o foco no volume e o volume ao alcance; a linha
    //    não muda com o tique; e o alvo da linha nativa, focado, segue focado.
    const pagina9 = await abrir(browser, url, BASE);
    const caso9 = await pagina9.page.evaluate(async ({ apresentada, nativa }) => {
      registrarMod("bancada/apresenta", [{
        ponto: "pessoa.cartao", modo: "substituir", alvo: String(testTable.snapshot.presentes
          .find((p) => p.nickname === apresentada).id), prioridade: 0,
        conteudo: [{ forma: "texto", chave: "c", dentro: `cartão de ${apresentada}` }],
      }]);
      await quadros(3);
      desenhar(testTable.snapshot);
      const tique = () => new Promise((ok) => setTimeout(ok, 1200));
      const linhaDe = (nome) => linhasPorApelido().get(nome);

      // O «⋯» da linha apresentada abre a ficha.
      const linha = linhaDe(apresentada);
      const mais = linha.querySelector(":scope > button[data-ficha-pessoa]");
      mais.click();
      const ficha = document.getElementById("ficha-pessoa");
      const abriu = !ficha.hidden;
      let parar = observarALista();
      const antes = desenhado;
      await tique();
      const noTique = parar().filter((r) => donoDaMutacao(r) === apresentada).length;
      const redesenhou = desenhado !== antes;
      const maisFicou = linhaDe(apresentada)?.querySelector(":scope > button[data-ficha-pessoa]") === mais && !ficha.hidden;
      // O volume, na ficha, ao alcance do teclado através de outro tique.
      const volume = ficha.querySelector("input.volume");
      volume?.focus();
      await tique();
      const volumeAlcancavel = Boolean(volume) && volume.isConnected && document.activeElement === volume
        && volume.checkVisibility() && !ficha.hidden;
      fecharFichaDaPessoa();

      // O alvo de uma linha nativa, focado, atravessa o tique.
      // As linhas estão no modal de Pessoas, que tem de estar aberto.
      pessoasAbertas(true);
      const alvo = linhaDe(nativa).querySelector(":scope > button[data-ficha-pessoa]");
      alvo.focus();
      parar = observarALista();
      await tique();
      const noTiqueNativa = parar().filter((r) => donoDaMutacao(r) === nativa).length;
      const nativaFicou = alvo.isConnected && document.activeElement === alvo;
      const semExpandir = !linhaDe(nativa).querySelector("details");
      return { abriu, redesenhou, noTique, maisFicou, volumeAlcancavel, noTiqueNativa, nativaFicou, semExpandir };
    }, { apresentada: apelido(3), nativa: apelido(4) });
    assert.deepEqual(pagina9.errors, [], "caso 9: erros na página");
    await pagina9.page.close();
    assert.ok(caso9.abriu, "o «⋯» não abriu a ficha da pessoa");
    assert.ok(caso9.redesenhou, "caso 9: o tique não redesenhou, e o caso não mediu nada");
    assert.ok(caso9.maisFicou, `a ficha de ${apelido(3)}, aberta pela pessoa, fechou no tique com o mesmo retrato`);
    assert.equal(caso9.noTique, 0, `o tique com o mesmo retrato fez ${caso9.noTique} mutações na linha de ${apelido(3)}`);
    assert.ok(caso9.volumeAlcancavel, "o volume da ficha não ficou ao alcance do teclado através de um tique");
    assert.equal(caso9.noTiqueNativa, 0, `o tique fez ${caso9.noTiqueNativa} mutações na linha de ${apelido(4)}`);
    assert.ok(caso9.nativaFicou, `o foco no alvo da linha de ${apelido(4)} caiu no tique`);
    assert.ok(caso9.semExpandir, `a linha de ${apelido(4)} ainda expande`);

    // 10. A coluna de canais (pendência 64). O foco do teclado no botão do
    //     segundo canal atravessa o tique de 500 ms — com o mesmo retrato, com
    //     um retrato em que outro canal muda de nome, e quando ele mesmo vira o
    //     aberto —; um canal que entra ganha um nó, um que sai perde o dele, e
    //     os outros ficam com o mesmo. Com a coluna repovoada a cada retrato, o
    //     botão saía do documento e o foco caía no `<body>`, em até meio
    //     segundo e com a sessão parada.
    //
    //     Pelo tique, e não pelo evento: é o tique que redesenha a sessão
    //     parada, e é nele que quem navega pelo teclado perdia o lugar.
    const CANAIS = [
      { id: 1, name: "geral", open: true },
      { id: 2, name: "combinados", open: false },
      { id: 3, name: "avisos", open: false },
      { id: 4, name: "musica", open: false },
    ];
    const comCanais = { ...BASE, channels: CANAIS };
    const pagina10 = await abrir(browser, url, comCanais);
    // Mede a coluna de canais: Pessoas fechado, senão a sessão fica inerte atrás dele.
    await pagina10.page.evaluate(() => pessoasAbertas(false));
    const caso10 = await pagina10.page.evaluate(async ({ focado, renomeado, nomeNovo, sai, chega }) => {
      const coluna = document.getElementById("lista-linhas");
      const tique = () => new Promise((ok) => setTimeout(ok, 1200));
      const botoes = () => new Map([...coluna.querySelectorAll("button[data-linha]")].map((b) => [b.dataset.linha, b]));
      const fileiras = () => new Map([...botoes()].map(([id, b]) => [id, b.closest("li")]));
      const observar = () => {
        const registros = [];
        const observador = new MutationObserver((rs) => registros.push(...rs));
        observador.observe(coluna, { subtree: true, childList: true, attributes: true, characterData: true });
        return () => {
          registros.push(...observador.takeRecords());
          observador.disconnect();
          return registros;
        };
      };
      // O canal da fileira em que uma mutação caiu, ou `null` fora de fileira.
      const donoDaMutacao = (registro) => {
        const no = registro.target.nodeType === Node.ELEMENT_NODE ? registro.target : registro.target.parentElement;
        return no?.closest?.("li")?.querySelector("button[data-linha]")?.dataset.linha ?? null;
      };
      const trocadas = (antes, depois, fora = null) =>
        [...antes].filter(([id, no]) => id !== fora && depois.get(id) !== no).map(([id]) => id);
      const ondeEstaOFoco = () => {
        const ativo = document.activeElement;
        return ativo?.dataset?.linha ? `canal ${ativo.dataset.linha}` : (ativo?.tagName ?? "nada");
      };
      const id = String(focado);

      // a) O mesmo retrato, redesenhado pelo tique.
      const botao = botoes().get(id);
      botao?.focus();
      const antesA = botoes();
      const fileirasA = fileiras();
      const focadoA = Boolean(botao) && document.activeElement === botao;
      let parar = observar();
      let retrato = desenhado;
      await tique();
      const mesmo = {
        focado: focadoA,
        redesenhou: desenhado !== retrato && desenhado !== null,
        mesmoNo: botoes().get(id) === botao,
        noDocumento: Boolean(botao?.isConnected),
        focoFicou: document.activeElement === botao,
        foco: ondeEstaOFoco(),
        mutacoes: parar().length,
        trocados: trocadas(antesA, botoes()),
        fileirasTrocadas: trocadas(fileirasA, fileiras()),
      };

      // b) Outro canal muda de nome, pelo tique. O foco vai de novo ao botão
      //    do segundo canal que está na tela, para este passo medir sozinho.
      const botaoB = botoes().get(id);
      botaoB?.focus();
      const focadoB = Boolean(botaoB) && document.activeElement === botaoB;
      const antesB = botoes();
      const fileirasB = fileiras();
      parar = observar();
      retrato = desenhado;
      const comNome = structuredClone(testTable.snapshot);
      comNome.channels.find((c) => c.id === renomeado).name = nomeNovo;
      testTable.snapshot = comNome;
      await tique();
      const registrosB = parar();
      const outro = {
        focado: focadoB,
        redesenhou: desenhado !== retrato && desenhado?.channels?.find((c) => c.id === renomeado)?.name === nomeNovo,
        mesmoNo: botoes().get(id) === botaoB,
        noDocumento: Boolean(botaoB?.isConnected),
        focoFicou: document.activeElement === botaoB,
        foco: ondeEstaOFoco(),
        mutacoes: registrosB.length,
        foraDaFileira: registrosB.map(donoDaMutacao).filter((d) => d !== String(renomeado)).length,
        trocados: trocadas(antesB, botoes()),
        fileirasTrocadas: trocadas(fileirasB, fileiras()),
        rotulo: botoes().get(String(renomeado))?.querySelector(".linha-rotulo")?.textContent ?? null,
        renomearDiz: coluna.querySelector(`button[data-renomear-linha="${renomeado}"]`)?.getAttribute("aria-label") ?? null,
      };

      // c) Um canal sai e outro entra, pelo tique.
      const botaoC = botoes().get(id);
      botaoC?.focus();
      const antesC = botoes();
      const fileirasC = fileiras();
      const mudado = structuredClone(testTable.snapshot);
      mudado.channels = mudado.channels.filter((c) => c.id !== sai);
      mudado.channels.push({ id: chega, name: "recem-criado", open: false });
      testTable.snapshot = mudado;
      await tique();
      const depoisC = botoes();
      const fileirasDepoisC = fileiras();
      const fileiraQueEntrou = fileirasDepoisC.get(String(chega));
      const entraESai = {
        chegou: desenhado?.channels?.some((c) => c.id === chega) && !desenhado?.channels?.some((c) => c.id === sai),
        saiu: !depoisC.has(String(sai)) && !fileirasC.get(String(sai))?.isConnected,
        nasceu: Boolean(fileiraQueEntrou) && ![...fileirasC.values()].includes(fileiraQueEntrou)
          && ![...antesC.values()].includes(depoisC.get(String(chega))),
        trocados: trocadas(antesC, depoisC, String(sai)),
        fileirasTrocadas: trocadas(fileirasC, fileirasDepoisC, String(sai)),
        focoFicou: Boolean(botaoC) && document.activeElement === botaoC,
        ordem: [...depoisC.keys()],
        ordemDoRetrato: (desenhado?.channels ?? []).map((c) => String(c.id)),
      };

      // d) O RENOMEAR do canal renomeado, que atravessou os retratos, abre
      //    com o nome de agora, e não com o do quadro em que o botão nasceu.
      coluna.querySelector(`button[data-renomear-linha="${renomeado}"]`)?.click();
      await quadros(2);
      const valor = document.getElementById("nomear-valor")?.value ?? null;
      document.getElementById("nomear-cancelar")?.click();

      // e) O canal com o foco vira o aberto: é o Enter de quem navega pelo
      //    teclado (o `alternarCanal` pede o retrato, e ele vem com o canal
      //    aberto). A classe passa de `linha` a `linha aberto`, e o botão só
      //    continua o mesmo nó porque o feitio é a primeira classe
      //    (`mesmoFeitio`): uma variante posta antes da base o refaria, e o
      //    foco cairia no `<body>` (I1 da revisão do lote C64).
      const botaoE = botoes().get(id);
      botaoE?.focus();
      const focadoE = Boolean(botaoE) && document.activeElement === botaoE;
      const primeiroE = botoes().get("1");
      retrato = desenhado;
      const abrindo = structuredClone(testTable.snapshot);
      for (const canal of abrindo.channels) canal.open = canal.id === focado;
      testTable.snapshot = abrindo;
      await tique();
      const abriu = {
        focado: focadoE,
        redesenhou: desenhado !== retrato && desenhado?.channels?.find((c) => c.id === focado)?.open === true
          && desenhado?.channels?.find((c) => c.id === 1)?.open === false,
        mesmoNo: Boolean(botaoE) && botoes().get(id) === botaoE,
        noDocumento: Boolean(botaoE?.isConnected),
        focoFicou: Boolean(botaoE) && document.activeElement === botaoE,
        foco: ondeEstaOFoco(),
        classe: botaoE?.className ?? null,
        atual: botaoE?.getAttribute("aria-current") ?? null,
        primeiroMesmoNo: Boolean(primeiroE) && botoes().get("1") === primeiroE,
        primeiroClasse: primeiroE?.className ?? null,
        primeiroAtual: primeiroE?.getAttribute("aria-current") ?? null,
      };
      return { mesmo, outro, entraESai, valor, abriu };
    }, { focado: 2, renomeado: 4, nomeNovo: "musica ao vivo", sai: 3, chega: 5 });
    assert.deepEqual(pagina10.errors, [], "caso 10: erros na página");
    await pagina10.page.close();
    const { mesmo, outro, entraESai } = caso10;
    assert.ok(mesmo.focado, "a bancada não conseguiu pôr o foco no botão do segundo canal");
    assert.ok(mesmo.redesenhou, "caso 10: o tique não redesenhou em 1,2 s, e o caso não mediu nada");
    assert.ok(
      mesmo.mesmoNo && mesmo.noDocumento && mesmo.focoFicou,
      `o mesmo retrato, redesenhado pelo tique, tirou o foco do segundo canal: o botão ${mesmo.mesmoNo ? "é" : "não é"} ` +
        `o mesmo nó, ${mesmo.noDocumento ? "está" : "saiu"} do documento, e o foco está em ${mesmo.foco}. ` +
        "Quem navega a coluna de canais pelo teclado perde o lugar a cada meio segundo",
    );
    assert.deepEqual(mesmo.trocados, [], `o mesmo retrato trocou o botão dos canais ${mesmo.trocados.join(", ")}`);
    assert.deepEqual(mesmo.fileirasTrocadas, [], `o mesmo retrato trocou a fileira dos canais ${mesmo.fileirasTrocadas.join(", ")}`);
    assert.equal(mesmo.mutacoes, 0, `o mesmo retrato, redesenhado pelo tique, fez ${mesmo.mutacoes} mutações na coluna de canais`);
    assert.ok(outro.focado, "a bancada não conseguiu pôr o foco de novo no botão do segundo canal");
    assert.ok(outro.redesenhou, "caso 10: o nome novo do quarto canal não chegou à tela pelo tique");
    assert.ok(
      outro.mesmoNo && outro.noDocumento && outro.focoFicou,
      `o quarto canal mudou de nome e o foco saiu do segundo: o botão ${outro.mesmoNo ? "é" : "não é"} o mesmo nó, ` +
        `${outro.noDocumento ? "está" : "saiu"} do documento, e o foco está em ${outro.foco}`,
    );
    assert.deepEqual(outro.trocados, [], `um canal mudou de nome e o botão dos canais ${outro.trocados.join(", ")} trocou de nó`);
    assert.deepEqual(outro.fileirasTrocadas, [], `um canal mudou de nome e a fileira dos canais ${outro.fileirasTrocadas.join(", ")} trocou de nó`);
    assert.ok(outro.mutacoes > 0, "o nome novo não mudou nada na coluna: a fileira do canal ficou velha");
    assert.equal(
      outro.foraDaFileira, 0,
      `o quarto canal mudou de nome e ${outro.foraDaFileira} de ${outro.mutacoes} mutações caíram fora da fileira dele`,
    );
    assert.equal(outro.rotulo, "musica ao vivo", `a fileira do canal renomeado diz ${JSON.stringify(outro.rotulo)}`);
    assert.equal(
      outro.renomearDiz, "renomear o canal musica ao vivo",
      `o lápis do canal renomeado diz ${JSON.stringify(outro.renomearDiz)} ao leitor de tela`,
    );
    assert.ok(entraESai.chegou, "caso 10: a saída e a entrada de um canal não chegaram à tela pelo tique");
    assert.ok(entraESai.saiu, "o terceiro canal saiu do retrato e a fileira dele ficou no documento");
    assert.ok(entraESai.nasceu, "o canal que entrou não ganhou uma fileira nova: herdou o nó de outro canal");
    assert.deepEqual(
      entraESai.trocados, [],
      `um canal saiu e outro entrou, e o botão dos canais ${entraESai.trocados.join(", ")} trocou de nó`,
    );
    assert.deepEqual(
      entraESai.fileirasTrocadas, [],
      `um canal saiu e outro entrou, e a fileira dos canais ${entraESai.fileirasTrocadas.join(", ")} trocou de nó`,
    );
    assert.ok(entraESai.focoFicou, "um canal saiu e outro entrou, e o foco saiu do segundo canal");
    assert.deepEqual(entraESai.ordem, entraESai.ordemDoRetrato, "a ordem da coluna de canais não é a do retrato");
    assert.equal(
      caso10.valor, "musica ao vivo",
      `o RENOMEAR do canal renomeado abriu com ${JSON.stringify(caso10.valor)}, e não com o nome de agora`,
    );
    const { abriu } = caso10;
    assert.ok(abriu.focado, "caso 10 (e): a bancada não conseguiu pôr o foco no botão do segundo canal");
    assert.ok(abriu.redesenhou, "caso 10 (e): o retrato com o segundo canal aberto não chegou à tela pelo tique");
    assert.ok(
      abriu.mesmoNo && abriu.noDocumento && abriu.focoFicou,
      `o segundo canal, com o foco, virou o aberto e o foco saiu dele: o botão ${abriu.mesmoNo ? "é" : "não é"} o ` +
        `mesmo nó, ${abriu.noDocumento ? "está" : "saiu"} do documento, e o foco está em ${abriu.foco}. ` +
        "Quem abre um canal pelo teclado perde o lugar",
    );
    assert.equal(abriu.classe, "linha aberto", `o canal aberto tem a classe ${JSON.stringify(abriu.classe)}`);
    assert.equal(abriu.atual, "true", `o canal aberto tem aria-current ${JSON.stringify(abriu.atual)}`);
    assert.ok(abriu.primeiroMesmoNo, "o primeiro canal deixou de ser o aberto e o botão dele trocou de nó");
    assert.equal(abriu.primeiroClasse, "linha", `o canal que deixou de ser o aberto tem a classe ${JSON.stringify(abriu.primeiroClasse)}`);
    assert.equal(abriu.primeiroAtual, null, `o canal que deixou de ser o aberto ainda tem aria-current ${JSON.stringify(abriu.primeiroAtual)}`);

    // 10, o ponto de MOD da fileira: o `canal.item`, dentro do botão do canal.
    //     Um retrato em que outro canal muda de nome não tira nenhum nó de MOD
    //     do documento, e cada um fica no botão do canal dele.
    const pagina10m = await abrir(browser, url, comCanais);
    // Mede a coluna de canais: Pessoas fechado, senão a sessão fica inerte atrás dele.
    await pagina10m.page.evaluate(() => pessoasAbertas(false));
    const caso10m = await pagina10m.page.evaluate(async ({ renomeado, nomeNovo }) => {
      registrarMod("bancada/canal", testTable.snapshot.channels.map((c) => ({
        ponto: "canal.item", modo: "adicionar", alvo: String(c.id), prioridade: 0,
        conteudo: [{ forma: "texto", chave: "c", dentro: `selo de ${c.name}` }],
      })));
      await quadros(3);
      desenhar(testTable.snapshot);
      const coluna = document.getElementById("lista-linhas");
      const seletor = '.contribuicao-de-mod[data-ponto="canal.item"]';
      const dono = (no) => no.closest("button[data-linha]")?.dataset.linha ?? null;
      const nos = [...coluna.querySelectorAll(seletor)];
      const donos = new Map(nos.map((no) => [no, dono(no)]));
      const registros = [];
      const observador = new MutationObserver((rs) => registros.push(...rs));
      observador.observe(coluna, { subtree: true, childList: true, attributes: true, characterData: true });
      const novo = structuredClone(testTable.snapshot);
      novo.channels.find((c) => c.id === renomeado).name = nomeNovo;
      testTable.snapshot = novo;
      await new Promise((ok) => setTimeout(ok, 1200));
      registros.push(...observador.takeRecords());
      observador.disconnect();
      const removidos = registros.flatMap((r) => [...r.removedNodes]);
      return {
        redesenhou: desenhado?.channels?.find((c) => c.id === renomeado)?.name === nomeNovo,
        nos: nos.length,
        esperados: testTable.snapshot.channels.length,
        doCanalCerto: nos.filter((no) => donos.get(no) === no.dataset.destino).length,
        saiuDoDocumento: nos.filter((no) => removidos.some((m) => m === no || m.contains?.(no))).length,
        trocados: nos.filter((no) => !no.isConnected || dono(no) !== donos.get(no)).length,
      };
    }, { renomeado: 4, nomeNovo: "musica ao vivo" });
    assert.deepEqual(pagina10m.errors, [], "caso 10, canal.item: erros na página");
    await pagina10m.page.close();
    assert.ok(caso10m.redesenhou, "caso 10, canal.item: o nome novo não chegou à tela pelo tique");
    assert.ok(
      caso10m.nos > 0 && caso10m.nos === caso10m.esperados && caso10m.doCanalCerto === caso10m.nos,
      `caso 10, canal.item: ${caso10m.nos} nós de MOD na coluna (${caso10m.doCanalCerto} no botão do canal deles), ` +
        `e eram ${caso10m.esperados}`,
    );
    assert.equal(
      caso10m.saiuDoDocumento, 0,
      `canal.item: ${caso10m.saiuDoDocumento} de ${caso10m.nos} nós de MOD saíram do documento com um canal ` +
        "mudando de nome: ou o marcador deste ponto não está na fileira montada, ou o botão com o nó de MOD dentro foi refeito",
    );
    assert.equal(caso10m.trocados, 0, `canal.item: ${caso10m.trocados} nós de MOD trocaram de canal ou saíram da coluna`);

    // 11. Um id repetido num grupo do MOD de `servidor.navegacao` não duplica a
    //     fileira, nem na coluna de salas nem na de canais. O `emGrupos` punha a
    //     mesma fileira duas vezes no vetor; o `repovoar` a punha uma vez só, e
    //     a reconciliação faz da segunda um nó a mais — a sala, com o ENTRAR
    //     NA SALA, duas vezes (regressão do lote AX, consertada no lote C64).
    //     Dois retratos e um tique: a duplicata só nasce quando já há nó velho.
    const pagina11 = await abrir(browser, url, BASE);
    const caso11 = await pagina11.page.evaluate(async () => {
      registrarMod("bancada/navegacao", [{
        ponto: "servidor.navegacao", modo: "substituir", prioridade: 0,
        conteudo: {
          salas: { grupos: [{ titulo: "MESA", ids: [1, 1] }] },
          canais: { grupos: [{ titulo: "MESA", ids: [2, 2] }] },
        },
      }]);
      await quadros(3);
      desenhar(testTable.snapshot);
      desenhar(testTable.snapshot);
      const salas = document.getElementById("lista-voice_rooms");
      const canais = document.getElementById("lista-linhas");
      const entrar = () => salas.querySelector('button[data-voice_room="1"]');
      const contar = () => ({
        salas: salas.querySelectorAll("li.voice_room").length,
        entrar: salas.querySelectorAll("button[data-voice_room]").length,
        canais: canais.querySelectorAll("button[data-linha]").length,
      });
      const titulos = (lista) => [...lista.querySelectorAll("li.canais-grupo")].map((g) => g.textContent);
      const antes = entrar();
      const nosRetratos = contar();
      const retrato = desenhado;
      await new Promise((ok) => setTimeout(ok, 1200));
      return {
        redesenhou: desenhado !== retrato && desenhado !== null,
        nosRetratos,
        noTique: contar(),
        salasNoRetrato: testTable.snapshot.voice_rooms.length,
        canaisNoRetrato: testTable.snapshot.channels.length,
        mesmoEntrar: antes !== null && entrar() === antes,
        gruposDasSalas: titulos(salas),
        gruposDosCanais: titulos(canais),
      };
    });
    assert.deepEqual(pagina11.errors, [], "caso 11: erros na página");
    await pagina11.page.close();
    assert.ok(caso11.redesenhou, "caso 11: o tique não redesenhou em 1,2 s, e o caso não mediu nada");
    assert.ok(
      caso11.gruposDasSalas.includes("MESA") && caso11.gruposDosCanais.includes("MESA"),
      `caso 11: o arranjo do MOD não chegou às colunas (salas ${JSON.stringify(caso11.gruposDasSalas)}, ` +
        `canais ${JSON.stringify(caso11.gruposDosCanais)}), e o caso não mediu nada`,
    );
    for (const [quando, conta] of [["depois de dois retratos", caso11.nosRetratos], ["depois do tique", caso11.noTique]]) {
      assert.ok(
        conta.salas === caso11.salasNoRetrato && conta.entrar === caso11.salasNoRetrato,
        `um id de sala repetido no arranjo do MOD duplicou a fileira da sala: ${quando}, ${conta.salas} li.voice_room ` +
          `e ${conta.entrar} ENTRAR para ${caso11.salasNoRetrato} salas`,
      );
      assert.equal(
        conta.canais, caso11.canaisNoRetrato,
        `um id de canal repetido no arranjo do MOD duplicou a fileira do canal: ${quando}, ${conta.canais} botões ` +
          `para ${caso11.canaisNoRetrato} canais`,
      );
    }
    assert.ok(caso11.mesmoEntrar, "caso 11: o ENTRAR da sala 1 trocou de nó com o tique");

    // ------------------------------------------------------------------------
    // O resto da pendência 63 (lote R63 da F5): o que o tique de 500 ms ainda
    // refazia sem mudança nenhuma. Medido em 16/10, no Chromium e no WebKit
    // da bancada: o contador, a telemetria e o `#voz-estado` trocavam o nó de
    // texto em todo tique, mesmo com o texto igual; as regiões de MOD tiravam
    // e punham o conteúdo e trocavam o botão da ação; e a conversa era refeita
    // inteira a cada mensagem nova, a cada pessoa que chegava e a cada retrato
    // que mudava. Com isso iam o foco, a seleção e o nó do leitor de tela.
    // Todos pelo tique, como no caso 10: é ele que redesenha a sessão parada.
    // ------------------------------------------------------------------------

    // 12. O texto que não mudou não é reescrito: o contador `#pessoas-conta`,
    //     a telemetria do rodapé e o `#voz-estado`, que é região viva. Com o
    //     retrato igual, nenhuma mutação neles (fora o relógio do UPTIME, que
    //     anda a cada segundo, e o `#telemetria-mods`, que é do caso 13), o nó
    //     de texto é o mesmo e a seleção fica. Quando o texto muda, ele muda
    //     no mesmo nó, e um número que não mudou não perde a seleção.
    const pagina12 = await abrir(browser, url, BASE);
    const caso12 = await pagina12.page.evaluate(async () => {
      const tique = () => new Promise((ok) => setTimeout(ok, 1200));
      const $id = (id) => document.getElementById(id);
      const conta = $id("pessoas-conta");
      const voz = $id("voz-estado");
      const rodape = document.querySelector("footer.telemetria");
      const uptime = $id("tel-uptime");
      const modsDoRodape = $id("telemetria-mods");
      const observar = (el) => {
        const registros = [];
        const observador = new MutationObserver((rs) => registros.push(...rs));
        observador.observe(el, { subtree: true, childList: true, attributes: true, characterData: true });
        return () => {
          registros.push(...observador.takeRecords());
          observador.disconnect();
          return registros;
        };
      };
      // O rodapé sem o relógio, que anda sozinho, e sem a região de MOD.
      const doRodape = (registros) => registros.filter((r) =>
        r.target !== uptime && r.target.parentNode !== uptime && !modsDoRodape.contains(r.target));
      const descrever = (registros) => registros.map((r) => {
        const alvo = r.target.nodeType === Node.TEXT_NODE ? r.target.parentElement : r.target;
        return `${r.type}${r.attributeName ? `:${r.attributeName}` : ""}@${alvo?.id || alvo?.className || alvo?.tagName}`;
      });
      const selecionar = (no) => {
        const faixa = document.createRange();
        faixa.selectNodeContents(no);
        getSelection().removeAllRanges();
        getSelection().addRange(faixa);
        return getSelection().toString();
      };
      const texto = (id) => $id(id).firstChild;
      const nosDeTexto = () => ({
        conta: conta.firstChild, voz: voz.firstChild, jitter: texto("tel-jit"), sinal: texto("tel-sinal-valor"),
      });

      // a) O mesmo retrato: o contador selecionado, e as três regiões observadas.
      const nosA = nosDeTexto();
      const selA = selecionar(conta);
      const pararConta = observar(conta);
      const pararVoz = observar(voz);
      const pararRodape = observar(rodape);
      let antes = desenhado;
      const uptimeAntes = texto("tel-uptime");
      const relogioAntes = uptime.textContent;
      // O relógio adiantado cinco segundos: em 1,2 s ele pode não virar de
      // segundo entre o desenho de antes e o de depois, e o caso não pode
      // depender da fase do tique.
      comecoDaSessao -= 5000;
      await tique();
      const nosDepoisA = nosDeTexto();
      const igual = {
        redesenhou: desenhado !== antes && desenhado !== null,
        selecao: [selA, getSelection().toString()],
        trocados: Object.keys(nosA).filter((nome) => nosA[nome] === null || !nosA[nome].isConnected
          || nosDepoisA[nome] !== nosA[nome]),
        conta: descrever(pararConta()),
        voz: descrever(pararVoz()),
        rodape: descrever(doRodape(pararRodape())),
        // O relógio muda, e muda no mesmo nó.
        relogio: [relogioAntes, uptime.textContent],
        relogioMesmoNo: texto("tel-uptime") === uptimeAntes && uptimeAntes.isConnected,
      };

      // b) A telemetria muda: o ATRASO anda, o JITTER não. A seleção no JITTER
      //    fica, e o ATRASO muda no mesmo nó.
      const jitter = texto("tel-jit");
      const atraso = texto("tel-rtt");
      const selB = selecionar($id("tel-jit"));
      antes = desenhado;
      const comAtraso = structuredClone(testTable.snapshot);
      comAtraso.telemetry.rtt_ms = 77;
      testTable.snapshot = comAtraso;
      await tique();
      const telemetria = {
        redesenhou: desenhado !== antes && desenhado?.telemetry?.rtt_ms === 77,
        selecao: [selB, getSelection().toString()],
        jitterMesmoNo: texto("tel-jit") === jitter && jitter.isConnected,
        atrasoMesmoNo: texto("tel-rtt") === atraso && atraso.isConnected,
        atraso: $id("tel-rtt").textContent,
      };

      // c) O `#voz-estado`, selecionado, com o retrato igual; e depois quem usa
      //    começa a falar: o texto muda, no mesmo nó, e só ele muda.
      const vozTexto = voz.firstChild;
      const selC = selecionar(voz);
      let pararVozC = observar(voz);
      antes = desenhado;
      await tique();
      const vozIgual = {
        redesenhou: desenhado !== antes && desenhado !== null,
        selecao: [selC, getSelection().toString()],
        mutacoes: descrever(pararVozC()),
        mesmoNo: voz.firstChild === vozTexto && vozTexto.isConnected,
      };
      pararVozC = observar(voz);
      antes = desenhado;
      const falando = structuredClone(testTable.snapshot);
      falando.speaking = true;
      testTable.snapshot = falando;
      await tique();
      const registrosVoz = pararVozC();
      const vozMuda = {
        redesenhou: desenhado !== antes && desenhado?.speaking === true,
        texto: voz.textContent,
        mesmoNo: voz.firstChild === vozTexto && vozTexto.isConnected,
        deNo: registrosVoz.filter((r) => r.type === "childList").length,
        deTexto: registrosVoz.filter((r) => r.type === "characterData").length,
      };

      // d) A média da sala chega, e fica: do travessão (não medido) ao número,
      //    no mesmo nó; e o retrato seguinte, igual, não muda nada na célula.
      const sinalTexto = texto("tel-sinal-valor");
      antes = desenhado;
      const comMedia = structuredClone(testTable.snapshot);
      comMedia.voice_rooms[0].sync = { ratio: 88, band: "Nominal" };
      testTable.snapshot = comMedia;
      await tique();
      const pararCelula = observar($id("tel-sinal"));
      const antesD = desenhado;
      await tique();
      const media = {
        redesenhou: antesD !== antes && desenhado !== antesD && desenhado?.voice_rooms?.[0]?.sync?.ratio === 88,
        valor: $id("tel-sinal-valor").textContent,
        ausente: $id("tel-sinal-valor").classList.contains("ausente"),
        title: $id("tel-sinal-valor").getAttribute("title"),
        mesmoNo: texto("tel-sinal-valor") === sinalTexto && sinalTexto.isConnected,
        mutacoes: descrever(pararCelula()),
      };

      // e) Alguém chega ao servidor: o contador muda, no mesmo nó.
      const contaTexto = conta.firstChild;
      antes = desenhado;
      const comMais = structuredClone(testTable.snapshot);
      comMais.presentes.push({ ...comMais.presentes[1], id: 900, nickname: "recem-chegada-12", is_self: false });
      testTable.snapshot = comMais;
      await tique();
      const contador = {
        redesenhou: desenhado !== antes && desenhado?.presentes?.length === comMais.presentes.length,
        texto: conta.textContent,
        mesmoNo: conta.firstChild === contaTexto && contaTexto.isConnected,
      };
      getSelection().removeAllRanges();
      return { igual, telemetria, vozIgual, vozMuda, media, contador };
    });
    assert.deepEqual(pagina12.errors, [], "caso 12: erros na página");
    await pagina12.page.close();
    {
      const { igual, telemetria, vozIgual, vozMuda, media, contador } = caso12;
      assert.ok(igual.redesenhou, "caso 12 (a): o tique não redesenhou em 1,2 s, e o caso não mediu nada");
      assert.equal(
        igual.selecao[1], igual.selecao[0],
        `o mesmo retrato, redesenhado pelo tique, desfez a seleção no contador: ${JSON.stringify(igual.selecao[0])} ` +
          `→ ${JSON.stringify(igual.selecao[1])}. O nó de texto é trocado mesmo com o texto igual`,
      );
      assert.deepEqual(igual.trocados, [], `o mesmo retrato trocou o nó de texto de: ${igual.trocados.join(", ")}`);
      assert.deepEqual(igual.conta, [], `o mesmo retrato fez mutações no contador: ${igual.conta.join(", ")}`);
      assert.deepEqual(
        igual.voz, [],
        `o mesmo retrato fez mutações no #voz-estado, que é região viva (role="status"): ${igual.voz.join(", ")}`,
      );
      assert.deepEqual(
        igual.rodape, [],
        `o mesmo retrato fez mutações na telemetria, fora o relógio: ${igual.rodape.join(", ")}`,
      );
      assert.notEqual(igual.relogio[1], igual.relogio[0], "caso 12 (a): o UPTIME não andou em 1,2 s");
      assert.ok(igual.relogioMesmoNo, "o UPTIME andou e trocou de nó de texto: o número muda, o nó fica");
      assert.ok(telemetria.redesenhou, "caso 12 (b): o ATRASO novo não chegou à tela pelo tique");
      assert.equal(telemetria.atraso, "77ms", `o ATRASO diz ${JSON.stringify(telemetria.atraso)}`);
      assert.equal(
        telemetria.selecao[1], telemetria.selecao[0],
        `o ATRASO mudou e a seleção no JITTER, que não mudou, foi de ${JSON.stringify(telemetria.selecao[0])} ` +
          `a ${JSON.stringify(telemetria.selecao[1])}`,
      );
      assert.ok(telemetria.jitterMesmoNo, "o ATRASO mudou e o JITTER, que não mudou, trocou de nó de texto");
      assert.ok(telemetria.atrasoMesmoNo, "o ATRASO mudou trocando o nó de texto: o número muda, o nó fica");
      assert.ok(vozIgual.redesenhou, "caso 12 (c): o tique não redesenhou em 1,2 s");
      assert.equal(
        vozIgual.selecao[1], vozIgual.selecao[0],
        `o mesmo retrato desfez a seleção no #voz-estado: ${JSON.stringify(vozIgual.selecao[0])} → ` +
          `${JSON.stringify(vozIgual.selecao[1])}`,
      );
      assert.deepEqual(vozIgual.mutacoes, [], `o mesmo retrato mexeu no #voz-estado: ${vozIgual.mutacoes.join(", ")}`);
      assert.ok(vozIgual.mesmoNo, "o mesmo retrato trocou o nó de texto do #voz-estado");
      assert.ok(vozMuda.redesenhou, "caso 12 (c): o retrato com quem usa falando não chegou à tela pelo tique");
      assert.ok(vozMuda.texto.endsWith(" · falando"), `o #voz-estado diz ${JSON.stringify(vozMuda.texto)}, e quem usa está falando`);
      assert.ok(
        vozMuda.mesmoNo && vozMuda.deNo === 0,
        `o #voz-estado mudou trocando o nó de texto (${vozMuda.deNo} mutações de nó)`,
      );
      assert.ok(vozMuda.deTexto > 0, "o #voz-estado mudou sem mutação de texto: a bancada não mediu o que pensa");
      assert.ok(media.redesenhou, "caso 12 (d): a média da sala não chegou à tela, ou o tique não a redesenhou");
      assert.equal(media.valor, "88", `a média da sala diz ${JSON.stringify(media.valor)}`);
      assert.ok(!media.ausente && media.title === null, "a média medida ainda está marcada como não medida");
      assert.ok(media.mesmoNo, "a média passou do travessão ao número trocando o nó de texto");
      assert.deepEqual(media.mutacoes, [], `a mesma média, redesenhada pelo tique, mexeu na célula: ${media.mutacoes.join(", ")}`);
      assert.ok(contador.redesenhou, "caso 12 (e): quem chegou não chegou à tela pelo tique");
      // «Membros 51», como no protótipo aprovado da 2.0: quantas pessoas estão no
      // servidor (quantas estão em salas, cada grupo de sala diz).
      assert.equal(contador.texto, `${PESSOAS + 1}`, `o contador diz ${JSON.stringify(contador.texto)}`);
      assert.ok(contador.mesmoNo, "o contador mudou trocando o nó de texto");
    }

    // 13. As regiões de MOD (`#roster-mods`, `pessoas.lista`, e
    //     `#telemetria-mods`, `status.barra`; o caminho é o `aplicarARegiao`).
    //     Sem MOD, o tique não mexe nelas (nem no `hidden`). Com um MOD que
    //     contribui um texto e uma ação em cada uma: com o retrato igual,
    //     nenhum nó sai nem entra, o conteúdo do MOD é o mesmo nó, o botão da
    //     ação é o mesmo nó com o foco nele, e a seleção no texto do MOD fica.
    //     O clique na ação depois do tique chega ao MOD certo. Uma ação que sai
    //     tira só o botão dela: a do outro MOD, com o foco, fica (a ação tem
    //     chave; casada pela posição, o botão de quem saiu viraria o do outro).
    //     E o clique depois de um retrato que muda o dado da ação age com o
    //     dado de agora: na região `compositor`, o mesmo caminho, o canal
    //     aberto muda e o mesmo botão, com o foco, manda o canal novo.
    const pagina13 = await abrir(browser, url, BASE);
    const caso13 = await pagina13.page.evaluate(async () => {
      const tique = () => new Promise((ok) => setTimeout(ok, 1200));
      const $id = (id) => document.getElementById(id);
      const observar = (...els) => {
        const registros = [];
        const observador = new MutationObserver((rs) => registros.push(...rs));
        for (const el of els) {
          observador.observe(el, { subtree: true, childList: true, attributes: true, characterData: true });
        }
        return () => {
          registros.push(...observador.takeRecords());
          observador.disconnect();
          return registros.map((r) => {
            const alvo = r.target.nodeType === Node.TEXT_NODE ? r.target.parentElement : r.target;
            return `${r.type}${r.attributeName ? `:${r.attributeName}` : ""}@${alvo?.id || alvo?.className || alvo?.tagName}`;
          });
        };
      };
      const selecionar = (no) => {
        const faixa = document.createRange();
        faixa.selectNodeContents(no);
        getSelection().removeAllRanges();
        getSelection().addRange(faixa);
        return getSelection().toString();
      };
      const lista = $id("roster-mods");
      const barra = $id("telemetria-mods");
      const compositor = $id("compositor-mods");

      // a) Sem MOD: as regiões vazias e escondidas, e o tique não mexe nelas.
      let parar = observar(lista, barra, compositor);
      let antes = desenhado;
      await tique();
      const semMod = {
        redesenhou: desenhado !== antes && desenhado !== null,
        escondidas: lista.hidden && barra.hidden,
        mutacoes: parar(),
      };

      // O MOD, pelo registro de verdade; o que ele recebe fica anotado.
      const entregues = [];
      const texto = (dentro) => [{ forma: "texto", chave: "t", dentro }];
      const instanciaA = registrarMod("bancada/regioes-a", [
        { ponto: "pessoas.lista", modo: "adicionar", prioridade: 0, conteudo: texto("faixa do MOD acima da lista") },
        { ponto: "pessoas.lista", modo: "adicionar", prioridade: 0, acaoPrincipal: "a-lista", rotulo: "AÇÃO A", nomeAcessivel: "ação a" },
        { ponto: "status.barra", modo: "adicionar", prioridade: 0, conteudo: texto("MOD 42 ms") },
        { ponto: "status.barra", modo: "adicionar", prioridade: 0, acaoPrincipal: "a-barra", rotulo: "AÇÃO NA BARRA", nomeAcessivel: "ação na barra" },
        { ponto: "compositor", modo: "adicionar", prioridade: 0, acaoPrincipal: "a-escrever", rotulo: "INSERIR", nomeAcessivel: "inserir" },
      ]);
      const instanciaB = registrarMod("bancada/regioes-b", [
        { ponto: "pessoas.lista", modo: "adicionar", prioridade: 0, acaoPrincipal: "b-lista", rotulo: "AÇÃO B", nomeAcessivel: "ação b" },
      ]);
      for (const instancia of [instanciaA, instanciaB]) {
        instancia.executor.entregar = (mensagem) => { entregues.push({ mod: instancia.id, ...mensagem }); };
      }
      await quadros(3);
      desenhar(testTable.snapshot);
      const acao = (regiao, nome) => regiao.querySelector(`button[data-acao-de-mod="${nome}"]`);
      const conteudo = (regiao) => regiao.querySelector(".contribuicao-de-mod");
      const textoDoMod = (regiao) => regiao.querySelector(".contribuicao-de-mod .regiao-de-mod-parte") ?? conteudo(regiao);
      const nos = () => ({
        listaConteudo: conteudo(lista), listaA: acao(lista, "a-lista"), listaB: acao(lista, "b-lista"),
        barraConteudo: conteudo(barra), barraAcao: acao(barra, "a-barra"), escrever: acao(compositor, "a-escrever"),
      });
      const trocados = (antesDele) => {
        const agora = nos();
        return Object.keys(antesDele).filter((nome) => antesDele[nome] === null || !antesDele[nome].isConnected
          || agora[nome] !== antesDele[nome]);
      };
      const ondeEstaOFoco = () => {
        const ativo = document.activeElement;
        return ativo?.dataset?.acaoDeMod ? `a ação ${ativo.dataset.acaoDeMod}` : (ativo?.tagName ?? "nada");
      };

      // b) O retrato igual, duas vezes: o foco na ação de uma região e a
      //    seleção no texto do MOD da outra, e depois o contrário.
      const passada = async (focar, selecionarEm) => {
        const antesDela = nos();
        focar.focus();
        const focado = document.activeElement === focar;
        const selecao = selecionar(textoDoMod(selecionarEm));
        const pararDela = observar(lista, barra);
        const retrato = desenhado;
        await tique();
        return {
          redesenhou: desenhado !== retrato && desenhado !== null,
          focado,
          focoFicou: focado && document.activeElement === focar && focar.isConnected,
          foco: ondeEstaOFoco(),
          selecao: [selecao, getSelection().toString()],
          trocados: trocados(antesDela),
          mutacoes: pararDela(),
        };
      };
      // `#roster-mods` mora no modal de Pessoas: aberto para medir a lista.
      pessoasAbertas(true);
      const naLista = await passada(acao(lista, "a-lista"), barra);
      const naBarra = await passada(acao(barra, "a-barra"), lista);
      getSelection().removeAllRanges();

      // c) O clique na ação da lista, que atravessou os tiques, chega ao MOD A.
      entregues.length = 0;
      acao(lista, "a-lista").click();
      const clique = entregues.map((e) => `${e.mod}:${e.nome}:${e.acao}`);

      // d) A ação do MOD A sai da lista; o foco está na do MOD B, que fica.
      const botaoB = acao(lista, "b-lista");
      botaoB.focus();
      const focadoB = document.activeElement === botaoB;
      const botaoA = acao(lista, "a-lista");
      const handleA = [...contribuicoesDosMods.porHandle.values()]
        .find((c) => c.mod === "bancada/regioes-a" && c.acaoPrincipal === "a-lista").handle;
      contribuicoesDosMods.revogar(handleA);
      antes = desenhado;
      await tique();
      entregues.length = 0;
      acao(lista, "b-lista")?.click();
      const saiUma = {
        redesenhou: desenhado !== antes && desenhado !== null,
        focado: focadoB,
        aSaiu: !botaoA.isConnected && acao(lista, "a-lista") === null,
        bFicou: acao(lista, "b-lista") === botaoB && botaoB.isConnected && document.activeElement === botaoB,
        foco: ondeEstaOFoco(),
        rotuloB: botaoB.textContent,
        clique: entregues.map((e) => `${e.mod}:${e.nome}:${e.acao}`),
      };

      // e) O dado da ação muda: o canal aberto passa do 1 ao 2. A ação do
      //    compositor é o mesmo botão, com o foco, e o clique manda o canal 2.
      // O compositor é da conversa: Pessoas fechado, senão ela fica inerte.
      pessoasAbertas(false);
      const escrever = acao(compositor, "a-escrever");
      escrever.focus();
      const focadoE = document.activeElement === escrever;
      const canalAntes = escrever.dataset.canalDaAcao;
      antes = desenhado;
      const outroCanal = structuredClone(testTable.snapshot);
      for (const canal of outroCanal.channels) canal.open = canal.id === 2;
      testTable.snapshot = outroCanal;
      await tique();
      entregues.length = 0;
      document.activeElement?.click();
      const dadoNovo = {
        redesenhou: desenhado !== antes && desenhado?.channels?.find((c) => c.id === 2)?.open === true,
        focado: focadoE,
        mesmoNo: acao(compositor, "a-escrever") === escrever && escrever.isConnected,
        focoFicou: document.activeElement === escrever,
        foco: ondeEstaOFoco(),
        canalAntes,
        clique: entregues.map((e) => `${e.mod}:${e.acao}:canal ${e.canal}`),
      };

      // f) A mesma ação contribuída duas vezes pelo mesmo MOD («X1» e «X2»),
      //    com o foco no segundo botão (rodada 1, I1). A chave do botão é o MOD
      //    e a ação, contados: sem a contagem, as duas teriam a mesma chave, e
      //    o segundo seria refeito a cada tique, com o foco no `<body>`.
      registrarMod("bancada/regioes-c", [
        { ponto: "pessoas.lista", modo: "adicionar", prioridade: 0, acaoPrincipal: "x", rotulo: "X1", nomeAcessivel: "x1" },
        { ponto: "pessoas.lista", modo: "adicionar", prioridade: 0, acaoPrincipal: "x", rotulo: "X2", nomeAcessivel: "x2" },
      ]);
      await quadros(3);
      desenhar(testTable.snapshot);
      pessoasAbertas(true);
      const repetidas = [...lista.querySelectorAll('button[data-acao-de-mod="x"]')];
      const segundo = repetidas.find((b) => b.textContent === "X2") ?? null;
      segundo?.focus();
      const focadoF = Boolean(segundo) && document.activeElement === segundo;
      parar = observar(lista);
      antes = desenhado;
      await tique();
      const repetida = {
        redesenhou: desenhado !== antes && desenhado !== null,
        botoes: repetidas.map((b) => b.textContent),
        focado: focadoF,
        mesmoNo: Boolean(segundo) && [...lista.querySelectorAll('button[data-acao-de-mod="x"]')]
          .find((b) => b.textContent === "X2") === segundo,
        noDocumento: Boolean(segundo?.isConnected),
        focoFicou: Boolean(segundo) && document.activeElement === segundo,
        foco: ondeEstaOFoco(),
        mutacoes: parar(),
      };
      return { semMod, naLista, naBarra, clique, saiUma, dadoNovo, repetida };
    });
    assert.deepEqual(pagina13.errors, [], "caso 13: erros na página");
    await pagina13.page.close();
    {
      const { semMod, naLista, naBarra, clique, saiUma, dadoNovo, repetida } = caso13;
      assert.ok(semMod.redesenhou, "caso 13 (a): o tique não redesenhou em 1,2 s");
      assert.ok(semMod.escondidas, "caso 13 (a): sem MOD, as regiões de MOD não estão escondidas");
      assert.deepEqual(semMod.mutacoes, [], `sem MOD, o tique mexeu nas regiões de MOD: ${semMod.mutacoes.join(", ")}`);
      for (const [nome, p] of [["#roster-mods", naLista], ["#telemetria-mods", naBarra]]) {
        assert.ok(p.redesenhou, `caso 13, ${nome}: o tique não redesenhou em 1,2 s`);
        assert.ok(p.focado, `caso 13, ${nome}: a bancada não conseguiu pôr o foco na ação do MOD`);
        assert.ok(p.selecao[0].length > 0, `caso 13, ${nome}: a bancada não conseguiu selecionar o texto do MOD`);
        assert.ok(
          p.focoFicou,
          `o mesmo retrato, redesenhado pelo tique, tirou o foco da ação do MOD em ${nome}: o foco está em ${p.foco}`,
        );
        assert.equal(
          p.selecao[1], p.selecao[0],
          `o mesmo retrato desfez a seleção no texto do MOD (foco em ${nome}): ${JSON.stringify(p.selecao[0])} → ` +
            `${JSON.stringify(p.selecao[1])}`,
        );
        assert.deepEqual(p.trocados, [], `o mesmo retrato trocou ou tirou do documento: ${p.trocados.join(", ")}`);
        assert.deepEqual(p.mutacoes, [], `o mesmo retrato mexeu nas regiões de MOD (foco em ${nome}): ${p.mutacoes.join(", ")}`);
      }
      assert.deepEqual(clique, ["bancada/regioes-a:acao:a-lista"], `o clique na ação da lista entregou ${JSON.stringify(clique)}`);
      assert.ok(saiUma.redesenhou, "caso 13 (d): o tique não redesenhou em 1,2 s");
      assert.ok(saiUma.focado, "caso 13 (d): a bancada não conseguiu pôr o foco na ação do MOD B");
      assert.ok(saiUma.aSaiu, "a ação do MOD A saiu do registro e o botão dela ficou na lista");
      assert.ok(
        saiUma.bFicou,
        `a ação do MOD A saiu e a do MOD B, com o foco, não é mais o mesmo botão (o foco está em ${saiUma.foco}, ` +
          `e o botão de B diz ${JSON.stringify(saiUma.rotuloB)})`,
      );
      assert.deepEqual(saiUma.clique, ["bancada/regioes-b:acao:b-lista"], `o clique na ação de B entregou ${JSON.stringify(saiUma.clique)}`);
      assert.ok(dadoNovo.redesenhou, "caso 13 (e): o canal aberto novo não chegou à tela pelo tique");
      assert.ok(dadoNovo.focado && dadoNovo.canalAntes === "1", `caso 13 (e): a ação do compositor não estava focada no canal 1 (${dadoNovo.canalAntes})`);
      assert.ok(
        dadoNovo.mesmoNo && dadoNovo.focoFicou,
        `o canal aberto mudou e a ação do compositor, com o foco, não é o mesmo botão: o foco está em ${dadoNovo.foco}`,
      );
      assert.deepEqual(
        dadoNovo.clique, ["bancada/regioes-a:a-escrever:canal 2"],
        `o clique na ação focada, depois de o canal aberto passar ao 2, entregou ${JSON.stringify(dadoNovo.clique)}. ` +
          "Com o canal 1, o botão reaproveitado age com o dado do retrato em que nasceu",
      );
      assert.ok(repetida.redesenhou, "caso 13 (f): o tique não redesenhou em 1,2 s");
      assert.deepEqual(repetida.botoes, ["X1", "X2"], `caso 13 (f): a ação repetida desenhou ${JSON.stringify(repetida.botoes)}`);
      assert.ok(repetida.focado, "caso 13 (f): a bancada não conseguiu pôr o foco no segundo botão da ação repetida");
      assert.ok(
        repetida.mesmoNo && repetida.noDocumento && repetida.focoFicou,
        `a mesma ação, contribuída duas vezes, perdeu o foco do segundo botão no tique: o botão ` +
          `${repetida.mesmoNo ? "é" : "não é"} o mesmo nó, ${repetida.noDocumento ? "está" : "saiu"} do documento, ` +
          `e o foco está em ${repetida.foco}. A chave do botão perdeu a contagem`,
      );
      assert.deepEqual(repetida.mutacoes, [], `com a ação repetida, o tique mexeu no #roster-mods: ${repetida.mutacoes.join(", ")}`);
    }

    // 14. A conversa reconciliada pelo id da mensagem. Ela não é refeita a cada
    //     tique — só quando a revisão das mensagens anda, ou quando os retratos
    //     mudam (`sincronizarRetratos`) —, mas era refeita **inteira** nessas
    //     vezes: o foco no link de uma mensagem caía no `<body>`, a seleção se
    //     desfazia, e o leitor de tela perdia o nó (433 de 434 ids AX trocados
    //     com uma mensagem nova, 512 de 513 com alguém chegando ao servidor,
    //     sem nada mudar na conversa). Com 60 mensagens, pelo tique:
    //     a) alguém chega ao servidor: nada muda na lista;
    //     b) o retrato de quem escreve muda: o avatar muda no lugar, e a imagem
    //        aparece de fato (o `style` passa pelo CSSOM: a CSP recusa o
    //        atributo escrito), sem nó tirado nem posto na lista;
    //     c) uma mensagem nova, com a conversa rolada para cima: ela entra, e
    //        nenhuma outra sai nem muda; a rolagem fica onde estava;
    //     d) outra, com a conversa no fim: a rolagem segue o fim;
    //     e) uma mensagem sai: só o nó dela sai;
    //     f) duas mensagens são editadas: o REMOVER de uma e o link da outra são
    //        os mesmos nós, e agem com o dado de agora.
    //     Em todos, o foco no link de uma mensagem e a seleção no corpo de outra
    //     ficam, e cada `li` é o mesmo nó.
    const agora = Math.floor(Date.now() / 1000);
    // **Cem, e não sessenta**: as linhas planas da 0.19 («hora autor ▸ corpo»)
    // são mais baixas, e sessenta já não davam a rolagem de que a prova precisa
    // (`preparo.cabe > 1600`: 1148 px com sessenta).
    const TAMANHO_DA_CONVERSA = 100;
    const CONVERSA = Array.from({ length: TAMANHO_DA_CONVERSA }, (_, i) => ({
      id: i + 1,
      channel: 1,
      author: (i % 3) + 2,
      author_nickname: apelido((i % 3) + 2),
      at_seconds: agora - (TAMANHO_DA_CONVERSA - i) * 1200,
      body: i === 10
        ? `mensagem ${i}: veja https://exemplo.br/pagina-${i} antes de sair`
        : i === 20
          ? `mensagem ${i}: o túnel do norte está fechado até amanhã, e o desvio antigo continua aberto`
          : `mensagem ${i}: texto comum da conversa, para ela ter altura e rolar`,
      own: false,
      edited: false,
      attachment: null,
      estado: "Confirmada",
      client_message_id: null,
    }));
    const RETRATO_PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    const pagina14 = await abrir(browser, url, BASE);
    // Mede a conversa: Pessoas fechado, senão a sessão fica inerte atrás dele.
    await pagina14.page.evaluate(() => pessoasAbertas(false));
    const caso14 = await pagina14.page.evaluate(async ({ conversa, png }) => {
      const tique = () => new Promise((ok) => setTimeout(ok, 1200));
      const lista = document.getElementById("lista-mensagens");
      // Quantas vezes a conversa foi desenhada: a prova de que cada passo
      // redesenhou a lista, e não só o retrato.
      let desenhosDaConversa = 0;
      const desenharDeVerdade = window.desenharMensagens;
      window.desenharMensagens = function contado(...args) {
        desenhosDaConversa += 1;
        return desenharDeVerdade.apply(this, args);
      };
      window.chamadas = [];
      const liDe = (id) => lista.querySelector(`button[data-moderar-mensagem="${id}"]`)?.closest("li") ?? null;
      const linhas = () => new Map([...lista.querySelectorAll(":scope > li.mensagem")]
        .map((li) => [li.querySelector("button[data-moderar-mensagem]")?.dataset.moderarMensagem, li]));
      const observar = () => {
        const registros = [];
        const observador = new MutationObserver((rs) => registros.push(...rs));
        observador.observe(lista, { subtree: true, childList: true, attributes: true, characterData: true });
        return () => {
          registros.push(...observador.takeRecords());
          observador.disconnect();
          return registros;
        };
      };
      const naLista = (registros) => registros.filter((r) => r.target === lista && r.type === "childList");
      const tirados = (registros) => naLista(registros).flatMap((r) => [...r.removedNodes]);
      const postos = (registros) => naLista(registros).flatMap((r) => [...r.addedNodes]);
      const trocadas = (antes, fora = null) => {
        const depois = linhas();
        return [...antes].filter(([id, li]) => id !== fora && (depois.get(id) !== li || !li.isConnected)).map(([id]) => id);
      };
      const link = () => liDe(11)?.querySelector(".link-externo") ?? null;
      const corpo20 = () => liDe(21)?.querySelector(".corpo")?.firstChild ?? null;
      const comRevisao = (mensagens) => {
        testTable.messages = mensagens;
        const s = structuredClone(testTable.snapshot);
        s.messages_revision += 1;
        testTable.snapshot = s;
      };

      // A conversa chega, e a página a desenha.
      comRevisao(conversa);
      for (let i = 0; i < 60 && lista.querySelectorAll("li.mensagem").length < conversa.length; i += 1) await quadros(2);
      await tique();

      // O foco no link da mensagem 11 e a seleção no corpo da 21, que valem
      // através de todos os passos; e a conversa rolada para cima.
      const oLink = link();
      oLink?.focus();
      const oCorpo = corpo20();
      const faixa = document.createRange();
      faixa.setStart(oCorpo, 14);
      faixa.setEnd(oCorpo, 60);
      getSelection().removeAllRanges();
      getSelection().addRange(faixa);
      const selecionado = getSelection().toString();
      // Dois quadros antes de rolar: o WebKit (o do app no Mac) traz o link
      // focado à vista só no desenho seguinte, e essa rolagem caía por cima
      // dos 800 (medido: 800 logo depois de pôr, 297 dois quadros depois, sem
      // nada redesenhado). O Chromium rola no `focus()`, e para ele nada muda.
      await quadros(2);
      lista.scrollTop = 800;
      const preparo = {
        mensagens: lista.querySelectorAll("li.mensagem").length,
        focado: Boolean(oLink) && document.activeElement === oLink,
        selecionado,
        rolagem: lista.scrollTop,
        cabe: lista.scrollHeight - lista.clientHeight,
      };
      const ficou = () => ({
        foco: Boolean(oLink) && oLink.isConnected && document.activeElement === oLink,
        focoEm: document.activeElement?.className || document.activeElement?.tagName,
        selecao: getSelection().toString(),
      });
      const passo = async (mudar) => {
        const antes = linhas();
        const desenhos = desenhosDaConversa;
        const parar = observar();
        mudar();
        await tique();
        const registros = parar();
        return { antes, registros, redesenhou: desenhosDaConversa > desenhos, ...ficou() };
      };

      // a) Alguém chega ao servidor, e não escreveu nada.
      let r = await passo(() => {
        const s = structuredClone(testTable.snapshot);
        s.presentes.push({ ...s.presentes[1], id: 901, nickname: "recem-chegada-14", is_self: false });
        testTable.snapshot = s;
      });
      const chega = {
        redesenhou: r.redesenhou, foco: r.foco, focoEm: r.focoEm, selecao: r.selecao,
        trocadas: trocadas(r.antes), mutacoes: r.registros.length, rolagem: lista.scrollTop,
      };

      // b) O retrato de quem escreve muda: a revisão dos retratos anda, e a
      //    ponte passa a devolver uma imagem.
      const avatar = liDe(1)?.querySelector(".mensagem-avatar");
      testTable.imagem_da_pessoa = png;
      r = await passo(() => {
        const s = structuredClone(testTable.snapshot);
        s.person_icons_revision = (s.person_icons_revision ?? 0) + 1;
        testTable.snapshot = s;
      });
      const foraDoAvatar = r.registros.filter((reg) => {
        const no = reg.target.nodeType === Node.ELEMENT_NODE ? reg.target : reg.target.parentElement;
        return !no?.closest?.(".mensagem-avatar");
      });
      const retrato = {
        redesenhou: r.redesenhou, foco: r.foco, focoEm: r.focoEm, selecao: r.selecao,
        trocadas: trocadas(r.antes),
        naLista: naLista(r.registros).length,
        foraDoAvatar: foraDoAvatar.length,
        mutacoes: r.registros.length,
        mesmoAvatar: Boolean(avatar) && liDe(1)?.querySelector(".mensagem-avatar") === avatar,
        imagem: avatar ? getComputedStyle(avatar).backgroundImage.slice(0, 22) : null,
        rolagem: lista.scrollTop,
      };

      // c) Uma mensagem nova, com a conversa rolada para cima.
      const comNova = (mensagens, id) => [...mensagens, {
        ...mensagens[mensagens.length - 1], id, author: 4, author_nickname: "p-004",
        at_seconds: Math.floor(Date.now() / 1000), body: `mensagem nova ${id}`,
      }];
      lista.scrollTop = 800;
      const rolagemAntes = lista.scrollTop;
      r = await passo(() => comRevisao(comNova(testTable.messages, conversa.length + 1)));
      const nova = {
        redesenhou: r.redesenhou, foco: r.foco, focoEm: r.focoEm, selecao: r.selecao,
        trocadas: trocadas(r.antes),
        tirados: tirados(r.registros).length,
        postos: postos(r.registros).map((no) => no.className),
        dentroDeOutras: r.registros.filter((reg) => reg.target !== lista).length,
        entrou: Boolean(liDe(conversa.length + 1)),
        rolagem: [rolagemAntes, lista.scrollTop],
      };

      // d) Outra, com a conversa no fim: ela segue o fim.
      lista.scrollTop = lista.scrollHeight;
      r = await passo(() => comRevisao(comNova(testTable.messages, conversa.length + 2)));
      const noFim = {
        redesenhou: r.redesenhou,
        trocadas: trocadas(r.antes),
        entrou: Boolean(liDe(conversa.length + 2)),
        distanciaDoFim: lista.scrollHeight - lista.scrollTop - lista.clientHeight,
      };
      lista.scrollTop = 800;

      // e) A mensagem 31 sai.
      const li31 = liDe(31);
      r = await passo(() => comRevisao(testTable.messages.filter((m) => m.id !== 31)));
      const saiu = {
        redesenhou: r.redesenhou, foco: r.foco, focoEm: r.focoEm, selecao: r.selecao,
        trocadas: trocadas(r.antes, "31"),
        foiEmbora: Boolean(li31) && !li31.isConnected && liDe(31) === null,
        tirados: tirados(r.registros).map((no) => (no === li31 ? "a 31" : no.className)),
        postos: postos(r.registros).length,
      };

      // f) A 12 e a 11 são editadas: o REMOVER da 12 e o link da 11 são os
      //    mesmos nós, e o clique age com o texto e o endereço de agora.
      const remover = liDe(12)?.querySelector("button.moderar-remover");
      r = await passo(() => comRevisao(testTable.messages.map((m) => (
        m.id === 12 ? { ...m, edited: true, body: "mensagem 11: corrigida depois" }
          : m.id === 11 ? { ...m, edited: true, body: "mensagem 10: veja https://exemplo.br/outra-pagina antes de sair" }
            : m))));
      const editada = {
        redesenhou: r.redesenhou, foco: r.foco, focoEm: r.focoEm, selecao: r.selecao,
        trocadas: trocadas(r.antes),
        mesmoRemover: Boolean(remover) && liDe(12)?.querySelector("button.moderar-remover") === remover && remover.isConnected,
        mesmoLink: Boolean(oLink) && link() === oLink,
      };
      window.chamadas = [];
      oLink?.click();
      await quadros(2);
      editada.abriu = window.chamadas.filter((c) => c.cmd === "abrir_no_navegador").map((c) => c.args?.url);
      remover?.click();
      await quadros(2);
      editada.confirmacao = document.getElementById("moderar-consequencia")?.textContent ?? "";
      document.getElementById("moderar-cancelar")?.click();

      // g) Os nós de MOD da conversa (`conversa.mensagem`): o que um MOD
      //    acrescenta à mensagem 5 e o corpo que ele desenha na 6 são os mesmos
      //    nós entre um desenho e o seguinte, e uma mensagem nova não os tira
      //    do documento — nem por um instante: o observador vê os removidos.
      registrarMod("bancada/conversa", [
        { ponto: "conversa.mensagem", modo: "adicionar", alvo: "5", prioridade: 0,
          conteudo: [{ forma: "texto", chave: "t", dentro: "nota do MOD na mensagem 5" }] },
        { ponto: "conversa.mensagem", modo: "substituir", alvo: "6", prioridade: 0,
          conteudo: [{ forma: "texto", chave: "t", dentro: "a mensagem 6, desenhada pelo MOD" }] },
      ]);
      await quadros(3);
      desenharMensagens();
      const deMod = () => [...lista.querySelectorAll('.contribuicao-de-mod[data-ponto="conversa.mensagem"]')];
      const nosDeModAntes = deMod();
      const donoDe = (no) => no.closest("li")?.querySelector("button[data-moderar-mensagem]")?.dataset.moderarMensagem;
      const donos = nosDeModAntes.map(donoDe);
      r = await passo(() => comRevisao(comNova(testTable.messages, conversa.length + 3)));
      const removidos = r.registros.flatMap((reg) => [...reg.removedNodes]);
      const comMod = {
        redesenhou: r.redesenhou,
        nos: nosDeModAntes.length,
        donos,
        saiuDoDocumento: nosDeModAntes.filter((no) => removidos.some((m) => m === no || m.contains?.(no))).length,
        trocados: nosDeModAntes.filter((no, i) => !no.isConnected || donoDe(no) !== donos[i]).length,
        mesmos: deMod().length === nosDeModAntes.length && deMod().every((no, i) => no === nosDeModAntes[i]),
        trocadas: trocadas(r.antes),
      };
      getSelection().removeAllRanges();

      // h) Duas pendentes sem resposta, a 77 e a 78, e o foco no TENTAR DE NOVO
      //    da 78; a 77 é gravada (rodada 1, I1). É o enlace que caiu e as
      //    mensagens gravadas uma a uma na volta. A pendente tem a chave do
      //    envio (`envio:<client_message_id>`; até o lote ECO, `pendente:`):
      //    sem ela, as duas casariam pela posição, o nó velho da 77 passaria a
      //    dizer a 78, e o foco cairia. A 77 chega gravada sem o eco, como a
      //    ponte a mandava antes da F1, e a linha dela sai; com o eco, ela fica
      //    (o passo j).
      const agoraH = Math.floor(Date.now() / 1000);
      const pendente = (cmid, body) => ({
        ...testTable.messages[testTable.messages.length - 1], id: 0, own: true, author: 1,
        author_nickname: "p-001", at_seconds: agoraH, body, edited: false, estado: "SemResposta",
        client_message_id: cmid,
      });
      comRevisao([...testTable.messages, pendente("77", "primeira pendente"), pendente("78", "segunda pendente")]);
      await tique();
      const corpoDe = (li) => li?.querySelector(".corpo")?.textContent ?? null;
      const liQueDiz = (texto) => [...lista.querySelectorAll(":scope > li.mensagem")].find((li) => corpoDe(li) === texto) ?? null;
      const li77 = liQueDiz("primeira pendente");
      const li78 = liQueDiz("segunda pendente");
      const tentar78 = li78?.querySelector('button[data-pendente="78"][data-acao="reenviar"]') ?? null;
      tentar78?.focus();
      const focadoH = Boolean(tentar78) && document.activeElement === tentar78;
      r = await passo(() => comRevisao(testTable.messages.map((m) => (m.client_message_id === "77"
        ? { ...m, id: 500, estado: "Confirmada", client_message_id: null }
        : m))));
      const gravada = {
        redesenhou: r.redesenhou,
        achou: Boolean(li77 && li78 && tentar78),
        focado: focadoH,
        mesmoBotao: Boolean(tentar78) && lista.querySelector('button[data-pendente="78"][data-acao="reenviar"]') === tentar78,
        focoFicou: Boolean(tentar78) && tentar78.isConnected && document.activeElement === tentar78,
        focoEm: document.activeElement?.className || document.activeElement?.tagName,
        li78Ficou: Boolean(li78) && li78.isConnected && liQueDiz("segunda pendente") === li78,
        li77Saiu: Boolean(li77) && !li77.isConnected,
        // Nenhuma `li` que dizia uma pendente passou a dizer a outra.
        trocouDeTexto: [[li77, "primeira pendente"], [li78, "segunda pendente"]]
          .filter(([li, texto]) => li?.isConnected && corpoDe(li) !== texto).map(([, texto]) => texto),
        gravadaNaTela: Boolean(lista.querySelector('button[data-moderar-mensagem="500"]')),
        trocadas: trocadas(r.antes, "0"),
      };

      // i) A hora do servidor volta atrás: os dias D1, D2, D1, D2 abrem quatro
      //    divisores, dois de cada dia (rodada 1, M1). A chave do divisor é o
      //    dia, contado: sem a contagem, o segundo divisor de cada dia seria
      //    refeito a cada desenho. A conversa toda é trocada por estas quatro, e
      //    depois redesenhada igual.
      const meioDia = new Date();
      meioDia.setHours(12, 0, 0, 0);
      const d2 = Math.floor(meioDia.getTime() / 1000) - 86400;
      const d1 = d2 - 86400;
      const base = testTable.messages[0];
      const voltaAtras = [d1, d2, d1 + 60, d2 + 60].map((at_seconds, i) => ({
        ...base, id: 601 + i, own: false, author: 2 + (i % 2), author_nickname: `p-00${2 + (i % 2)}`,
        at_seconds, body: `mensagem que volta no tempo ${i}`, edited: false, estado: "Confirmada", client_message_id: null,
      }));
      comRevisao(voltaAtras);
      await tique();
      const divisores = () => [...lista.querySelectorAll(":scope > li.mensagens-dia")];
      const divisoresAntes = divisores();
      r = await passo(() => comRevisao(structuredClone(voltaAtras)));
      const divisoresDepois = divisores();
      const voltaNoTempo = {
        redesenhou: r.redesenhou,
        divisores: divisoresAntes.length,
        mensagens: lista.querySelectorAll(":scope > li.mensagem").length,
        mutacoes: r.registros.length,
        trocados: divisoresAntes.filter((no, i) => !no.isConnected || divisoresDepois[i] !== no).length,
      };
      // j) A própria mensagem, gravada, fica no nó da pendente (lote ECO). A
      //    ponte manda a confirmada própria com a `client_message_id` da
      //    pendente, e tira a pendente na mesma revisão; a de outra pessoa vem
      //    com `null`, e a própria relida do histórico com a chave que o
      //    servidor gravou (a F1, `0.16/protocolo-eco`). Os valores vêm do
      //    teste dela, `a_confirmada_propria_chega_com_a_chave_da_pendente`: a
      //    pendente "77" gravada como a 5, e a relida, a 2. A de outra pessoa é
      //    a 7, e não a 6: o MOD do passo (g) desenha o corpo da 6. A chave da
      //    relida é "7", e não o "31" da F1, de propósito: é o número do id da
      //    de outra pessoa, e a chave e o id não podem disputar um nó (rodada
      //    1, B1). E duas próprias gravadas sem chave nenhuma, a 8 e a 9 — um
      //    servidor antigo, ou o app sem a F1 —, que seguem pelo id e não
      //    disputam uma chave vazia (rodada 1, B2).
      //    O foco no link da pendente e a seleção no corpo dela; e depois, com
      //    tudo gravado, a de outra pessoa que sai (a 3): as que ficam guardam
      //    o nó, pelo id ou pela chave.
      const meioDiaJ = new Date();
      meioDiaJ.setHours(12, 0, 0, 0);
      const t = Math.floor(meioDiaJ.getTime() / 1000);
      const umaJ = (campos) => ({
        id: 0, channel: 1, author: 2, author_nickname: "p-002", at_seconds: t, body: "", own: false,
        edited: false, attachment: null, estado: "Confirmada", client_message_id: null, ...campos,
      });
      const deOutra = (id, autor, minuto) => umaJ({
        id, author: autor, author_nickname: `p-00${autor}`, at_seconds: t + minuto * 60,
        body: `mensagem ${id}, de outra pessoa`,
      });
      const minha = (campos) => umaJ({ author: 1, author_nickname: "p-001", own: true, ...campos });
      const corpoMeu = "a minha mensagem, recém-escrita: veja https://exemplo.br/eco antes de sair";
      const pendenteJ = minha({ id: 0, at_seconds: t + 240, body: corpoMeu, estado: "Enviando", client_message_id: "77" });
      const gravadaJ = minha({ id: 5, at_seconds: t + 241, body: corpoMeu, client_message_id: "77" });
      const relidaJ = minha({ id: 2, at_seconds: t + 60, body: "a minha, relida do histórico", client_message_id: "7" });
      comRevisao([deOutra(1, 2, 0), deOutra(3, 3, 2), deOutra(4, 4, 3), pendenteJ]);
      await tique();
      const liPorId = (id) => lista.querySelector(`button[data-moderar-mensagem="${id}"]`)?.closest("li") ?? null;
      const filhos = () => [...lista.querySelectorAll(":scope > li")];
      const dizJ = (li) => li.querySelector(".corpo")?.textContent ?? li.textContent;
      const liP = liPorId(0);
      const linkP = liP?.querySelector(".link-externo") ?? null;
      const removerP = liP?.querySelector("button.moderar-remover") ?? null;
      linkP?.focus();
      const textoP = liP?.querySelector(".corpo")?.firstChild ?? null;
      if (textoP?.nodeType === Node.TEXT_NODE) {
        const faixaP = document.createRange();
        faixaP.setStart(textoP, 2);
        faixaP.setEnd(textoP, 31);
        getSelection().removeAllRanges();
        getSelection().addRange(faixaP);
      }
      const eco = {
        achou: Boolean(liP && linkP && removerP),
        enviando: Boolean(liP?.querySelector('.envio[data-envio="enviando"]')),
        focado: Boolean(linkP) && document.activeElement === linkP,
        selecionado: getSelection().toString(),
      };
      const antesJ = filhos();
      const disseJ = new Map(antesJ.map((li) => [li, dizJ(li)]));
      const ficouJ = () => ({
        foco: Boolean(linkP) && linkP.isConnected && document.activeElement === linkP,
        focoEm: document.activeElement?.className || document.activeElement?.tagName,
        selecao: getSelection().toString(),
      });

      // A gravação, e na mesma revisão a relida (a 2), a de outra pessoa (a 7)
      // e as duas próprias sem chave (a 8 e a 9).
      r = await passo(() => comRevisao([
        deOutra(1, 2, 0), relidaJ, deOutra(3, 3, 2), deOutra(4, 4, 3), gravadaJ, deOutra(7, 2, 5),
        minha({ id: 8, at_seconds: t + 360, body: "a minha, gravada por um servidor sem a chave" }),
        minha({ id: 9, at_seconds: t + 420, body: "a minha, de novo sem a chave" }),
      ]));
      const li2 = liPorId(2);
      const li7 = liPorId(7);
      const depoisJ = filhos();
      Object.assign(eco, {
        redesenhou: r.redesenhou,
        gravadaNaTela: Boolean(liPorId(5)) && !liPorId(0),
        mesmaLi: Boolean(liP) && liP.isConnected && liPorId(5) === liP,
        ...ficouJ(),
        mesmoRemover: Boolean(removerP) && removerP.isConnected && liP.querySelector("button.moderar-remover") === removerP,
        // O dado de agora no nó de antes: o REMOVER, o índice que o celular lê,
        // e o selo do envio, que sai.
        idDoRemover: removerP?.dataset.moderarMensagem ?? null,
        idDoIndice: mensagens[Number(liP?.getAttribute("data-mensagem"))]?.id ?? null,
        selo: liP?.querySelector(".envio")?.dataset.envio ?? null,
        // As outras `li` de antes — as de outras pessoas e o divisor: no
        // documento, na mesma ordem, e dizendo o que diziam.
        outrasTrocadas: antesJ.filter((li) => li !== liP && (!li.isConnected || dizJ(li) !== disseJ.get(li)))
          .map((li) => disseJ.get(li)),
        mesmaOrdem: ((era, ficaram) => ficaram.length === era.length && ficaram.every((li, i) => li === era[i]))(
          antesJ.filter((li) => li !== liP),
          depoisJ.filter((li) => li !== liP && disseJ.has(li)),
        ),
        // Os dois controles: um nó novo cada, que diz a própria mensagem.
        outra: { nova: Boolean(li7) && !disseJ.has(li7), diz: li7 ? dizJ(li7) : null },
        relida: { nova: Boolean(li2) && !disseJ.has(li2), diz: li2 ? dizJ(li2) : null },
      });

      // A 3, de outra pessoa, sai: cada uma das que ficam guarda o nó — as de
      // outras pessoas e as próprias sem chave pelo id, a relida e a gravada
      // pela chave.
      const fixas = new Map([1, 2, 4, 5, 7, 8, 9].map((id) => [id, liPorId(id)]));
      const li3 = liPorId(3);
      r = await passo(() => comRevisao(testTable.messages.filter((m) => m.id !== 3)));
      eco.saiA3 = {
        redesenhou: r.redesenhou,
        ...ficouJ(),
        foiEmbora: Boolean(li3) && !li3.isConnected,
        trocadas: [...fixas].filter(([id, li]) => !li || !li.isConnected || liPorId(id) !== li).map(([id]) => id),
      };

      // E o REMOVER, o mesmo nó desde a pendente, remove a 5.
      window.chamadas = [];
      removerP?.click();
      await quadros(2);
      // A frase de uma caixa que não abriu é a da última que abriu (f).
      eco.confirmacao = document.getElementById("moderar")?.hidden === false
        ? document.getElementById("moderar-consequencia")?.textContent ?? ""
        : "(a caixa não abriu)";
      document.getElementById("moderar-confirmar")?.click();
      await quadros(4);
      eco.removeu = window.chamadas.filter((c) => c.cmd === "remover_mensagem").map((c) => c.args?.message);
      getSelection().removeAllRanges();

      // k) A própria, gravada, vai para antes de uma mensagem que já estava na
      //    tela (rodada 1, M1). Ao vivo não acontece: o servidor anuncia na
      //    ordem do id. Acontece com a pendente sem resposta: outra pessoa fala
      //    (a 14) enquanto o enlace está caído, e a repetição da chave devolve a
      //    linha que o servidor já tinha gravado, com o id de antes (a 13). As
      //    pendentes vêm depois das confirmadas, e a gravada vai para o lugar
      //    do id dela. O nó é o mesmo; o que se move tem de ser o outro, ou o
      //    foco no link e a seleção no corpo caem.
      const corpoK = "a minha mensagem, sem resposta ainda: veja https://exemplo.br/lacuna antes de sair";
      const pendenteK = minha({ id: 0, at_seconds: t + 120, body: corpoK, estado: "SemResposta", client_message_id: "88" });
      const gravadaK = minha({ id: 13, at_seconds: t + 121, body: corpoK, client_message_id: "88" });
      comRevisao([deOutra(11, 2, 0), deOutra(12, 3, 1), deOutra(14, 4, 3), pendenteK]);
      await tique();
      const liK = liPorId(0);
      const linkK = liK?.querySelector(".link-externo") ?? null;
      linkK?.focus();
      const textoK = liK?.querySelector(".corpo")?.firstChild ?? null;
      if (textoK?.nodeType === Node.TEXT_NODE) {
        const faixaK = document.createRange();
        faixaK.setStart(textoK, 2);
        faixaK.setEnd(textoK, 36);
        getSelection().removeAllRanges();
        getSelection().addRange(faixaK);
      }
      const lacuna = {
        achou: Boolean(liK && linkK),
        semResposta: Boolean(liK?.querySelector('.envio[data-envio="sem-resposta"]')),
        depoisDaOutra: Boolean(liK) && liPorId(14)?.nextElementSibling === liK,
        focado: Boolean(linkK) && document.activeElement === linkK,
        selecionado: getSelection().toString(),
      };
      r = await passo(() => comRevisao([deOutra(11, 2, 0), deOutra(12, 3, 1), gravadaK, deOutra(14, 4, 3)]));
      Object.assign(lacuna, {
        redesenhou: r.redesenhou,
        gravadaNaTela: Boolean(liPorId(13)) && !liPorId(0),
        mesmaLi: Boolean(liK) && liK.isConnected && liPorId(13) === liK,
        foco: Boolean(linkK) && linkK.isConnected && document.activeElement === linkK,
        focoEm: document.activeElement?.className || document.activeElement?.tagName,
        selecao: getSelection().toString(),
        // Quem foi tirado e posto de novo na lista: a própria ou a outra.
        movidas: tirados(r.registros).filter((no) => no.nodeType === Node.ELEMENT_NODE)
          .map((li) => li.querySelector("button[data-moderar-mensagem]")?.dataset.moderarMensagem ?? li.className),
        ordem: [...lista.querySelectorAll(":scope > li.mensagem")]
          .map((li) => li.querySelector("button[data-moderar-mensagem]")?.dataset.moderarMensagem),
      });
      getSelection().removeAllRanges();

      //    O mesmo, sem foco nenhum e só com a seleção no corpo: quem lê com o
      //    ponteiro e marca um trecho. Fica o nó que tem o começo da seleção.
      const corpoK2 = "a minha outra mensagem, também sem resposta: veja https://exemplo.br/marcada antes de sair";
      comRevisao([deOutra(21, 2, 0), deOutra(22, 3, 1), deOutra(24, 4, 3),
        minha({ id: 0, at_seconds: t + 120, body: corpoK2, estado: "SemResposta", client_message_id: "89" })]);
      await tique();
      const liK2 = liPorId(0);
      document.activeElement?.blur?.();
      const textoK2 = liK2?.querySelector(".corpo")?.firstChild ?? null;
      if (textoK2?.nodeType === Node.TEXT_NODE) {
        const faixaK2 = document.createRange();
        faixaK2.setStart(textoK2, 2);
        faixaK2.setEnd(textoK2, 43);
        getSelection().removeAllRanges();
        getSelection().addRange(faixaK2);
      }
      lacuna.soSelecao = {
        semFoco: document.activeElement === document.body,
        selecionado: getSelection().toString(),
      };
      r = await passo(() => comRevisao([deOutra(21, 2, 0), deOutra(22, 3, 1),
        minha({ id: 23, at_seconds: t + 121, body: corpoK2, client_message_id: "89" }), deOutra(24, 4, 3)]));
      Object.assign(lacuna.soSelecao, {
        redesenhou: r.redesenhou,
        mesmaLi: Boolean(liK2) && liK2.isConnected && liPorId(23) === liK2,
        selecao: getSelection().toString(),
        movidas: tirados(r.registros).filter((no) => no.nodeType === Node.ELEMENT_NODE)
          .map((li) => li.querySelector("button[data-moderar-mensagem]")?.dataset.moderarMensagem ?? li.className),
        ordem: [...lista.querySelectorAll(":scope > li.mensagem")]
          .map((li) => li.querySelector("button[data-moderar-mensagem]")?.dataset.moderarMensagem),
      });
      getSelection().removeAllRanges();

      window.desenharMensagens = desenharDeVerdade;
      return { preparo, selecionado, chega, retrato, nova, noFim, saiu, editada, comMod, gravada, voltaNoTempo, eco, lacuna };
    }, { conversa: CONVERSA, png: RETRATO_PNG });
    assert.deepEqual(pagina14.errors, [], "caso 14: erros na página");
    await pagina14.page.close();
    {
      const { preparo, selecionado, chega, retrato, nova, noFim, saiu, editada, comMod, gravada, voltaNoTempo, eco, lacuna } = caso14;
      assert.equal(preparo.mensagens, CONVERSA.length, `caso 14: a conversa desenhou ${preparo.mensagens} mensagens`);
      assert.ok(preparo.focado, "caso 14: a bancada não conseguiu pôr o foco no link da mensagem 11");
      assert.ok(selecionado.length > 20, `caso 14: a bancada não conseguiu selecionar o corpo da 21 (${JSON.stringify(selecionado)})`);
      assert.ok(preparo.rolagem === 800 && preparo.cabe > 1600, `caso 14: a conversa não rola o bastante (${preparo.rolagem}, ${preparo.cabe})`);
      const ficaram = (nome, p) => {
        assert.ok(p.redesenhou, `caso 14 (${nome}): a conversa não foi redesenhada, e o passo não mediu nada`);
        assert.ok(p.foco, `${nome}: o foco no link da mensagem 11 caiu (está em ${p.focoEm})`);
        assert.equal(p.selecao, selecionado, `${nome}: a seleção no corpo da mensagem 21 foi de ${JSON.stringify(selecionado)} a ${JSON.stringify(p.selecao)}`);
        assert.deepEqual(p.trocadas, [], `${nome}: ${p.trocadas.length} mensagens trocaram de nó (${p.trocadas.slice(0, 5).join(", ")}…)`);
      };
      ficaram("alguém chegou ao servidor", chega);
      assert.equal(chega.mutacoes, 0, `alguém chegou ao servidor e a conversa, que não mudou, teve ${chega.mutacoes} mutações`);
      assert.equal(chega.rolagem, 800, `alguém chegou ao servidor e a rolagem da conversa foi a ${chega.rolagem}`);
      ficaram("o retrato de quem escreve mudou", retrato);
      assert.equal(retrato.naLista, 0, `o retrato de quem escreve mudou e ${retrato.naLista} mutações tiraram ou puseram nós na lista`);
      assert.equal(retrato.foraDoAvatar, 0, `o retrato mudou e ${retrato.foraDoAvatar} de ${retrato.mutacoes} mutações caíram fora dos avatares`);
      assert.ok(retrato.mesmoAvatar, "o retrato mudou e o avatar da mensagem 1 trocou de nó");
      assert.ok(
        retrato.imagem?.startsWith('url("data:image/png'),
        `o retrato mudou e o avatar da mensagem 1 não mostra a imagem (background-image ${JSON.stringify(retrato.imagem)}): ` +
          "a CSP do produto recusa o `style` escrito como atributo",
      );
      assert.equal(retrato.rolagem, 800, `o retrato mudou e a rolagem da conversa foi a ${retrato.rolagem}`);
      ficaram("uma mensagem nova", nova);
      assert.ok(nova.entrou, "a mensagem nova não entrou na conversa");
      assert.equal(nova.tirados, 0, `a mensagem nova tirou ${nova.tirados} nós da lista`);
      // A mensagem, e o divisor de um dia novo se ela virou a meia-noite.
      const feitio = (classe) => classe.split(" ")[0];
      assert.ok(
        nova.postos.filter((classe) => feitio(classe) === "mensagem").length === 1
          && nova.postos.every((classe) => ["mensagem", "mensagens-dia"].includes(feitio(classe))),
        `a mensagem nova pôs na lista: ${JSON.stringify(nova.postos)}`,
      );
      assert.equal(nova.dentroDeOutras, 0, `a mensagem nova mexeu em ${nova.dentroDeOutras} lugares dentro das outras`);
      assert.equal(nova.rolagem[1], nova.rolagem[0], `a mensagem nova levou a conversa, rolada para cima, de ${nova.rolagem[0]} a ${nova.rolagem[1]}`);
      assert.ok(noFim.redesenhou && noFim.entrou, "caso 14 (d): a mensagem nova não chegou à conversa");
      assert.deepEqual(noFim.trocadas, [], `com a conversa no fim, ${noFim.trocadas.length} mensagens trocaram de nó`);
      assert.ok(noFim.distanciaDoFim < 2, `com a conversa no fim, a mensagem nova a deixou a ${noFim.distanciaDoFim}px do fim`);
      ficaram("a mensagem 31 saiu", saiu);
      assert.ok(saiu.foiEmbora, "a mensagem 31 saiu da conversa e o nó dela ficou");
      assert.deepEqual(saiu.tirados, ["a 31"], `a mensagem 31 saiu e a lista perdeu: ${JSON.stringify(saiu.tirados)}`);
      assert.equal(saiu.postos, 0, `a mensagem 31 saiu e ${saiu.postos} nós foram postos na lista`);
      ficaram("duas mensagens editadas", editada);
      assert.ok(editada.mesmoRemover, "a mensagem 12 foi editada e o REMOVER dela trocou de nó");
      assert.ok(editada.mesmoLink, "a mensagem 11 foi editada e o link dela trocou de nó");
      assert.deepEqual(
        editada.abriu, ["https://exemplo.br/outra-pagina"],
        `o link editado abriu ${JSON.stringify(editada.abriu)}, e não o endereço de agora`,
      );
      assert.ok(
        editada.confirmacao.includes("«mensagem 11: corrigida depois»"),
        `o REMOVER da mensagem editada confirma ${JSON.stringify(editada.confirmacao)}, e não o texto de agora`,
      );
      assert.ok(comMod.redesenhou, "caso 14 (g): a mensagem nova não redesenhou a conversa");
      assert.deepEqual(comMod.donos, ["5", "6"], `caso 14 (g): os nós de MOD da conversa estão nas mensagens ${JSON.stringify(comMod.donos)}`);
      assert.equal(
        comMod.saiuDoDocumento, 0,
        `conversa.mensagem: ${comMod.saiuDoDocumento} de ${comMod.nos} nós de MOD saíram do documento com uma ` +
          "mensagem nova: ou o marcador não está na mensagem montada, ou um nó do produto com o nó de MOD dentro foi refeito",
      );
      assert.equal(comMod.trocados, 0, `conversa.mensagem: ${comMod.trocados} nós de MOD trocaram de mensagem ou saíram`);
      assert.ok(comMod.mesmos, "conversa.mensagem: os nós de MOD da conversa não são os mesmos depois de uma mensagem nova");
      assert.deepEqual(comMod.trocadas, [], `com nós de MOD na conversa, ${comMod.trocadas.length} mensagens trocaram de nó`);
      assert.ok(gravada.achou, "caso 14 (h): a conversa não desenhou as duas pendentes com o TENTAR DE NOVO");
      assert.ok(gravada.focado, "caso 14 (h): a bancada não conseguiu pôr o foco no TENTAR DE NOVO da segunda pendente");
      assert.ok(gravada.redesenhou && gravada.gravadaNaTela, "caso 14 (h): a primeira pendente gravada não chegou à conversa");
      assert.ok(
        gravada.mesmoBotao && gravada.focoFicou,
        `a primeira pendente foi gravada e o TENTAR DE NOVO da segunda, com o foco, não é o mesmo botão: o foco está ` +
          `em ${gravada.focoEm}`,
      );
      assert.ok(gravada.li78Ficou, "a primeira pendente foi gravada e a linha da segunda trocou de nó");
      assert.ok(gravada.li77Saiu, "a primeira pendente foi gravada e a linha velha dela ficou no documento");
      assert.deepEqual(
        gravada.trocouDeTexto, [],
        `a primeira pendente foi gravada e a linha que dizia ${JSON.stringify(gravada.trocouDeTexto)} passou a dizer ` +
          "outra mensagem: as pendentes casaram pela posição",
      );
      assert.deepEqual(gravada.trocadas, [], `a primeira pendente foi gravada e ${gravada.trocadas.length} mensagens trocaram de nó`);
      assert.ok(voltaNoTempo.redesenhou, "caso 14 (i): a conversa igual não foi redesenhada, e o passo não mediu nada");
      assert.ok(
        voltaNoTempo.divisores === 4 && voltaNoTempo.mensagens === 4,
        `caso 14 (i): a hora que volta atrás desenhou ${voltaNoTempo.divisores} divisores para ${voltaNoTempo.mensagens} ` +
          "mensagens, e são quatro de cada",
      );
      assert.equal(
        voltaNoTempo.mutacoes, 0,
        `com dois divisores do mesmo dia, a conversa igual, redesenhada, teve ${voltaNoTempo.mutacoes} mutações`,
      );
      assert.equal(voltaNoTempo.trocados, 0, `com dois divisores do mesmo dia, ${voltaNoTempo.trocados} divisores trocaram de nó`);
      assert.ok(eco.achou && eco.enviando, "caso 14 (j): a pendente própria não foi desenhada enviando, com o link e o REMOVER");
      assert.ok(eco.focado, "caso 14 (j): a bancada não conseguiu pôr o foco no link da pendente");
      assert.ok(eco.selecionado.length > 20, `caso 14 (j): a bancada não conseguiu selecionar o corpo da pendente (${JSON.stringify(eco.selecionado)})`);
      assert.ok(eco.redesenhou && eco.gravadaNaTela, "caso 14 (j): a confirmada própria não chegou à conversa, ou a pendente ficou");
      assert.ok(
        eco.mesmaLi,
        "a própria mensagem foi gravada e a linha dela trocou de nó: o foco está em " +
          `${eco.focoEm}, o REMOVER ${eco.mesmoRemover ? "é" : "não é"} o mesmo, e a seleção foi de ` +
          `${JSON.stringify(eco.selecionado)} a ${JSON.stringify(eco.selecao)}`,
      );
      assert.ok(eco.foco, `a própria mensagem foi gravada e o foco no link dela caiu (está em ${eco.focoEm})`);
      assert.equal(eco.selecao, eco.selecionado, `a própria mensagem foi gravada e a seleção no corpo dela foi a ${JSON.stringify(eco.selecao)}`);
      assert.ok(eco.mesmoRemover, "a própria mensagem foi gravada e o REMOVER dela trocou de nó");
      assert.deepEqual(eco.outrasTrocadas, [], `a própria mensagem foi gravada e outras linhas trocaram de nó: ${JSON.stringify(eco.outrasTrocadas)}`);
      assert.ok(eco.mesmaOrdem, "a própria mensagem foi gravada e as outras linhas mudaram de ordem");
      assert.equal(eco.idDoRemover, "5", `o REMOVER da própria mensagem gravada leva o id ${JSON.stringify(eco.idDoRemover)}, e não o 5 de agora`);
      assert.equal(eco.idDoIndice, 5, `o \`data-mensagem\` da própria mensagem gravada aponta a mensagem ${eco.idDoIndice}, e não a 5`);
      assert.equal(eco.selo, null, `a própria mensagem foi gravada e o selo dela ainda diz ${JSON.stringify(eco.selo)}`);
      assert.ok(
        eco.outra.nova && eco.outra.diz === "mensagem 7, de outra pessoa",
        `caso 14 (j), controle: a de outra pessoa, sem chave, não ganhou um nó dela (${JSON.stringify(eco.outra)})`,
      );
      assert.ok(
        eco.relida.nova && eco.relida.diz === "a minha, relida do histórico",
        `caso 14 (j), controle: a própria relida do histórico não ganhou um nó dela (${JSON.stringify(eco.relida)})`,
      );
      assert.ok(eco.saiA3.redesenhou && eco.saiA3.foiEmbora, "caso 14 (j): a 3 saiu da conversa e o nó dela ficou");
      assert.deepEqual(eco.saiA3.trocadas, [], `a 3 saiu e as mensagens ${JSON.stringify(eco.saiA3.trocadas)} trocaram de nó`);
      assert.ok(eco.saiA3.foco, `a 3 saiu e o foco no link da própria mensagem caiu (está em ${eco.saiA3.focoEm})`);
      assert.equal(eco.saiA3.selecao, eco.selecionado, `a 3 saiu e a seleção no corpo da própria mensagem foi a ${JSON.stringify(eco.saiA3.selecao)}`);
      assert.ok(
        eco.confirmacao.includes("«a minha mensagem, recém-escrita: veja https://exemplo.br/eco antes de sair»"),
        `o REMOVER da própria mensagem gravada confirma ${JSON.stringify(eco.confirmacao)}`,
      );
      assert.deepEqual(eco.removeu, [5], `o REMOVER da própria mensagem gravada pediu para remover ${JSON.stringify(eco.removeu)}, e não a 5`);
      assert.ok(
        lacuna.achou && lacuna.semResposta && lacuna.depoisDaOutra,
        "caso 14 (k): a pendente sem resposta não foi desenhada depois da mensagem de outra pessoa, com o link",
      );
      assert.ok(lacuna.focado, "caso 14 (k): a bancada não conseguiu pôr o foco no link da pendente");
      assert.ok(lacuna.selecionado.length > 20, `caso 14 (k): a bancada não conseguiu selecionar o corpo da pendente (${JSON.stringify(lacuna.selecionado)})`);
      assert.ok(lacuna.redesenhou && lacuna.gravadaNaTela, "caso 14 (k): a própria gravada não chegou à conversa, ou a pendente ficou");
      assert.ok(lacuna.mesmaLi, "a própria mensagem foi gravada antes de uma que já estava na tela e a linha dela trocou de nó");
      assert.ok(
        lacuna.foco,
        "a própria mensagem foi gravada antes de uma que já estava na tela e o foco no link dela caiu (está em " +
          `${lacuna.focoEm}): o nó é o mesmo, mas foi tirado e posto de novo (movidas: ${JSON.stringify(lacuna.movidas)})`,
      );
      assert.equal(
        lacuna.selecao, lacuna.selecionado,
        `a própria mensagem foi gravada antes de uma que já estava na tela e a seleção no corpo dela foi a ${JSON.stringify(lacuna.selecao)}`,
      );
      assert.deepEqual(lacuna.ordem, ["11", "12", "13", "14"], `caso 14 (k): a conversa ficou na ordem ${JSON.stringify(lacuna.ordem)}, e não na do retrato`);
      const { soSelecao } = lacuna;
      assert.ok(
        soSelecao.semFoco && soSelecao.selecionado.length > 20,
        `caso 14 (k), só a seleção: a bancada não conseguiu tirar o foco e selecionar o corpo (${JSON.stringify(soSelecao)})`,
      );
      assert.ok(soSelecao.redesenhou && soSelecao.mesmaLi, "caso 14 (k), só a seleção: a própria gravada não ficou no nó da pendente");
      assert.equal(
        soSelecao.selecao, soSelecao.selecionado,
        "a própria mensagem foi gravada antes de uma que já estava na tela, sem foco nenhum, e a seleção no corpo dela " +
          `foi a ${JSON.stringify(soSelecao.selecao)} (movidas: ${JSON.stringify(soSelecao.movidas)})`,
      );
      assert.deepEqual(soSelecao.ordem, ["21", "22", "23", "24"], `caso 14 (k), só a seleção: a conversa ficou na ordem ${JSON.stringify(soSelecao.ordem)}`);
    }

    // 15. O grupo FORA DO AR com a chave do membro (pendência 63; lote FORA).
    //     A lista vem do acessor `membros_fora_do_ar` quando o retrato anda a
    //     `fora_do_ar_revision`, e não do retrato; cada membro é uma linha, e a
    //     linha é o membro (`membro:<id>`), e não a posição. Sem a chave, quando
    //     alguém se conecta os nomes escorregam pelos nós: o leitor de tela
    //     parado em «Carla» perde o nó, e a seleção no nome se desfaz.
    //
    //     A, B e C são Ana, Bruno e Carla, nessa ordem: o Rust ordena o FORA DO
    //     AR pelo apelido (`Room::fora_do_ar`).
    {
      const A = { id: 101, nickname: "Ana" };
      const B = { id: 102, nickname: "Bruno" };
      const C = { id: 103, nickname: "Carla" };
      const base15 = { ...BASE, fora_do_ar_revision: 1 };

      /** Na página: os ajudantes do FORA DO AR, que vem do acessor. */
      const preparar15 = () => {
        window.grupoFora = () => document.querySelector('#lista-roster li.roster-grupo[data-fora-do-ar="sim"]');
        window.linhasFora = () => [...(grupoFora()?.querySelectorAll("li.membro-fora-do-ar") ?? [])];
        // O nome da linha, sem as iniciais do avatar que a linha de quem está
        // fora ganhou na 2.0.7 (anexos-e-perfis, 9a0a10cb).
        window.nomeFora = (li) => li.querySelector(".membro-fora-do-ar-nome")?.textContent ?? li.textContent;
        window.textosFora = () => linhasFora().map((li) => nomeFora(li));
        /**
         * O FORA DO AR passa a ser `membros`: o acessor responde com eles, e o
         * retrato chega com a revisão adiante — e com `chegam` em `presentes`,
         * quando alguém se conectou. Espera o retrato, e a lista que o tique
         * busca depois dele. `esperado` é o FORA DO AR que deve ficar na tela
         * (por padrão, `membros`).
         */
        window.irParaFora = async (membros, chegam = [], esperado = membros) => {
          testTable.membros_fora_do_ar = structuredClone(membros);
          const novo = structuredClone(testTable.snapshot);
          novo.fora_do_ar_revision += 1;
          novo.presentes.push(...chegam);
          const revisao = novo.fora_do_ar_revision;
          const retratoChegou = await pelaPonte(novo, (d) => d?.fora_do_ar_revision === revisao);
          for (let i = 0; i < 100 && revisaoDoForaDoAr !== revisao; i += 1) await quadros(1);
          await quadros(2);
          return retratoChegou && revisaoDoForaDoAr === revisao
            && JSON.stringify(textosFora()) === JSON.stringify(esperado.map((m) => m.nickname));
        };
      };

      /** Uma transição do FORA DO AR, de `de` a `para`, com a seleção no nome de `selecionar`. */
      const medirFora = async ({ de, para, selecionar }) => {
        const montou = await irParaFora(de);
        const antes = new Map(linhasFora().map((li) => [nomeFora(li), li]));
        const textoAntes = new Map(linhasFora().map((li) => [li, nomeFora(li)]));
        const grupoAntes = grupoFora();
        const ulAntes = grupoAntes.querySelector("ul.roster-pessoas");

        // A seleção no nome de uma das que ficam.
        const textoDoAlvo = (antes.get(selecionar).querySelector(".membro-fora-do-ar-nome") ?? antes.get(selecionar)).firstChild;
        const faixa = document.createRange();
        faixa.selectNodeContents(textoDoAlvo);
        getSelection().removeAllRanges();
        getSelection().addRange(faixa);
        const selecionado = getSelection().toString();

        const parar = observarALista();
        const chegou = await irParaFora(para);
        const registros = parar();

        const depois = new Map(linhasFora().map((li) => [nomeFora(li), li]));
        // As linhas de antes que seguem no documento: nada pode mexer nelas.
        const queFicaram = [...antes.values()].filter((li) => li.isConnected);
        const dentro = registros.filter((r) => queFicaram.some((li) => li.contains(r.target)));
        const resultado = {
          montou,
          chegou,
          ordem: textosFora(),
          conta: grupoFora()?.querySelector(".roster-sala-conta")?.textContent ?? null,
          mesmoGrupo: grupoFora() === grupoAntes,
          // Por nome de antes: o nó de então é o de agora? Está no documento? O que diz?
          nos: Object.fromEntries([...antes].map(([nome, li]) => [nome, {
            mesmo: depois.get(nome) === li, conectado: li.isConnected, diz: nomeFora(li),
          }])),
          entraram: [...depois].filter(([, li]) => !textoAntes.has(li)).map(([nome]) => nome),
          sairam: [...antes].filter(([, li]) => !li.isConnected).map(([nome]) => nome),
          tiradas: registros
            .filter((r) => r.type === "childList" && r.target === ulAntes)
            .flatMap((r) => [...r.removedNodes].map((no) => textoAntes.get(no) ?? "(nó novo)")),
          mutacoesNasQueFicaram: dentro.length,
          textoNasQueFicaram: dentro.filter((r) => r.type === "characterData").length,
          selecao: {
            alvo: selecionar,
            antes: selecionado,
            depois: getSelection().toString(),
            mesmoNo: getSelection().anchorNode === textoDoAlvo,
          },
        };

        // O mesmo retrato, de novo: o tique de 500 ms o redesenha, e nada muda.
        const linhasDeAntes = linhasFora();
        const desenhadoAntes = desenhado;
        const pararIgual = observarALista();
        await new Promise((ok) => setTimeout(ok, 1200));
        resultado.igual = {
          redesenhou: desenhado !== desenhadoAntes && desenhado !== null,
          mutacoes: pararIgual().length,
          mesmosNos: linhasFora().length === linhasDeAntes.length
            && linhasFora().every((li, i) => li === linhasDeAntes[i]),
        };
        getSelection().removeAllRanges();
        return resultado;
      };

      const fora15 = async (de, para, selecionar) => {
        const aberta = await abrir(browser, url, base15);
        await aberta.page.evaluate(preparar15);
        const resultado = await aberta.page.evaluate(medirFora, { de, para, selecionar });
        await aberta.page.close();
        assert.deepEqual(aberta.errors, [], "caso 15: erros na página");
        return resultado;
      };

      /** O que vale nas duas transições, e as asserções do pedido. */
      const guardar15 = (rotulo, r, { ficam, saiu = null, entrou = null, ordem, selecionada }) => {
        assert.ok(r.montou, `caso 15, ${rotulo}: o FORA DO AR de antes não chegou à tela`);
        assert.ok(r.chegou, `caso 15, ${rotulo}: o FORA DO AR de depois não chegou à tela (${JSON.stringify(r.ordem)})`);
        assert.deepEqual(r.ordem, ordem, `caso 15, ${rotulo}: o FORA DO AR ficou ${JSON.stringify(r.ordem)}`);
        assert.equal(r.conta, `${ordem.length}`, `caso 15, ${rotulo}: o cabeçalho do grupo diz ${JSON.stringify(r.conta)}`);
        assert.ok(r.mesmoGrupo, `caso 15, ${rotulo}: o grupo FORA DO AR trocou de nó`);
        for (const nome of ficam) {
          const no = r.nos[nome];
          assert.ok(
            no.mesmo && no.conectado,
            `caso 15, ${rotulo}: o nó de ${nome} não é o mesmo (no documento: ${no.conectado}, e o nó de antes diz agora ` +
              `${JSON.stringify(no.diz)}). Os nomes escorregam pelos nós, e o leitor de tela parado em ${nome} perde o dele`,
          );
          assert.equal(no.diz, nome, `caso 15, ${rotulo}: o nó que era de ${nome} diz agora ${JSON.stringify(no.diz)}`);
        }
        assert.equal(
          r.mutacoesNasQueFicaram, 0,
          `caso 15, ${rotulo}: ${r.mutacoesNasQueFicaram} mutações dentro das linhas que ficaram ` +
            `(${r.textoNasQueFicaram} de texto): linhas reescritas pela posição, e não pelo membro`,
        );
        assert.deepEqual(
          r.sairam, saiu === null ? [] : [saiu],
          `caso 15, ${rotulo}: saíram do documento os nós de ${JSON.stringify(r.sairam)}, e deviam sair só ${JSON.stringify(saiu)}`,
        );
        assert.deepEqual(
          r.tiradas, saiu === null ? [] : [saiu],
          `caso 15, ${rotulo}: o nó que a lista tirou foi o de ${JSON.stringify(r.tiradas)}, e não o de ${JSON.stringify(saiu)}`,
        );
        assert.deepEqual(
          r.entraram, entrou === null ? [] : [entrou],
          `caso 15, ${rotulo}: entraram nós para ${JSON.stringify(r.entraram)}, e devia entrar só ${JSON.stringify(entrou)}`,
        );
        assert.equal(r.selecao.antes, selecionada, `caso 15, ${rotulo}: a bancada não conseguiu selecionar ${selecionada}`);
        assert.equal(
          r.selecao.depois, selecionada,
          `caso 15, ${rotulo}: a seleção no nome de ${selecionada} foi a ${JSON.stringify(r.selecao.depois)}`,
        );
        assert.ok(r.selecao.mesmoNo, `caso 15, ${rotulo}: a seleção em ${selecionada} não está mais no nó de texto dele`);
        assert.ok(r.igual.redesenhou, `caso 15, ${rotulo}: o tique não redesenhou em 1,2 s, e o retrato igual não mediu nada`);
        assert.equal(r.igual.mutacoes, 0, `caso 15, ${rotulo}: o mesmo retrato, redesenhado pelo tique, fez ${r.igual.mutacoes} mutações na lista`);
        assert.ok(r.igual.mesmosNos, `caso 15, ${rotulo}: o mesmo retrato trocou os nós do FORA DO AR`);
      };

      // (a) O A se conectou: [A, B, C] → [B, C]. O B e o C ficam com os nós,
      //     sai o do A, e a seleção no nome do C continua nele.
      const sai = await fora15([A, B, C], [B, C], "Carla");
      guardar15("o A se conectou", sai, {
        ficam: ["Bruno", "Carla"], saiu: "Ana", ordem: ["Bruno", "Carla"], selecionada: "Carla",
      });

      // (b) O B entra no meio: [A, C] → [A, B, C]. O A e o C ficam, o C
      //     continua dizendo Carla, e só o B ganha um nó.
      const entra = await fora15([A, C], [A, B, C], "Carla");
      guardar15("o B entrou no meio", entra, {
        ficam: ["Ana", "Carla"], entrou: "Bruno", ordem: ["Ana", "Bruno", "Carla"], selecionada: "Carla",
      });

      // (c) A chave do membro mora num espaço só dela. Quem se conecta aparece
      //     em `presentes` no retrato, e o acessor só responde depois: por um
      //     instante a Ana é uma `li.pessoa` e uma `li.membro-fora-do-ar` ao
      //     mesmo tempo, com o mesmo id. Se as chaves fossem a mesma
      //     (`pessoa:<id>`), uma levaria o nó da outra.
      //
      //     Na moldura do Ramal (2.0.7, ea23f3ce) a lista única tira de
      //     Desconectados quem já está em `presentes` (`desconectados`), e a
      //     duplicata não chega à tela: lá a janela prova a deduplicação, uma
      //     linha só para a Ana, a de pessoa, num nó que não é o do membro.
      const aberta15 = await abrir(browser, url, base15);
      await aberta15.page.evaluate(preparar15);
      const caso15c =await aberta15.page.evaluate(async ({ todos, restantes, chegada }) => {
        const ok = {};
        ok.deduplica = typeof CASCA !== "undefined" && Boolean(CASCA.modaisDoServidor);
        ok.montou = await irParaFora(todos);
        const noDaAna = linhasFora().find((li) => nomeFora(li) === "Ana");
        const nosDeOutros = Object.fromEntries(linhasFora().map((li) => [nomeFora(li), li]));

        // O retrato com a Ana conectada, e o acessor ainda com a lista velha.
        const naJanela = ok.deduplica ? todos.filter((m) => m.id !== chegada.id) : todos;
        ok.chegou = await irParaFora(todos, [chegada], naJanela);
        const nomeDaLinha = (li) => li.matches("li.pessoa")
          ? (li.querySelector(".pessoa-nome")?.textContent ?? "").replace(" (você)", "") : nomeFora(li);
        const dela = linhasPorApelido().get("Ana");
        ok.janela = {
          linhaDaPessoa: Boolean(dela) && dela.matches("li.pessoa"),
          outroNo: dela !== noDaAna,
          noDoMembroNoGrupo: noDaAna.isConnected && noDaAna.matches("li.membro-fora-do-ar")
            && noDaAna.closest("li.roster-grupo")?.dataset.foraDoAr === "sim",
          diz: nomeFora(noDaAna),
          linhasDaAna: [...document.querySelectorAll("#lista-roster li.pessoa, #lista-roster li.membro-fora-do-ar")]
            .filter((li) => nomeDaLinha(li) === "Ana").length,
          ordem: textosFora(),
          outrosNos: linhasFora().filter((li) => li !== noDaAna && nosDeOutros[nomeFora(li)] === li).length,
        };

        // E o acessor responde: a Ana sai do FORA DO AR, e a linha de pessoa dela
        // fica. O retrato já a tem em `presentes`, e anda só a revisão.
        ok.respondeu = await irParaFora(restantes);
        ok.depois = {
          ordem: textosFora(),
          noDoMembroFora: !noDaAna.isConnected,
          mesmaLinhaDaPessoa: linhasPorApelido().get("Ana") === dela && dela.isConnected,
          outrosNos: linhasFora().filter((li) => li !== noDaAna && nosDeOutros[nomeFora(li)] === li).length,
        };
        return ok;
      }, {
        todos: [A, B, C],
        restantes: [B, C],
        chegada: pessoa(A.id, { nickname: A.nickname }),
      });
      assert.deepEqual(aberta15.errors, [], "caso 15 (c): erros na página");
      await aberta15.page.close();
      assert.ok(caso15c.montou && caso15c.chegou && caso15c.respondeu, "caso 15 (c): os retratos não chegaram à tela");
      assert.ok(
        caso15c.janela.linhaDaPessoa && caso15c.janela.outroNo,
        "caso 15 (c): a Ana conectada não ganhou a linha de pessoa dela, ou a ganhou no nó do membro dela " +
          `(${JSON.stringify(caso15c.janela)}): a chave do membro colide com a da pessoa`,
      );
      if (caso15c.deduplica) {
        assert.ok(
          !caso15c.janela.noDoMembroNoGrupo && caso15c.janela.linhasDaAna === 1,
          `caso 15 (c): a Ana conectada ficou com ${caso15c.janela.linhasDaAna} linhas na lista única, e devia ter uma só, a de pessoa ` +
            `(${JSON.stringify(caso15c.janela)})`,
        );
        assert.deepEqual(caso15c.janela.ordem, ["Bruno", "Carla"], "caso 15 (c): a Ana conectada seguiu em Desconectados na lista única");
      } else {
        assert.ok(
          caso15c.janela.noDoMembroNoGrupo && caso15c.janela.diz === "Ana",
          `caso 15 (c): o nó do membro Ana saiu do FORA DO AR, ou deixou de ser dele (${JSON.stringify(caso15c.janela)})`,
        );
        assert.deepEqual(caso15c.janela.ordem, ["Ana", "Bruno", "Carla"], "caso 15 (c): o FORA DO AR da janela não é o velho");
      }
      assert.equal(caso15c.janela.outrosNos, 2, "caso 15 (c): o B e o C trocaram de nó com a Ana se conectando");
      assert.deepEqual(caso15c.depois.ordem, ["Bruno", "Carla"], "caso 15 (c): o acessor respondeu e a Ana seguiu no FORA DO AR");
      assert.ok(caso15c.depois.noDoMembroFora, "caso 15 (c): o nó do membro Ana segue no documento");
      assert.ok(caso15c.depois.mesmaLinhaDaPessoa, "caso 15 (c): a linha de pessoa da Ana trocou de nó quando ela saiu do FORA DO AR");
      assert.equal(caso15c.depois.outrosNos, 2, "caso 15 (c): o B e o C trocaram de nó quando a Ana saiu do FORA DO AR");
    }

    console.log(
      `linhas-pelo-id: com ${PESSOAS} pessoas, um PersonState mexeu só na linha da pessoa ` +
        `(${caso1.mutacoes} mutações, nenhuma fora dela) e o foco ficou; o mesmo retrato não ` +
        "mexeu em nada (e foi redesenhado); quem entrou na sala levou o nó; quem saiu perdeu o " +
        "dele e quem chegou ganhou um; a ordem é a do retrato, também depois de uma " +
        `reordenação; na coluna de salas, ${caso6.doEvento} mutações, todas na linha da ` +
        "pessoa, o ENTRAR NA SALA o mesmo nó, quem saiu da sala levou só a linha dela, e o " +
        "RENOMEAR abriu com o nome de agora; e nenhum nó de MOD saiu do documento nem trocou " +
        `de linha, ponto por ponto: ${caso5.join("; ")}. Na coluna de canais, o foco no ` +
        "segundo canal atravessou o tique com o mesmo retrato e com outro canal mudando de nome " +
        `(${outro.mutacoes} mutações, todas na fileira dele), quem saiu perdeu o nó, quem entrou ` +
        `ganhou um, o foco ficou no canal que virou o aberto, e os ${caso10m.nos} nós do canal.item ficaram ` +
        "no documento; um id repetido no arranjo do MOD não duplicou nenhuma sala nem canal. " +
        "Com o retrato igual, o contador, a telemetria e o #voz-estado não mudaram nada e a seleção " +
        "ficou; o que mudou (o ATRASO, o UPTIME, a média, o contador, o «no ar») mudou no mesmo nó. " +
        "Nas regiões de MOD, o retrato igual não mexeu em nada, o foco ficou no botão da ação e a seleção " +
        "no texto do MOD; a ação que saiu levou só o botão dela; e o clique depois de o canal aberto " +
        `mudar mandou o canal novo. Na conversa, com ${CONVERSA.length} mensagens, o foco no link e a ` +
        "seleção ficaram com alguém chegando, com um retrato novo (o avatar mudou no lugar, com a " +
        "imagem), com uma mensagem nova (só ela entrou, e a rolagem ficou, ou seguiu o fim), com uma " +
        "que saiu (só ela saiu) e com duas editadas (o REMOVER e o link agiram com o dado de agora); " +
        "e os nós de MOD da conversa não saíram do documento. A ação repetida guardou o foco no segundo " +
        "botão, a pendente gravada não tirou o foco da outra, e dois divisores do mesmo dia ficaram. " +
        "A própria mensagem, gravada, ficou no nó da pendente, com o foco no link, a seleção e o " +
        "REMOVER, que removeu a 5. No FORA DO AR, quem se conectou levou só o nó dele (o dos que " +
        "ficaram é o mesmo, sem uma mutação, e a seleção no nome ficou), quem entrou no meio " +
        "ganhou só o dele, o retrato igual não mexeu em nada, e a chave do membro não tomou o nó " +
        "da linha de pessoa de mesmo id.",
    );
  } finally {
    await browser.close();
    await new Promise((ok) => server.close(ok));
  }
})().catch((error) => { console.error(error); process.exitCode = 1; });
