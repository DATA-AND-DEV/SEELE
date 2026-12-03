// A metade de janela do MOD «Importar do Discord» (ADR 0077, API 9).
//
// O dono de um servidor SEELE traz para cá o que tinha num servidor do
// Discord: cargos, canais, salas de voz e o histórico de mensagens, com os
// anexos. Quem lê o Discord é um robô que o próprio dono cria; a chave dele
// fica **só no computador do dono**, guardada pelo produto, e nunca passa por
// este arquivo (ver `SeeleUI.importar.chave.pedir`, que abre uma janela do
// produto e entrega o valor direto ao Rust).
//
// # O que mora aqui
//
// - **o importador** (`importador.js`, embutido abaixo por `montar.cjs`): puro,
//   testado em node contra o falso Discord;
// - **a página**: o passo a passo para criar o robô, e o fluxo
//   aceite → chave → servidor → escolhas → prévia → importação → relatório.
//
// # O que não mora aqui
//
// A rede (o produto faz o pedido e põe o cabeçalho, só para os endereços das
// `origens` do manifesto), a tela de aceite (do produto, não do MOD) e a
// regra de quem pode (só o proprietário: o app confere, e o servidor de novo).

// ---- importador.js (embutido por montar.cjs; não edite aqui) ----
// O importador do Discord, puro: lê um servidor do Discord pela API v10 e o
// escreve num servidor SEELE (ADR 0077).
//
// **Puro quer dizer injetável.** Este arquivo não conhece `SeeleUI`, rede nem
// relógio: recebe `buscar` (o pedido HTTP do produto, que guarda o token e põe
// o cabeçalho) e `seele` (os verbos de importação e o estado), e é com eles que
// faz tudo. Por isso roda igual no QuickJS do MOD e no node dos testes, contra
// o falso Discord (`ferramentas/falso-discord/`) e um `seele` de mentira.
//
// **O token nunca passa por aqui.** `buscar` recebe o *nome* da chave guardada
// (`"discord"`) e o esquema (`"Bot"`); quem lê o arquivo e escreve o cabeçalho
// é o Rust do app. Nada neste arquivo vê, guarda ou registra o valor.
//
// **Sem o que o QuickJS não tem**: nada de `URL`, `TextEncoder`, `Buffer` ou
// `require`. O tamanho em bytes é contado à mão, e os números grandes (os
// snowflakes) são `BigInt`.
//
// # O que ele garante
//
// - **Retomável**: depois de cada página gravada, o último id do canal vai ao
//   estado (`canal-<id do Discord>`). Cair no meio e rodar de novo continua da
//   página seguinte.
// - **Idempotente**: toda coisa leva `origem = "discord:<id>"`, e o servidor
//   devolve o que já existe. Os mapas Discord→SEELE não são guardados: pedir o
//   cargo de novo devolve o mesmo id, com `novo: false`.
// - **Educado com o Discord**: um 429 espera o `retry_after` e repete; um
//   `x-ratelimit-remaining: 0` espera o `reset-after` antes do próximo.
// - **Honesto**: o que não tem equivalente no SEELE vai ao relatório, com o
//   porquê, em vez de sumir.
//
// Este arquivo é embutido no `main.js` por `montar.cjs` (o MOD da janela é um
// script só); o teste `embutido.test.cjs` reprova se os dois divergirem.

const ImportadorDoDiscord = (() => {
  "use strict";

  /** A API v10 de verdade; os testes trocam pelo falso. */
  const API_DO_DISCORD = "https://discord.com/api/v10";
  /** A CDN dos avatares. */
  const CDN_DO_DISCORD = "https://cdn.discordapp.com";
  /** O começo da era dos snowflakes (01/01/2015), em milissegundos. */
  const EPOCA = 1420070400000n;

  // Os tetos do fio (crates/seele-proto: importacao.rs e control.rs).
  const TETO_DO_CORPO = 4 * 1024;
  const TETO_DO_NOME_DA_PESSOA = 20;
  const TETO_DO_NOME_DO_CARGO = 32;
  const TETO_DO_NOME_DO_CANAL = 48;
  const TETO_DO_LOTE = 32;
  const DATA_MINIMA = 1420070400;
  /**
   * O teto de um pedido do MOD à janela é 12 KiB; o pedaço de histórico fica
   * em 10 KiB de JSON para sobrar lugar ao envelope (id, geração, nome).
   */
  const TETO_DO_PEDACO = 10 * 1024;
  /** Os tamanhos de página que se tenta, quando a página vem grande demais. */
  const PAGINAS = [100, 50, 25];
  /** Quantas vezes seguidas o Discord pode pedir espera no mesmo pedido. */
  const TETO_DE_ESPERAS = 10;
  /** Quantas vezes se tenta de novo quando a rede cai. */
  const TETO_DE_QUEDAS = 3;

  // -------------------------------------------------------------- permissões

  /**
   * Os bits do Discord que têm equivalente no SEELE (plano, §5). A chave é o
   * número do bit; o valor, o que o cargo concede aqui.
   */
  const EQUIVALENTES = {
    1: ["Kick"],
    2: ["Ban"],
    3: ["AdministerServer"],
    4: ["ManageVoiceRooms"],
    9: ["ShareScreen"],
    10: ["ReadChannel", "ViewVoiceRoom"],
    11: ["WriteChannel"],
    13: ["RemoveMessage"],
    15: ["AttachFile"],
    20: ["EnterVoiceRoom"],
    21: ["Speak"],
    24: ["MovePerson"],
    28: ["ManageRoles"],
  };

  /**
   * Os bits que o SEELE já cobre sem nome próprio: ler o histórico é ler o
   * canal. Não vão ao relatório, porque nada se perdeu.
   */
  const COBERTOS = new Set([16]);

  /** O nome em português das permissões do Discord sem equivalente. */
  const NOMES_DAS_PERMISSOES = {
    0: "Criar convite",
    5: "Gerenciar o servidor",
    6: "Adicionar reações",
    7: "Ver o registro de auditoria",
    8: "Voz prioritária",
    12: "Mensagem lida em voz alta",
    14: "Inserir links",
    17: "Mencionar todos",
    18: "Usar emojis de fora",
    19: "Ver as estatísticas do servidor",
    22: "Silenciar membros",
    23: "Ensurdecer membros",
    25: "Detecção de voz",
    26: "Mudar o próprio apelido",
    27: "Mudar apelidos",
    29: "Gerenciar webhooks",
    30: "Gerenciar emojis e figurinhas",
    31: "Usar comandos de aplicativos",
    32: "Pedir para falar",
    33: "Gerenciar eventos",
    34: "Gerenciar threads",
    35: "Criar threads públicas",
    36: "Criar threads privadas",
    37: "Usar figurinhas de fora",
    38: "Escrever em threads",
    39: "Usar atividades",
    40: "Castigar membros",
    41: "Ver as análises de monetização",
    42: "Usar a mesa de sons",
    43: "Criar emojis e figurinhas",
    44: "Criar eventos",
    45: "Usar sons de fora",
    46: "Mandar mensagens de voz",
    49: "Criar enquetes",
    50: "Usar aplicativos de fora",
  };

  const BIT_VER = 10n;
  const BIT_ESCREVER = 11n;

  /**
   * As permissões de um cargo do Discord, em SEELE.
   *
   * @param {string|number} permissoes o campo `permissions` (texto decimal).
   * @returns {{concede: string[], semEquivalente: string[]}}
   */
  function mapearPermissoes(permissoes) {
    let bits;
    try {
      bits = BigInt(permissoes || 0);
    } catch (_) {
      bits = 0n;
    }
    const concede = [];
    const semEquivalente = [];
    for (let bit = 0; bit < 64; bit++) {
      if (((bits >> BigInt(bit)) & 1n) === 0n) continue;
      const equivale = EQUIVALENTES[bit];
      if (equivale) {
        for (const p of equivale) if (!concede.includes(p)) concede.push(p);
      } else if (!COBERTOS.has(bit)) {
        semEquivalente.push(NOMES_DAS_PERMISSOES[bit] || `permissão nº ${bit}`);
      }
    }
    return { concede, semEquivalente };
  }

  // ------------------------------------------------------------------ texto

  /** Quantos bytes um texto ocupa em UTF-8, sem `TextEncoder`. */
  function bytesUtf8(texto) {
    let n = 0;
    for (const ch of texto) {
      const c = ch.codePointAt(0);
      n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    }
    return n;
  }

  /** O começo de um texto que cabe em `teto` bytes, sem cortar caractere. */
  function cortarEmBytes(texto, teto) {
    let n = 0;
    let saida = "";
    for (const ch of texto) {
      const b = bytesUtf8(ch);
      if (n + b > teto) break;
      n += b;
      saida += ch;
    }
    return saida;
  }

  /** Um nome limpo (sem controle, sem espaço nas pontas) que cabe no teto. */
  function nomeQueCabe(nome, teto, reserva) {
    // Caracteres de controle quebram a validação do fio; viram espaço.
    // eslint-disable-next-line no-control-regex
    const limpo = String(nome ?? "").replace(/[\u0000-\u001f\u007f-\u009f]/g, " ").trim();
    const cortado = cortarEmBytes(limpo, teto).trim();
    return cortado || reserva;
  }

  /**
   * Corta um texto em partes de até `teto` bytes. Prefere cortar numa quebra
   * de linha ou num espaço perto do fim; senão, no caractere.
   */
  function partirEmBytes(texto, teto) {
    const partes = [];
    let resto = texto;
    while (bytesUtf8(resto) > teto) {
      let parte = cortarEmBytes(resto, teto);
      const corte = Math.max(parte.lastIndexOf("\n"), parte.lastIndexOf(" "));
      if (corte > parte.length * 0.8) parte = parte.slice(0, corte + 1);
      partes.push(parte);
      resto = resto.slice(parte.length);
    }
    if (resto.length > 0 || partes.length === 0) partes.push(resto);
    return partes;
  }

  // ------------------------------------------------------------- snowflakes

  /** Os segundos desde 1970 em que um snowflake nasceu. */
  function segundosDoSnowflake(id) {
    return Number(((BigInt(id) >> 22n) + EPOCA) / 1000n);
  }

  /** O menor snowflake de uma data (ms): o `after` que começa nela. */
  function snowflakeDaData(ms) {
    const desde = BigInt(Math.floor(ms)) - EPOCA;
    if (desde <= 0n) return "0";
    return String((desde << 22n) - 1n);
  }

  const comparar = (a, b) => {
    const x = BigInt(a);
    const y = BigInt(b);
    return x < y ? -1 : x > y ? 1 : 0;
  };

  // -------------------------------------------------------------- recusas

  /**
   * O motivo de uma recusa do produto, em qualquer das formas que ele usa
   * (`{ erro }`, `{ Recusado: { motivo } }`, `{ recusado }`), ou `null`.
   */
  function motivoDaRecusa(resposta) {
    if (resposta == null || typeof resposta !== "object") return null;
    if (resposta.erro) return String(resposta.erro);
    const r = resposta.Recusado ?? resposta.recusado ?? resposta.Recusada ?? resposta.recusa;
    if (r == null) return null;
    if (typeof r === "object") return String(r.motivo ?? r.porque ?? JSON.stringify(r));
    return String(r);
  }

  /** Uma parada da importação: um motivo da lista e a frase para a tela. */
  class Parada extends Error {
    constructor(motivo, detalhe) {
      super(motivo);
      this.motivo = motivo;
      this.detalhe = detalhe ?? "";
    }
  }

  /** A frase, sem jargão, de cada motivo que para a importação. */
  function fraseDaParada(motivo, detalhe) {
    switch (motivo) {
      case "chave-recusada":
        return "O Discord recusou a chave do robô. Confira se ela foi copiada inteira, ou gere outra na aba «Bot» e cole de novo.";
      case "sem-chave":
        return "A chave do robô não está guardada neste computador. Cole a chave de novo para continuar.";
      case "sem-acesso":
        return "O robô não tem acesso a esse servidor do Discord. Convide o robô com o link do passo a passo.";
      case "nao-existe":
        return "O Discord não achou esse servidor. Ele pode ter sido apagado, ou o robô saiu dele.";
      case "rede":
        return "A conexão caiu. Rode a importação de novo: ela continua de onde parou, sem repetir nada.";
      case "limite-do-discord":
        return "O Discord pediu para esperar vezes demais seguidas. Espere alguns minutos e rode de novo: ela continua de onde parou.";
      case "grande-demais":
        return "O Discord mandou uma resposta grande demais, mesmo em páginas pequenas. Rode de novo mais tarde.";
      case "so-o-dono":
        return "Só o proprietário deste servidor do SEELE pode importar.";
      case "falta-a-chave":
        return "Este servidor guarda tudo cifrado, e este computador ainda não tem a chave dele. Entre no servidor e tente de novo.";
      case "servidor-cego":
        return "Este servidor guarda tudo cifrado e recusou uma mensagem que saiu sem cifra. Atualize o app e rode de novo: ela continua de onde parou.";
      case "resposta-estranha":
        return "O Discord respondeu algo que não deu para entender. Rode de novo: ela continua de onde parou.";
      default:
        return detalhe ? `A importação parou: ${motivo} (${detalhe}).` : `A importação parou: ${motivo}.`;
    }
  }

  // ------------------------------------------------------------ o relatório

  /** O relatório de uma importação, montado aos poucos. */
  function novoRelatorio() {
    const zero = () => ({ cargos: 0, canais: 0, salas: 0, pessoas: 0, mensagens: 0, anexos: 0 });
    const deFora = new Map();
    return {
      criados: zero(),
      jaExistiam: zero(),
      porCanal: [],
      esperasDoDiscord: 0,
      parou: null,
      terminou: false,
      /**
       * Anota algo que ficou de fora (ou mudou de forma), agrupado por `chave`.
       * `exemplo` é um nome que ajuda a achar o item (até cinco por grupo).
       */
      anotar(chave, o_que, porque, exemplo) {
        let item = deFora.get(chave);
        if (!item) {
          item = { o_que, porque, quantos: 0, exemplos: [] };
          deFora.set(chave, item);
        }
        item.quantos += 1;
        if (exemplo && item.exemplos.length < 5 && !item.exemplos.includes(exemplo)) item.exemplos.push(exemplo);
      },
      get deFora() {
        return [...deFora.values()];
      },
    };
  }

  /** O relatório como linhas de texto, para a tela e para copiar. */
  function relatorioEmLinhas(rel) {
    const linhas = [];
    const c = rel.criados;
    const j = rel.jaExistiam;
    const par = (n, um, varios) => `${n} ${n === 1 ? um : varios}`;
    linhas.push(rel.parou ? "A importação parou no meio." : "A importação terminou.");
    if (rel.parou) linhas.push(rel.parou.frase);
    linhas.push(
      `Trazidos agora: ${par(c.cargos, "cargo", "cargos")}, ${par(c.canais, "canal", "canais")}, ` +
        `${par(c.salas, "sala de voz", "salas de voz")}, ${par(c.pessoas, "pessoa", "pessoas")}, ` +
        `${par(c.mensagens, "mensagem", "mensagens")}, ${par(c.anexos, "anexo", "anexos")}.`,
    );
    const ja = j.cargos + j.canais + j.salas + j.pessoas + j.mensagens + j.anexos;
    if (ja > 0) {
      linhas.push(
        `Já estavam aqui (de uma importação anterior): ${par(j.cargos, "cargo", "cargos")}, ` +
          `${par(j.canais, "canal", "canais")}, ${par(j.salas, "sala", "salas")}, ` +
          `${par(j.pessoas, "pessoa", "pessoas")}, ${par(j.mensagens, "mensagem", "mensagens")}, ${par(j.anexos, "anexo", "anexos")}.`,
      );
    }
    for (const canal of rel.porCanal) {
      linhas.push(`#${canal.nome}: ${par(canal.gravadas, "mensagem nova", "mensagens novas")}${canal.jaEstavam ? `, ${canal.jaEstavam} já estavam` : ""}.`);
    }
    if (rel.esperasDoDiscord > 0) {
      linhas.push(`O Discord pediu para esperar ${par(rel.esperasDoDiscord, "vez", "vezes")}; a importação esperou e seguiu.`);
    }
    const fora = rel.deFora;
    if (fora.length > 0) {
      linhas.push("O que não veio igual, e por quê:");
      for (const item of fora) {
        const exemplos = item.exemplos.length ? ` (${item.exemplos.join(", ")}${item.quantos > item.exemplos.length ? ", …" : ""})` : "";
        linhas.push(`• ${item.o_que}: ${item.quantos}${exemplos} — ${item.porque}`);
      }
    }
    return linhas;
  }

  // ------------------------------------------------------------- o plano

  const TEXTO = new Set([0, 5]);
  const VOZ = new Set([2, 13]);
  const CATEGORIA = 4;
  const THREADS = new Set([10, 11, 12]);
  const FORUNS = new Set([15, 16]);

  /**
   * O que a importação vai fazer, sem fazer nada: os cargos, os canais, e o
   * que fica de fora. Puro (só olha os dados lidos e as escolhas).
   *
   * @param {{guilda: object, cargos: object[], canais: object[]}} lido
   * @param {object} escolhas `{ cargos, canais, quais, mensagens, anexos, desde, nomeDaCategoria }`
   * @param {ReturnType<typeof novoRelatorio>} [rel] onde anotar o que fica de fora.
   */
  function planejar(lido, escolhas, rel) {
    const anotar = rel ? rel.anotar.bind(rel) : () => {};
    const guilda = lido.guilda.id;
    const e = normalizarEscolhas(escolhas);

    // Cargos: da posição mais baixa para a mais alta (no SEELE, maior é mais alto).
    const cargos = [];
    const ordenados = [...lido.cargos].sort((a, b) => a.position - b.position || comparar(a.id, b.id));
    for (const cargo of ordenados) {
      if (cargo.id === guilda) {
        anotar("everyone", "O cargo @everyone", "o cargo «todos» do SEELE não é mexido pela importação; confira as permissões dele à mão", "@everyone");
        continue;
      }
      if (cargo.managed) {
        anotar("cargo-de-robo", "Cargos de robô", "o Discord cria esses cargos para robôs e integrações; eles não têm o que fazer no SEELE", cargo.name);
        continue;
      }
      if (!e.cargos) continue;
      const { concede, semEquivalente } = mapearPermissoes(cargo.permissions);
      for (const nome of semEquivalente) {
        anotar(`perm:${nome}`, `Permissão «${nome}»`, "não existe no SEELE", cargo.name);
      }
      if (cargo.color) anotar("cor", "Cor dos cargos", "o SEELE não tem cor de cargo", cargo.name);
      cargos.push({
        id: cargo.id,
        nome: nomeQueCabe(cargo.name, TETO_DO_NOME_DO_CARGO, "cargo"),
        concede,
        posicao: cargos.length + 1,
      });
    }
    const importados = new Set(cargos.map((c) => c.id));

    // Canais: na ordem da barra do Discord (os sem categoria em cima; dentro
    // de cada categoria, texto antes de voz, e pela posição).
    const porId = new Map(lido.canais.map((c) => [c.id, c]));
    const posicaoDaCategoria = (canal) => {
      const cat = canal.parent_id ? porId.get(canal.parent_id) : null;
      return cat ? cat.position : -1;
    };
    const ordem = (c) => [posicaoDaCategoria(c), c.parent_id ?? "", VOZ.has(c.type) ? 1 : 0, c.position ?? 0];
    const canaisOrdenados = lido.canais
      .filter((c) => c.type !== CATEGORIA)
      .sort((a, b) => {
        const x = ordem(a);
        const y = ordem(b);
        for (let i = 0; i < x.length; i++) {
          if (x[i] < y[i]) return -1;
          if (x[i] > y[i]) return 1;
        }
        return comparar(a.id, b.id);
      });

    const temCategoria = lido.canais.some((c) => c.type === CATEGORIA);
    if (temCategoria) {
      for (const cat of lido.canais.filter((c) => c.type === CATEGORIA)) {
        anotar(
          "categoria",
          "Categorias",
          e.nomeDaCategoria
            ? "o SEELE não tem categorias; o nome dela foi posto na frente de cada canal"
            : "o SEELE não tem categorias; os canais vieram na mesma ordem, sem elas",
          cat.name,
        );
      }
    }

    const canais = [];
    for (const canal of canaisOrdenados) {
      if (THREADS.has(canal.type)) {
        anotar("thread", "Threads", "threads ficam de fora nesta versão", canal.name);
        continue;
      }
      if (FORUNS.has(canal.type)) {
        anotar("forum", "Fóruns", "fóruns ficam de fora nesta versão", canal.name);
        continue;
      }
      if (!TEXTO.has(canal.type) && !VOZ.has(canal.type)) {
        anotar("tipo-de-canal", "Outros tipos de canal", "não há nada parecido no SEELE", canal.name);
        continue;
      }
      if (!e.canais) continue;
      if (e.quais && !e.quais.includes(canal.id)) continue;

      const cat = canal.parent_id ? porId.get(canal.parent_id) : null;
      const bruto = e.nomeDaCategoria && cat ? `${cat.name} · ${canal.name}` : canal.name;
      const exigencias = exigenciasDoCanal(canal, guilda, importados, anotar);
      canais.push({
        id: canal.id,
        nome: nomeQueCabe(bruto, TETO_DO_NOME_DO_CANAL, "canal"),
        nomeNoDiscord: canal.name,
        tipo: TEXTO.has(canal.type) ? "texto" : "voz",
        limite: VOZ.has(canal.type) ? Math.max(0, Math.min(65535, Number(canal.user_limit) || 0)) : 0,
        leitura: exigencias.leitura,
        escrita: exigencias.escrita,
      });
    }

    return { cargos, canais, textos: canais.filter((c) => c.tipo === "texto"), escolhas: e };
  }

  /**
   * As permissões por canal que cabem no SEELE: «ler exige o cargo X» e
   * «escrever exige o cargo Y». No Discord isso é `@everyone` negando, e
   * **exatamente um** cargo importado permitindo. O resto vai ao relatório.
   */
  function exigenciasDoCanal(canal, guilda, importados, anotar) {
    const regras = canal.permission_overwrites ?? [];
    const todos = regras.find((r) => r.id === guilda);
    const bits = (texto) => {
      try {
        return BigInt(texto || 0);
      } catch (_) {
        return 0n;
      }
    };
    const tem = (texto, bit) => ((bits(texto) >> bit) & 1n) === 1n;

    const exige = (bit, rotulo) => {
      if (!todos || !tem(todos.deny, bit)) return null;
      const permitem = regras.filter((r) => r.type === 0 && r.id !== guilda && tem(r.allow, bit));
      const daqui = permitem.filter((r) => importados.has(r.id));
      if (permitem.length === 1 && daqui.length === 1) return daqui[0].id;
      anotar(
        `canal-${rotulo}`,
        `Quem pode ${rotulo} num canal`,
        permitem.length === 0
          ? "no Discord ninguém além de quem tem permissão especial podia; no SEELE o canal ficou aberto: ajuste à mão"
          : "no Discord mais de um cargo (ou um cargo que não veio) liberava; o SEELE aceita um cargo só: ajuste à mão",
        canal.name,
      );
      return null;
    };
    const leitura = exige(BIT_VER, "ler");
    const escrita = exige(BIT_ESCREVER, "escrever");

    if (regras.some((r) => r.type === 1)) {
      anotar("canal-pessoa", "Permissões de uma pessoa só num canal", "o SEELE dá permissão por cargo, não por pessoa", canal.name);
    }
    const tratados = (1n << BIT_VER) | (1n << BIT_ESCREVER);
    const outros = regras.some((r) => r.type === 0 && ((bits(r.allow) | bits(r.deny)) & ~tratados) !== 0n);
    if (outros) {
      anotar("canal-outras", "Outros ajustes de permissão por canal", "o SEELE só tem «quem pode ler» e «quem pode escrever» por canal", canal.name);
    }
    return { leitura, escrita };
  }

  /** As escolhas do dono, com os padrões. */
  function normalizarEscolhas(escolhas) {
    const e = escolhas ?? {};
    let desde = null;
    if (e.desde != null && e.desde !== "") {
      const ms = typeof e.desde === "number" ? e.desde : Date.parse(e.desde);
      if (Number.isFinite(ms)) desde = ms;
    }
    return {
      cargos: e.cargos !== false,
      canais: e.canais !== false,
      quais: Array.isArray(e.quais) ? e.quais.map(String) : null,
      mensagens: e.mensagens !== false,
      anexos: e.anexos !== false,
      desde,
      nomeDaCategoria: e.nomeDaCategoria === true,
    };
  }

  // ----------------------------------------------------------- o importador

  /**
   * Cria um importador.
   *
   * @param {object} deps
   * @param {(pedido: {url: string, chave?: string, esquema?: string}) => Promise<object>} deps.buscar
   *   o pedido do produto: `{ status, corpo, retryAfter, restantes, reiniciaEm, global }` ou `{ erro }`.
   * @param {object} deps.seele `{ cargo, canal, pessoa, historico, anexo, estado: { ler, gravar } }`.
   * @param {(ms: number) => Promise<void>} [deps.esperar]
   * @param {() => number} [deps.agora] o relógio, em ms.
   * @param {string} [deps.api] a base da API (o falso, nos testes).
   * @param {string} [deps.cdn] a base da CDN.
   * @param {string} [deps.chave] o nome da chave guardada (padrão `"discord"`).
   * @param {(p: object) => void} [deps.aoProgresso]
   */
  function criarImportador(deps) {
    const buscar = deps.buscar;
    const seele = deps.seele;
    const esperar = deps.esperar ?? ((ms) => new Promise((r) => setTimeout(r, ms)));
    const agora = deps.agora ?? (() => Date.now());
    const api = (deps.api ?? API_DO_DISCORD).replace(/\/+$/, "");
    const cdn = (deps.cdn ?? CDN_DO_DISCORD).replace(/\/+$/, "");
    const chave = deps.chave ?? "discord";
    const progresso = deps.aoProgresso ?? (() => {});

    let esperas = 0;

    // ---- o Discord ----

    /**
     * Um GET na API, com as esperas que o Discord pedir. Devolve o JSON.
     * Lança `Parada` com o motivo da lista.
     */
    async function pedir(caminho) {
      let quedas = 0;
      let esperasAqui = 0;
      for (;;) {
        let r;
        try {
          r = await buscar({ url: api + caminho, chave, esquema: "Bot" });
        } catch (falha) {
          r = { erro: String(falha?.message ?? falha) };
        }
        const recusa = motivoDaRecusa(r);
        if (recusa) {
          if (recusa === "rede" && quedas < TETO_DE_QUEDAS) {
            quedas += 1;
            await esperar(500 * 2 ** (quedas - 1));
            continue;
          }
          throw new Parada(recusa);
        }
        const status = Number(r.status);
        if (status === 429) {
          esperas += 1;
          esperasAqui += 1;
          if (esperasAqui > TETO_DE_ESPERAS) throw new Parada("limite-do-discord");
          let segundos = Number(r.retryAfter);
          try {
            const corpo = JSON.parse(r.corpo);
            if (Number.isFinite(Number(corpo?.retry_after))) segundos = Number(corpo.retry_after);
          } catch (_) {
            /* sem corpo: fica o cabeçalho */
          }
          if (!Number.isFinite(segundos) || segundos < 0) segundos = 1;
          await esperar(Math.ceil(segundos * 1000));
          continue;
        }
        if (status === 401) throw new Parada("chave-recusada");
        if (status === 403) throw new Parada("sem-acesso", caminho);
        if (status === 404) throw new Parada("nao-existe", caminho);
        if (status >= 500) {
          if (quedas < TETO_DE_QUEDAS) {
            quedas += 1;
            await esperar(1000 * 2 ** (quedas - 1));
            continue;
          }
          throw new Parada("rede", `o Discord respondeu ${status}`);
        }
        if (status < 200 || status >= 300) throw new Parada("resposta-estranha", `HTTP ${status}`);
        let json;
        try {
          json = JSON.parse(r.corpo);
        } catch (_) {
          throw new Parada("resposta-estranha");
        }
        // O balde esvaziou: espera o Discord encher de novo antes do próximo.
        if (Number(r.restantes) === 0 && Number(r.reiniciaEm) > 0) {
          await esperar(Math.ceil(Number(r.reiniciaEm) * 1000));
        }
        return json;
      }
    }

    /**
     * Uma página de mensagens depois de `after`, da mais antiga para a mais
     * nova. Se a página vier grande demais para o produto (192 KiB), pede de
     * novo com 50, e depois com 25.
     */
    async function pagina(canal, after) {
      for (let i = 0; i < PAGINAS.length; i++) {
        try {
          const lista = await pedir(`/channels/${canal}/messages?limit=${PAGINAS[i]}&after=${after}`);
          if (!Array.isArray(lista)) throw new Parada("resposta-estranha");
          return { mensagens: lista.slice().sort((a, b) => comparar(a.id, b.id)), limite: PAGINAS[i] };
        } catch (falha) {
          if (falha instanceof Parada && falha.motivo === "grande-demais" && i + 1 < PAGINAS.length) continue;
          throw falha;
        }
      }
      throw new Parada("grande-demais");
    }

    /** Os servidores do Discord onde o robô está. */
    async function servidores() {
      const lista = await pedir("/users/@me/guilds");
      return (Array.isArray(lista) ? lista : []).map((g) => ({ id: String(g.id), nome: String(g.name ?? "") }));
    }

    /**
     * Quem é o robô: o id dele é o do aplicativo, e é com ele que se monta o
     * link de convite.
     */
    async function robo() {
      const eu = await pedir("/users/@me");
      return { id: String(eu?.id ?? ""), nome: String(eu?.global_name || eu?.username || "") };
    }

    /** Lê a guilda, os cargos e os canais. */
    async function ler(guilda) {
      const g = await pedir(`/guilds/${guilda}`);
      const cargos = await pedir(`/guilds/${guilda}/roles`);
      const canais = await pedir(`/guilds/${guilda}/channels`);
      return { guilda: g, cargos: Array.isArray(cargos) ? cargos : [], canais: Array.isArray(canais) ? canais : [] };
    }

    /** O `after` de onde um canal começa: o cursor guardado, ou a data escolhida. */
    async function inicioDoCanal(canal, e) {
      const guardado = await lerEstado(`canal-${canal}`);
      if (guardado && /^\d+$/.test(guardado)) return guardado;
      return e.desde != null ? snowflakeDaData(e.desde) : "0";
    }

    async function lerEstado(nome) {
      const r = await seele.estado.ler(nome);
      if (r == null) return null;
      if (typeof r === "string") return r;
      if (motivoDaRecusa(r)) return null;
      return typeof r.texto === "string" ? r.texto : null;
    }

    async function gravarEstado(nome, texto) {
      const r = await seele.estado.gravar(nome, texto);
      const recusa = motivoDaRecusa(r);
      if (recusa) throw new Parada(recusa, "ao guardar onde parou");
    }

    /**
     * A prévia: quantos cargos, canais e salas, e as mensagens de cada canal
     * de texto contadas por página até `tetoDePaginas` (acima disso, «mais de»).
     */
    async function previa(lido, escolhas, opcoes = {}) {
      const teto = opcoes.tetoDePaginas ?? 10;
      const rel = novoRelatorio();
      const plano = planejar(lido, escolhas, rel);
      const mensagens = [];
      if (plano.escolhas.mensagens) {
        for (const canal of plano.textos) {
          let after = await inicioDoCanal(canal.id, plano.escolhas);
          let quantas = 0;
          let paginas = 0;
          let mais = false;
          let semAcesso = false;
          for (;;) {
            let p;
            try {
              p = await pagina(canal.id, after);
            } catch (falha) {
              if (falha instanceof Parada && falha.motivo === "sem-acesso") {
                semAcesso = true;
                break;
              }
              throw falha;
            }
            quantas += p.mensagens.length;
            paginas += 1;
            if (p.mensagens.length < p.limite) break;
            after = p.mensagens[p.mensagens.length - 1].id;
            if (paginas >= teto) {
              mais = true;
              break;
            }
          }
          mensagens.push({ canal: canal.id, nome: canal.nomeNoDiscord, quantas, mais, semAcesso });
          progresso({ fase: "previa", canal: canal.id, nome: canal.nomeNoDiscord, quantas });
        }
      }
      return {
        cargos: plano.cargos.length,
        canais: plano.textos.length,
        salas: plano.canais.length - plano.textos.length,
        mensagens,
        deFora: rel.deFora,
      };
    }

    /**
     * A importação inteira. Nunca lança por causa do Discord ou do SEELE: o
     * que parou vai em `relatorio.parou`, e rodar de novo continua dali.
     */
    async function importar(lido, escolhas) {
      const rel = novoRelatorio();
      esperas = 0;
      try {
        await importarDentro(lido, escolhas, rel);
        rel.terminou = true;
      } catch (falha) {
        const motivo = falha instanceof Parada ? falha.motivo : "falhou";
        const detalhe = falha instanceof Parada ? falha.detalhe : String(falha?.message ?? falha);
        rel.parou = { motivo, detalhe, frase: fraseDaParada(motivo, detalhe) };
      }
      rel.esperasDoDiscord = esperas;
      progresso({ fase: "fim", parou: rel.parou });
      return rel;
    }

    /** Chama um verbo do SEELE; a recusa vira `Parada`, a não ser as que se tratam. */
    async function verbo(nome, args, tratadas = []) {
      let r;
      try {
        r = await seele[nome](args);
      } catch (falha) {
        r = { erro: String(falha?.message ?? falha) };
      }
      const recusa = motivoDaRecusa(r);
      if (recusa) {
        if (tratadas.includes(recusa)) return { recusa };
        throw new Parada(recusa, nome);
      }
      return r ?? {};
    }

    async function importarDentro(lido, escolhas, rel) {
      const plano = planejar(lido, escolhas, rel);
      const e = plano.escolhas;
      await gravarEstado("escolhas", JSON.stringify({ guilda: lido.guilda.id, ...e }));

      // ---- cargos ----
      const cargoSeele = new Map();
      for (const cargo of plano.cargos) {
        progresso({ fase: "cargos", nome: cargo.nome });
        const r = await verbo("cargo", {
          origem: `discord:${cargo.id}`,
          nome: cargo.nome,
          concede: cargo.concede,
          restringe: [],
          posicao: cargo.posicao,
        });
        cargoSeele.set(cargo.id, r.cargo);
        if (r.novo === false) rel.jaExistiam.cargos += 1;
        else rel.criados.cargos += 1;
      }

      // ---- canais e salas ----
      const canalSeele = new Map();
      for (const canal of plano.canais) {
        progresso({ fase: "canais", nome: canal.nome });
        const args = { origem: `discord:${canal.id}`, nome: canal.nome, tipo: canal.tipo };
        if (canal.tipo === "voz") args.limite = canal.limite;
        else {
          args.leituraExige = canal.leitura ? cargoSeele.get(canal.leitura) ?? null : null;
          args.escritaExige = canal.escrita ? cargoSeele.get(canal.escrita) ?? null : null;
        }
        const r = await verbo("canal", args);
        const tipo = r.sala != null ? "salas" : "canais";
        if (r.canal != null) canalSeele.set(canal.id, r.canal);
        if (r.novo === false) rel.jaExistiam[tipo] += 1;
        else rel.criados[tipo] += 1;
      }

      if (!e.mensagens) return;

      // ---- mensagens ----
      const contexto = {
        rel,
        e,
        pessoas: new Map(),
        canaisPorId: new Map(lido.canais.map((c) => [c.id, c.name])),
        cargosPorId: new Map(lido.cargos.map((c) => [c.id, c.name])),
      };
      for (const canal of plano.textos) {
        const destino = canalSeele.get(canal.id);
        if (destino == null) continue;
        await importarCanal(canal, destino, contexto);
      }
    }

    /** A pessoa importada de um autor do Discord (com cache por rodada). */
    async function pessoaDe(autor, ctx) {
      const id = String(autor.id);
      if (ctx.pessoas.has(id)) return ctx.pessoas.get(id);
      const nome = nomeQueCabe(autor.global_name || autor.username, TETO_DO_NOME_DA_PESSOA, "alguém");
      const figura = autor.avatar ? `${cdn}/avatars/${id}/${autor.avatar}.png` : null;
      const r = await verbo("pessoa", { origem: `discord:${id}`, nome, figura });
      if (r.novo === false) ctx.rel.jaExistiam.pessoas += 1;
      else ctx.rel.criados.pessoas += 1;
      if (figura && r.figura === "sem") {
        ctx.rel.anotar("figura", "Fotos de perfil", "não vieram (não era PNG, ou passava do tamanho que o SEELE aceita)", nome);
      }
      ctx.pessoas.set(id, r.pessoa);
      return r.pessoa;
    }

    async function importarCanal(canal, destino, ctx) {
      const { rel, e } = ctx;
      const linha = { id: canal.id, nome: canal.nomeNoDiscord, gravadas: 0, jaEstavam: 0 };
      rel.porCanal.push(linha);

      // As fixadas: o campo `pinned` de cada mensagem, mais a lista do canal.
      const fixadas = new Set();
      try {
        const pins = await pedir(`/channels/${canal.id}/pins`);
        if (Array.isArray(pins)) for (const m of pins) fixadas.add(String(m.id));
      } catch (falha) {
        if (!(falha instanceof Parada) || (falha.motivo !== "sem-acesso" && falha.motivo !== "nao-existe")) throw falha;
      }

      let after = await inicioDoCanal(canal.id, e);
      let paginas = 0;
      for (;;) {
        let p;
        try {
          p = await pagina(canal.id, after);
        } catch (falha) {
          if (falha instanceof Parada && falha.motivo === "sem-acesso") {
            rel.anotar("canal-sem-acesso", "Canais que o robô não consegue ler", "dê ao robô a permissão «Ver canal» e «Ler histórico de mensagens» nesse canal e rode de novo", canal.nomeNoDiscord);
            return;
          }
          throw falha;
        }
        if (p.mensagens.length === 0) break;
        paginas += 1;

        const saida = new Saida(destino, linha, rel, verbo);
        for (const m of p.mensagens) {
          await traduzir(m, destino, saida, ctx, fixadas);
        }
        await saida.esvaziar();

        after = p.mensagens[p.mensagens.length - 1].id;
        // **Depois** de gravada a página inteira: cair antes disto repete a
        // página, e o servidor responde «já estava» ao que já entrou.
        await gravarEstado(`canal-${canal.id}`, after);
        progresso({ fase: "mensagens", canal: canal.id, nome: canal.nomeNoDiscord, paginas, gravadas: linha.gravadas, jaEstavam: linha.jaEstavam });
        if (p.mensagens.length < p.limite) break;
      }
    }

    /** Uma mensagem do Discord, em uma ou mais saídas para o SEELE. */
    async function traduzir(m, destino, saida, ctx, fixadas) {
      const { rel, e } = ctx;
      const tipo = Number(m.type);
      if (tipo !== 0 && tipo !== 19) {
        rel.anotar("sistema", "Mensagens automáticas do Discord", "avisos de entrada, de fixação e outros que o próprio Discord escreve ficam de fora", null);
        return;
      }
      const segundos = segundosDoSnowflake(m.id);
      if (segundos < DATA_MINIMA || segundos > Math.floor(agora() / 1000) + 86400) {
        rel.anotar("data", "Mensagens com data estranha", "a data delas está fora do que o SEELE aceita", null);
        return;
      }
      const autor = await pessoaDe(m.author ?? { id: "0", username: "alguém" }, ctx);
      const origem = `discord:${m.id}`;

      // O corpo: a citação, o texto, e o que vira texto.
      const linhas = [];
      let cita = null;
      if (tipo === 19) {
        const ref = m.referenced_message;
        if (m.message_reference?.message_id) cita = `discord:${m.message_reference.message_id}`;
        if (ref) {
          const quem = ref.author?.global_name || ref.author?.username || "alguém";
          const comeco = cortarEmBytes(trocarMencoes(String(ref.content ?? ""), ref, ctx).replace(/\s+/g, " ").trim(), 80);
          const reticencias = comeco.length < String(ref.content ?? "").replace(/\s+/g, " ").trim().length ? "…" : "";
          linhas.push(`> ${quem}: ${comeco || "(anexo)"}${reticencias}`);
        } else if (cita) {
          linhas.push("> (resposta a uma mensagem apagada)");
        }
      }
      const texto = trocarMencoes(String(m.content ?? ""), m, ctx);
      if (texto) linhas.push(texto);

      for (const embed of m.embeds ?? []) {
        if (embed.url) {
          if (!texto.includes(embed.url)) linhas.push(embed.title ? `${embed.title}: ${embed.url}` : embed.url);
        } else if (embed.title || embed.description) {
          linhas.push([embed.title, embed.description].filter(Boolean).join(" — "));
          rel.anotar("embed", "Cartões de robô (embeds)", "viraram texto simples: cores, imagens e campos ficam de fora", null);
        }
      }
      for (const fig of m.sticker_items ?? []) {
        linhas.push(`[figurinha: ${fig.name}]`);
        rel.anotar("figurinha", "Figurinhas", "o SEELE não tem figurinhas; ficou o nome delas entre colchetes", fig.name);
      }
      if (m.poll?.question) {
        linhas.push(`Enquete: ${m.poll.question.text ?? ""}`);
        for (const r of m.poll.answers ?? []) linhas.push(`- ${r.poll_media?.text ?? ""}`);
        rel.anotar("enquete", "Enquetes", "viraram texto com a pergunta e as opções; os votos ficam de fora", m.poll.question.text);
      }
      if (Array.isArray(m.reactions) && m.reactions.length > 0) {
        rel.anotar("reacao", "Reações", "o SEELE não tem reações a mensagens", null);
      }
      if (m.pinned || fixadas.has(String(m.id))) {
        linhas.push("(fixada no Discord)");
        rel.anotar("fixada", "Mensagens fixadas", "o SEELE não fixa mensagens; o texto delas ganhou «(fixada no Discord)»", null);
      }

      // Os anexos: o primeiro vai junto do texto; os outros, em mensagens
      // seguintes. Sem a escolha «anexos», ficam os links.
      const anexos = Array.isArray(m.attachments) ? m.attachments : [];
      const links = [];
      const trazer = [];
      for (const a of anexos) {
        if (e.anexos) trazer.push(a);
        else links.push(`[arquivo: ${a.filename}] ${a.url}`);
      }
      if (!e.anexos && anexos.length > 0) {
        rel.anotar("anexo-escolha", "Anexos", "não foram trazidos (escolha da importação); ficou o link do Discord, que expira", null);
      }
      if (links.length) linhas.push(...links);

      let corpo = linhas.join("\n");
      if (!corpo && trazer.length === 0) {
        rel.anotar("vazia", "Mensagens vazias", "não sobrou nada que o SEELE consiga mostrar", null);
        return;
      }
      const partes = partirEmBytes(corpo, TETO_DO_CORPO);
      if (partes.length > 1) {
        rel.anotar("longa", "Mensagens longas", "passavam de 4 KiB e foram divididas em partes seguidas", null);
      }
      const base = { autor, emSegundos: segundos };
      const mensagemDe = (orig, texto, citaDaParte) => ({ origem: orig, ...base, corpo: texto, cita: citaDaParte });

      const nomeDaParte = (i) => (i === 0 ? origem : `${origem}:p${i + 1}`);
      if (trazer.length > 0) {
        await saida.anexo(mensagemDe(origem, partes[0], cita), trazer[0]);
      } else {
        await saida.texto(mensagemDe(origem, partes[0], cita));
      }
      for (let i = 1; i < partes.length; i++) await saida.texto(mensagemDe(nomeDaParte(i), partes[i], null));
      for (let i = 1; i < trazer.length; i++) {
        await saida.anexo(mensagemDe(`${origem}:${i + 1}`, "", null), trazer[i]);
      }
    }

    /** `<@id>`, `<#id>`, `<@&id>` e `<:emoji:id>` como alguém leria. */
    function trocarMencoes(texto, m, ctx) {
      const pessoas = new Map((m.mentions ?? []).map((u) => [String(u.id), u.global_name || u.username]));
      return texto
        .replace(/<@!?(\d+)>/g, (_, id) => `@${pessoas.get(id) ?? "alguém"}`)
        .replace(/<@&(\d+)>/g, (_, id) => `@${ctx.cargosPorId.get(id) ?? "cargo"}`)
        .replace(/<#(\d+)>/g, (_, id) => `#${ctx.canaisPorId.get(id) ?? "canal"}`)
        .replace(/<a?:(\w+):\d+>/g, (_, nome) => `:${nome}:`);
    }

    return { robo, servidores, ler, previa, importar, planejar };
  }

  /**
   * A saída de uma página: junta as mensagens de texto em pedaços que caibam
   * (até 32 e até 10 KiB de JSON) e manda cada anexo na sua vez, **na ordem**:
   * um anexo esvazia o que está esperando antes de ir, para que a citação de
   * uma mensagem posterior ache a anterior já gravada.
   */
  class Saida {
    constructor(canal, linha, rel, verbo) {
      this.canal = canal;
      this.linha = linha;
      this.rel = rel;
      this.verbo = verbo;
      this.fila = [];
      this.bytes = bytesUtf8(JSON.stringify({ canal, mensagens: [] }));
      this.vazio = this.bytes;
    }

    /** Põe uma mensagem na fila; manda a fila antes, se ela não couber. */
    async texto(mensagem) {
      const tamanho = bytesUtf8(JSON.stringify(mensagem)) + 1;
      if (this.fila.length >= TETO_DO_LOTE || (this.fila.length > 0 && this.bytes + tamanho > TETO_DO_PEDACO)) {
        await this.esvaziar();
      }
      this.fila.push(mensagem);
      this.bytes += tamanho;
    }

    /** Manda o que está na fila, num pedido só. */
    async esvaziar() {
      const mensagens = this.fila.splice(0);
      this.bytes = this.vazio;
      if (mensagens.length === 0) return;
      const r = await this.verbo("historico", { canal: this.canal, mensagens });
      const gravadas = Number(r.gravadas ?? 0);
      const jaEstavam = Number(r.jaEstavam ?? r.ja_estavam ?? 0);
      this.linha.gravadas += gravadas;
      this.linha.jaEstavam += jaEstavam;
      this.rel.criados.mensagens += gravadas;
      this.rel.jaExistiam.mensagens += jaEstavam;
    }

    /** Uma mensagem com arquivo: esvazia a fila antes, para manter a ordem. */
    async anexo(mensagem, a) {
      await this.esvaziar();
      const r = await this.verbo(
        "anexo",
        { canal: this.canal, mensagem, url: a.url, nome: a.filename, tipo: a.content_type ?? "application/octet-stream", tamanho: Number(a.size) || 0 },
        ["anexo-grande", "rede", "fora-das-origens", "grande-demais"],
      );
      if (r.recusa) {
        // O arquivo não veio: a mensagem vai com o link no lugar dele.
        if (r.recusa === "anexo-grande") {
          this.rel.anotar("anexo-grande", "Anexos grandes demais", "passam do tamanho que este servidor aceita; ficou o link do Discord, que expira", a.filename);
        } else {
          this.rel.anotar("anexo-falhou", "Anexos que não vieram", "o arquivo não baixou; ficou o link do Discord, que expira", a.filename);
        }
        const link = `[arquivo: ${a.filename}] ${a.url}`;
        const corpo = mensagem.corpo ? `${mensagem.corpo}\n${link}` : link;
        await this.texto({ ...mensagem, corpo: cortarEmBytes(corpo, TETO_DO_CORPO) });
        await this.esvaziar();
        return;
      }
      // A mensagem com arquivo é uma mensagem, e um anexo.
      if (r.novo === false) {
        this.linha.jaEstavam += 1;
        this.rel.jaExistiam.mensagens += 1;
        this.rel.jaExistiam.anexos += 1;
      } else {
        this.linha.gravadas += 1;
        this.rel.criados.mensagens += 1;
        this.rel.criados.anexos += 1;
      }
    }
  }

  /**
   * O link que convida o robô a um servidor do Discord: só «Ver canais» e
   * «Ler histórico de mensagens» (66560), nada de escrever nem moderar.
   */
  function linkDeConvite(idDoRobo) {
    return `https://discord.com/oauth2/authorize?client_id=${encodeURIComponent(idDoRobo)}&scope=bot&permissions=66560`;
  }

  return {
    criarImportador,
    linkDeConvite,
    planejar,
    mapearPermissoes,
    relatorioEmLinhas,
    fraseDaParada,
    motivoDaRecusa,
    bytesUtf8,
    cortarEmBytes,
    partirEmBytes,
    segundosDoSnowflake,
    snowflakeDaData,
    API_DO_DISCORD,
    CDN_DO_DISCORD,
  };
})();

if (typeof module !== "undefined" && module.exports) module.exports = ImportadorDoDiscord;
// ---- fim do importador.js ----

const EU = "seele/importar-do-discord";
const PAGINA = "importar-discord";
const ACAO_DE_ABRIR = "abrir-importador";
const CHAVE = "discord";
const PORTAL = "https://discord.com/developers/applications";
/** Quantos canais a lista de escolha mostra por vez (o teto de 12 KiB por desenho). */
const CANAIS_POR_VEZ = 20;
/** Quanto texto o relatório põe na página de uma vez, em bytes. */
const TETO_DO_RELATORIO = 7 * 1024;

const ui = {
  tela: "inicio", // inicio | guia | servidores | escolhas | previa | importando | relatorio
  aviso: "",
  ocupado: false,
  pagina: null,
  dono: null,
  cego: false,
  robo: null,
  servidores: [],
  servidor: "",
  lido: null,
  retomada: false,
  escolhas: { cargos: true, canais: true, mensagens: true, anexos: true, nomeDaCategoria: false, desde: "", quais: null },
  canaisVistos: 0,
  previa: null,
  progresso: { fase: "", nome: "", porCanal: {} },
  relatorio: null,
};

const temImportar = () => typeof SeeleUI !== "undefined" && SeeleUI.importar != null;

/** O importador, com as funções do produto. */
const importador = ImportadorDoDiscord.criarImportador({
  buscar: (pedido) => SeeleUI.importar.buscar(pedido),
  seele: {
    cargo: (a) => SeeleUI.importar.cargo(a),
    canal: (a) => SeeleUI.importar.canal(a),
    pessoa: (a) => SeeleUI.importar.pessoa(a),
    historico: (a) => SeeleUI.importar.historico(a),
    anexo: (a) => SeeleUI.importar.anexo(a),
    estado: {
      ler: (chave) => SeeleUI.importar.estado.ler(chave),
      gravar: (chave, texto) => SeeleUI.importar.estado.gravar(chave, texto),
    },
  },
  chave: CHAVE,
  aoProgresso: (p) => aoProgresso(p),
});

// ------------------------------------------------------------------ apoio

/** Uma falha qualquer como frase para a tela. */
function frase(falha) {
  if (falha && falha.motivo) return ImportadorDoDiscord.fraseDaParada(falha.motivo, falha.detalhe);
  const texto = String(falha?.message ?? falha ?? "");
  if (texto === "recusado") return "Tudo bem: nada foi importado. Dá para voltar aqui quando quiser.";
  if (texto === "so-o-dono") return ImportadorDoDiscord.fraseDaParada("so-o-dono");
  return texto ? `Algo deu errado: ${texto}` : "Algo deu errado.";
}

/** Roda um passo com a página ocupada, e diz a falha em vez de engoli-la. */
async function passo(fn) {
  if (ui.ocupado) return;
  ui.ocupado = true;
  ui.aviso = "";
  await desenhar();
  try {
    await fn();
  } catch (falha) {
    ui.aviso = frase(falha);
  } finally {
    ui.ocupado = false;
    await desenhar();
  }
}

/** «dd/mm/aaaa» em milissegundos (meia-noite UTC), ou `null` para vazio; `NaN` se inválida. */
function lerData(texto) {
  const t = String(texto ?? "").trim();
  if (!t) return null;
  const m = /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/.exec(t);
  if (!m) return NaN;
  const [d, mes, a] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const ms = Date.UTC(a, mes - 1, d);
  const data = new Date(ms);
  if (data.getUTCDate() !== d || data.getUTCMonth() !== mes - 1) return NaN;
  return ms;
}

const plural = (n, um, varios) => `${n} ${n === 1 ? um : varios}`;

/** Uma barra de progresso feita de texto (a página não tem forma própria para isso). */
function barra(feitas, total) {
  if (!total) return "";
  const parte = Math.max(0, Math.min(1, feitas / total));
  const cheias = Math.round(parte * 12);
  return `${"▰".repeat(cheias)}${"▱".repeat(12 - cheias)} ${Math.round(parte * 100)}%`;
}

/** Corta uma lista de linhas para caber na página. */
function linhasQueCabem(linhas, teto) {
  const saida = [];
  let usados = 0;
  for (const linha of linhas) {
    const n = ImportadorDoDiscord.bytesUtf8(linha);
    if (usados + n > teto) {
      saida.push(`… e mais ${plural(linhas.length - saida.length, "linha", "linhas")}.`);
      break;
    }
    usados += n;
    saida.push(linha);
  }
  return saida;
}

const texto = (chave, dentro) => ({ forma: "texto", chave, dentro });
const botao = (chave, dentro, desligado = false) => ({ forma: "botao", chave, dentro, desligado: desligado || ui.ocupado });

// --------------------------------------------------------------- as telas

/** O passo a passo para criar o robô, sem jargão. */
function telaDoGuia() {
  const convite = ui.robo?.id ? ImportadorDoDiscord.linkDeConvite(ui.robo.id) : "";
  const passos = [
    "Abra o portal de desenvolvedores do Discord (botão abaixo) e entre com a sua conta do Discord.",
    "Clique em «New Application», dê um nome ao robô (por exemplo, «Mudança para o SEELE»), aceite os termos e confirme.",
    "No menu da esquerda, abra «Bot».",
    "Desça até «Message Content Intent», ligue e clique em «Save Changes». Sem isso, o robô enxerga as mensagens, mas sem o texto delas.",
    "Ainda em «Bot», clique em «Reset Token», confirme e copie a chave que aparece. Ela funciona como uma senha: não mande a ninguém.",
    "Volte aqui, aperte COLAR A CHAVE DO ROBÔ e cole. Ela fica guardada só neste computador; nem o servidor do SEELE a recebe.",
    "Convide o robô para o seu servidor do Discord pelo link que aparece aqui depois de colar a chave. Ele só pede para ver os canais e ler o histórico de mensagens.",
    "Pronto: escolha o servidor do Discord e o que trazer.",
  ];
  return [
    { forma: "titulo", chave: "t", dentro: "COMO CRIAR O ROBÔ DO DISCORD" },
    texto("intro", "Para ler o seu servidor do Discord, o SEELE usa um robô que você mesmo cria, em uns cinco minutos. Só quem administra o servidor do Discord consegue convidar o robô."),
    { forma: "lista", chave: "passos", dentro: passos.map((p, i) => ({ forma: "item", chave: `p${i}`, dentro: `${i + 1}. ${p}` })) },
    { forma: "link", chave: "portal", endereco: PORTAL, dentro: "ABRIR O PORTAL DO DISCORD" },
    convite
      ? { forma: "link", chave: "convite", endereco: convite, dentro: "CONVIDAR O ROBÔ PARA UM SERVIDOR" }
      : texto("sem-convite", "O link de convite aparece aqui depois que você cola a chave do robô."),
    texto("manual", "Prefere montar o convite à mão? No portal, em «OAuth2», marque «bot» e, em permissões, só «View Channels» e «Read Message History»."),
    { forma: "acoes", chave: "a", dentro: [botao("colar-chave", "COLAR A CHAVE DO ROBÔ"), botao("voltar", "VOLTAR")] },
  ];
}

function telaDeInicio() {
  const nos = [
    { forma: "titulo", chave: "t", dentro: "IMPORTAR DO DISCORD" },
    texto("o-que", "Traz para este servidor os cargos, os canais, as salas de voz e as mensagens antigas de um servidor do Discord, com os arquivos anexados."),
    texto("como", "As mensagens antigas entram no histórico de cada canal sem avisar ninguém. Quem escreveu no Discord aparece com o nome de lá e a marca «Discord»."),
  ];
  if (!temImportar()) {
    nos.push(texto("sem", "Esta versão do SEELE não tem a importação. Atualize o app para usar este mod."));
    return nos;
  }
  if (ui.dono === false) {
    nos.push(texto("nao-dono", "Só o proprietário deste servidor pode importar. Peça a quem é dono dele."));
    return nos;
  }
  if (ui.cego) {
    nos.push(texto("cego", "Este servidor guarda tudo cifrado: as mensagens são cifradas neste computador antes de sair, como as que você escreve."));
  }
  const acoes = ui.semChave
    ? [botao("colar-chave", "COLAR A CHAVE DO ROBÔ"), botao("guia", "COMO CRIAR O ROBÔ")]
    : [botao("comecar", "COMEÇAR"), botao("guia", "COMO CRIAR O ROBÔ")];
  nos.push({ forma: "acoes", chave: "a", dentro: acoes });
  return nos;
}

function telaDosServidores() {
  const nos = [{ forma: "titulo", chave: "t", dentro: "QUAL SERVIDOR DO DISCORD?" }];
  if (ui.robo?.nome) nos.push(texto("robo", `Robô: ${ui.robo.nome}.`));
  if (ui.servidores.length === 0) {
    nos.push(texto("vazio", "O robô ainda não está em nenhum servidor do Discord. Convide o robô e depois aperte PROCURAR DE NOVO."));
  } else {
    nos.push({
      forma: "escolha",
      chave: "servidor",
      rotulo: "SERVIDOR",
      valor: ui.servidor,
      opcoes: ui.servidores.map((s) => ({ valor: s.id, dentro: s.nome })),
    });
  }
  if (ui.robo?.id) {
    nos.push({ forma: "link", chave: "convite", endereco: ImportadorDoDiscord.linkDeConvite(ui.robo.id), dentro: "CONVIDAR O ROBÔ PARA OUTRO SERVIDOR" });
  }
  nos.push({
    forma: "acoes",
    chave: "a",
    dentro: [
      botao("escolher-servidor", "CONTINUAR", ui.servidores.length === 0 || !ui.servidor),
      botao("procurar", "PROCURAR DE NOVO"),
      botao("trocar-chave", "TROCAR A CHAVE"),
      botao("guia", "COMO CRIAR O ROBÔ"),
    ],
  });
  return nos;
}

/** Os canais que se pode escolher, na ordem do Discord. */
function canaisEscolhiveis() {
  if (!ui.lido) return [];
  return ImportadorDoDiscord.planejar(ui.lido, { ...ui.escolhas, quais: null, cargos: false, canais: true }).canais;
}

function telaDasEscolhas() {
  const e = ui.escolhas;
  const canais = canaisEscolhiveis();
  const inicio = Math.min(ui.canaisVistos, Math.max(0, canais.length - 1));
  const vistos = canais.slice(inicio, inicio + CANAIS_POR_VEZ);
  const marcado = (id) => e.quais == null || e.quais.includes(id);
  const nos = [
    { forma: "titulo", chave: "t", dentro: `O QUE TRAZER DE «${ui.lido?.guilda?.name ?? ""}»` },
  ];
  if (ui.retomada) {
    nos.push(texto("retomada", "Uma importação deste servidor já começou neste computador. Rodar de novo continua de onde parou, sem repetir nada."));
  }
  nos.push(
    { forma: "marca", chave: "op-cargos", rotulo: "Cargos (com as permissões que existem no SEELE)", valor: e.cargos },
    { forma: "marca", chave: "op-canais", rotulo: "Canais de texto e salas de voz", valor: e.canais },
    { forma: "marca", chave: "op-mensagens", rotulo: "Mensagens antigas dos canais de texto", valor: e.mensagens },
    { forma: "marca", chave: "op-anexos", rotulo: "Arquivos anexados às mensagens", valor: e.anexos, desligado: !e.mensagens },
    { forma: "marca", chave: "op-categoria", rotulo: "Pôr o nome da categoria na frente do canal (o SEELE não tem categorias)", valor: e.nomeDaCategoria },
    { forma: "campo", chave: "desde", rotulo: "MENSAGENS DESDE (dd/mm/aaaa; vazio = desde o começo)", valor: e.desde, inicial: e.desde },
  );
  if (e.canais && canais.length > 0) {
    nos.push({ forma: "titulo", chave: "tc", dentro: `CANAIS (${canais.length})` });
    for (const c of vistos) {
      nos.push({ forma: "marca", chave: `canal-${c.id}`, rotulo: `${c.tipo === "voz" ? "voz" : "#"} ${c.nome}`, valor: marcado(c.id) });
    }
    const navegar = [botao("todos", "MARCAR TODOS"), botao("nenhum", "DESMARCAR TODOS")];
    if (inicio > 0) navegar.push(botao("canais-antes", "CANAIS ANTERIORES"));
    if (inicio + CANAIS_POR_VEZ < canais.length) navegar.push(botao("canais-depois", "MAIS CANAIS"));
    nos.push({ forma: "acoes", chave: "nav", dentro: navegar });
  }
  nos.push({ forma: "acoes", chave: "a", dentro: [botao("ver-previa", "VER A PRÉVIA"), botao("voltar-servidores", "VOLTAR")] });
  return nos;
}

function telaDaPrevia() {
  const p = ui.previa;
  const nos = [{ forma: "titulo", chave: "t", dentro: "PRÉVIA" }];
  nos.push(texto("contas", `Vai criar ${plural(p.cargos, "cargo", "cargos")}, ${plural(p.canais, "canal de texto", "canais de texto")} e ${plural(p.salas, "sala de voz", "salas de voz")}.`));
  if (p.mensagens.length > 0) {
    const linhas = p.mensagens.map((m) =>
      m.semAcesso
        ? `#${m.nome}: o robô não consegue ler este canal`
        : `#${m.nome}: ${m.mais ? "mais de " : ""}${plural(m.quantas, "mensagem", "mensagens")}`,
    );
    nos.push({ forma: "lista", chave: "msgs", dentro: linhasQueCabem(linhas, 3000).map((l, i) => ({ forma: "item", chave: `m${i}`, dentro: l })) });
    nos.push(texto("aviso-msgs", "As mensagens antigas entram no histórico sem avisar ninguém. Canais com muitas mensagens levam um tempo: o Discord deixa ler aos poucos."));
  }
  if (p.deFora.length > 0) {
    nos.push({ forma: "titulo", chave: "tf", dentro: "O QUE NÃO VEM IGUAL" });
    const linhas = p.deFora.map((i) => `${i.o_que}${i.exemplos.length ? ` (${i.exemplos.join(", ")})` : ""}: ${i.porque}`);
    nos.push({ forma: "lista", chave: "fora", dentro: linhasQueCabem(linhas, 3000).map((l, i) => ({ forma: "item", chave: `f${i}`, dentro: l })) });
  }
  nos.push({ forma: "acoes", chave: "a", dentro: [botao("importar", "IMPORTAR"), botao("voltar-escolhas", "VOLTAR")] });
  return nos;
}

function telaDaImportacao() {
  const pr = ui.progresso;
  const nos = [{ forma: "titulo", chave: "t", dentro: "IMPORTANDO…" }];
  nos.push(texto("fase", pr.fase === "cargos" ? `Cargo: ${pr.nome}` : pr.fase === "canais" ? `Canal: ${pr.nome}` : pr.nome ? `#${pr.nome}` : "Começando…"));
  const totais = new Map((ui.previa?.mensagens ?? []).map((m) => [m.canal, m]));
  const linhas = Object.entries(pr.porCanal).map(([id, c]) => {
    const total = totais.get(id);
    const feitas = c.gravadas + c.jaEstavam;
    const de = total && !total.mais ? ` de ${total.quantas}` : "";
    return `#${c.nome}  ${total && !total.mais ? barra(feitas, total.quantas) : ""}  ${feitas}${de}`;
  });
  nos.push({ forma: "lista", chave: "canais", dentro: linhasQueCabem(linhas.slice(-25), 4000).map((l, i) => ({ forma: "item", chave: `c${i}`, dentro: l })) });
  nos.push(texto("pode", "Pode deixar esta página e voltar depois: a importação segue enquanto o SEELE estiver aberto. Se fechar o app, rode de novo e ela continua de onde parou."));
  return nos;
}

function telaDoRelatorio() {
  const linhas = linhasQueCabem(ImportadorDoDiscord.relatorioEmLinhas(ui.relatorio), TETO_DO_RELATORIO);
  const nos = [{ forma: "titulo", chave: "t", dentro: ui.relatorio.parou ? "A IMPORTAÇÃO PAROU" : "IMPORTAÇÃO CONCLUÍDA" }];
  linhas.forEach((l, i) => nos.push(texto(`r${i}`, l)));
  const acoes = [];
  if (ui.relatorio.parou) acoes.push(botao("importar", "CONTINUAR DE ONDE PAROU"));
  else acoes.push(botao("importar", "IMPORTAR O QUE CHEGOU DEPOIS"));
  acoes.push(botao("voltar-servidores", "OUTRO SERVIDOR"), botao("fechar", "FECHAR"));
  nos.push({ forma: "acoes", chave: "a", dentro: acoes });
  return nos;
}

/** A página inteira, declarada a cada vez (o produto reconcilia por chave). */
async function desenhar() {
  if (!ui.pagina) return;
  const telas = {
    inicio: telaDeInicio,
    guia: telaDoGuia,
    servidores: telaDosServidores,
    escolhas: telaDasEscolhas,
    previa: telaDaPrevia,
    importando: telaDaImportacao,
    relatorio: telaDoRelatorio,
  };
  const nos = (telas[ui.tela] ?? telaDeInicio)();
  if (ui.ocupado && ui.tela !== "importando") nos.push(texto("ocupado", "Um momento…"));
  if (ui.aviso) nos.push(texto("aviso", ui.aviso));
  try {
    await ui.pagina.montar(nos);
  } catch (falha) {
    // A página não coube, ou sumiu: o aviso curto ainda chega.
    try {
      await SeeleUI.superficies.avisar(`Importar do Discord: ${String(falha?.message ?? falha)}`, "normal");
    } catch (_) {
      /* sem tela para avisar */
    }
  }
}

// ------------------------------------------------------------- os passos

async function abrir() {
  if (!ui.pagina) {
    ui.pagina = await SeeleUI.superficies.criar({ id: PAGINA, tipo: "pagina", titulo: "Importar do Discord" });
  }
  if (temImportar() && ui.dono == null) {
    try {
      const d = await SeeleUI.importar.dono();
      ui.dono = d?.dono === true;
      ui.cego = d?.cego === true;
    } catch (_) {
      ui.dono = null;
    }
  }
  await desenhar();
  await ui.pagina.mostrar();
}

/** O pedido da janela da chave, do produto. */
function pedirAChave() {
  return SeeleUI.importar.chave.pedir({
    nome: CHAVE,
    titulo: "Chave do robô do Discord",
    explicacao: "Cole a chave que o Discord mostrou em «Bot» › «Reset Token». Ela fica guardada só neste computador e é usada só para ler o seu servidor do Discord.",
  });
}

/**
 * O aceite, a chave e a lista de servidores.
 *
 * **O aceite chega já pedido** (`aceite`, a promessa): o clique em COMEÇAR o
 * chama na mesma volta do ouvinte, antes de qualquer `await`, porque a casca
 * só reabre uma janela recusada com o bilhete daquele clique — e o bilhete
 * acaba na primeira espera. Pela mesma razão, a chave recusada antes volta
 * pelo botão COLAR A CHAVE DO ROBÔ (`colarAChave`), e não daqui.
 */
async function comecar(aceite) {
  // 1. O aceite é a tela do produto: ela diz o que este mod vai fazer.
  await aceite;
  // 2. A chave: se ainda não há, a janela do produto pede (a primeira vez
  // abre sem clique; depois de um «agora não», só pelo botão).
  let tem = await SeeleUI.importar.chave.tem(CHAVE);
  if (tem && typeof tem === "object") tem = tem.tem === true;
  if (!tem) {
    let r = null;
    try {
      r = await pedirAChave();
    } catch (falha) {
      if (motivoDe(falha) !== "fora-de-um-clique") throw falha;
    }
    if (!r || r.guardada !== true) {
      semAChave();
      return;
    }
  }
  await procurar();
}

/** A chave pedida de dentro do clique (`pedido`, já em voo). */
async function colarAChave(pedido) {
  const r = await pedido;
  if (!r || r.guardada !== true) {
    semAChave();
    return;
  }
  await procurar();
}

function semAChave() {
  ui.aviso = "Sem a chave do robô não dá para ler o Discord. Aperte COLAR A CHAVE DO ROBÔ quando tiver a chave, ou veja o passo a passo.";
  ui.semChave = true;
}

/** O nome da recusa, venha ela como `{ erro }`, `{ Recusado }` ou `Error`. */
function motivoDe(falha) {
  const r = falha?.Recusado ?? falha?.recusado ?? falha;
  return String(r?.motivo ?? r?.erro ?? r?.message ?? r ?? "");
}

async function procurar() {
  ui.semChave = false;
  ui.robo = await importador.robo();
  ui.servidores = await importador.servidores();
  if (!ui.servidores.some((s) => s.id === ui.servidor)) ui.servidor = ui.servidores[0]?.id ?? "";
  ui.tela = "servidores";
}

async function trocarChave() {
  await SeeleUI.importar.chave.esquecer(CHAVE);
  ui.robo = null;
  ui.servidores = [];
  semAChave();
  ui.aviso = "A chave antiga foi esquecida. Aperte COLAR A CHAVE DO ROBÔ para colar a nova.";
}

async function escolherServidor() {
  if (!ui.servidor) return;
  ui.lido = await importador.ler(ui.servidor);
  ui.canaisVistos = 0;
  ui.retomada = false;
  // As escolhas da última vez, se foram para este servidor.
  try {
    const guardadas = await SeeleUI.importar.estado.ler("escolhas");
    const e = guardadas ? JSON.parse(guardadas) : null;
    if (e && e.guilda === ui.servidor) {
      ui.retomada = true;
      ui.escolhas = {
        cargos: e.cargos !== false,
        canais: e.canais !== false,
        mensagens: e.mensagens !== false,
        anexos: e.anexos !== false,
        nomeDaCategoria: e.nomeDaCategoria === true,
        desde: e.desde != null ? dataEmTexto(e.desde) : "",
        quais: Array.isArray(e.quais) ? e.quais : null,
      };
    }
  } catch (_) {
    /* sem escolhas guardadas */
  }
  ui.tela = "escolhas";
}

function dataEmTexto(ms) {
  const d = new Date(ms);
  const dois = (n) => String(n).padStart(2, "0");
  return `${dois(d.getUTCDate())}/${dois(d.getUTCMonth() + 1)}/${d.getUTCFullYear()}`;
}

/** As escolhas da tela, no formato do importador; lança se a data não serve. */
function escolhasParaOImportador() {
  const desde = lerData(ui.escolhas.desde);
  if (Number.isNaN(desde)) throw new Error("A data precisa ser no formato dd/mm/aaaa, por exemplo 01/01/2024.");
  return { ...ui.escolhas, desde };
}

async function verPrevia() {
  const escolhas = escolhasParaOImportador();
  ui.previa = await importador.previa(ui.lido, escolhas, { tetoDePaginas: 10 });
  ui.tela = "previa";
}

async function importar() {
  const escolhas = escolhasParaOImportador();
  ui.tela = "importando";
  ui.progresso = { fase: "", nome: "", porCanal: {} };
  await desenhar();
  ui.relatorio = await importador.importar(ui.lido, escolhas);
  ui.tela = "relatorio";
}

/** O progresso, que redesenha só a parte que muda. */
function aoProgresso(p) {
  if (ui.tela !== "importando") return;
  const pr = ui.progresso;
  pr.fase = p.fase;
  pr.nome = p.nome ?? pr.nome;
  if (p.fase === "mensagens") pr.porCanal[p.canal] = { nome: p.nome, gravadas: p.gravadas, jaEstavam: p.jaEstavam };
  desenhar();
}

// ------------------------------------------------------------- os eventos

function marcar(chave, valor) {
  const e = ui.escolhas;
  const mapa = { "op-cargos": "cargos", "op-canais": "canais", "op-mensagens": "mensagens", "op-anexos": "anexos", "op-categoria": "nomeDaCategoria" };
  if (mapa[chave]) {
    e[mapa[chave]] = valor === true;
  } else if (chave.startsWith("canal-")) {
    const id = chave.slice("canal-".length);
    const todos = canaisEscolhiveis().map((c) => c.id);
    const atuais = new Set(e.quais ?? todos);
    if (valor === true) atuais.add(id);
    else atuais.delete(id);
    e.quais = atuais.size === todos.length ? null : todos.filter((c) => atuais.has(c));
  }
  desenhar();
}

function apertar(chave) {
  if (ui.ocupado && chave !== "fechar") return;
  switch (chave) {
    case "guia":
      ui.tela = "guia";
      ui.aviso = "";
      desenhar();
      break;
    case "voltar":
      ui.tela = ui.servidores.length ? "servidores" : "inicio";
      desenhar();
      break;
    case "comecar": {
      // Na mesma volta do clique, antes de qualquer `await` (ver `comecar`).
      const aceite = SeeleUI.importar.aceite();
      aceite.catch(() => {});
      passo(() => comecar(aceite));
      break;
    }
    case "colar-chave": {
      // Idem: a janela da chave reabre só com o bilhete deste clique.
      const pedido = pedirAChave();
      pedido.catch(() => {});
      passo(() => colarAChave(pedido));
      break;
    }
    case "procurar":
      passo(procurar);
      break;
    case "trocar-chave":
      passo(trocarChave);
      break;
    case "escolher-servidor":
      passo(escolherServidor);
      break;
    case "voltar-servidores":
      ui.tela = "servidores";
      desenhar();
      break;
    case "todos":
      ui.escolhas.quais = null;
      desenhar();
      break;
    case "nenhum":
      ui.escolhas.quais = [];
      desenhar();
      break;
    case "canais-antes":
      ui.canaisVistos = Math.max(0, ui.canaisVistos - CANAIS_POR_VEZ);
      desenhar();
      break;
    case "canais-depois":
      ui.canaisVistos += CANAIS_POR_VEZ;
      desenhar();
      break;
    case "ver-previa":
      passo(verPrevia);
      break;
    case "voltar-escolhas":
      ui.tela = "escolhas";
      desenhar();
      break;
    case "importar":
      passo(importar);
      break;
    case "fechar":
      ui.pagina?.fechar("pedido-do-mod");
      break;
    default:
      break;
  }
}

SeeleUI.aoEvento((evento) => {
  switch (evento.nome) {
    case "acao":
      if (evento.acao === ACAO_DE_ABRIR) abrir().catch((f) => { ui.aviso = frase(f); desenhar(); });
      break;
    case "botao":
      apertar(evento.chave);
      break;
    case "escolha":
      if (evento.chave === "servidor") ui.servidor = String(evento.valor ?? "");
      desenhar();
      break;
    case "marca":
      marcar(String(evento.chave ?? ""), evento.valor);
      break;
    case "campo":
      if (evento.chave === "desde") ui.escolhas.desde = String(evento.valor ?? "");
      break;
    default:
      break;
  }
});

/** A entrada na navegação do servidor: é por ela que o dono abre a página. */
async function subir() {
  const tem = new Set(SeeleUI.capacidades());
  if (!tem.has("contribuicoes")) return;
  await SeeleUI.contribuicoes.registrar({
    ponto: "servidor.navegacao",
    modo: "adicionar",
    alvo: null,
    prioridade: 0,
    rotulo: "Importar do Discord",
    nomeAcessivel: "Importar um servidor do Discord",
    acaoPrincipal: ACAO_DE_ABRIR,
    conteudo: [{ forma: "texto", chave: "c", dentro: "Importar do Discord" }],
  });
}

subir().catch((falha) => {
  SeeleUI.superficies?.avisar?.(`Importar do Discord não subiu: ${String(falha?.message ?? falha)}`, "normal");
});
