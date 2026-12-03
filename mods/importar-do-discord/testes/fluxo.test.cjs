// O `main.js` inteiro, como o motor o carrega (um script só), num `vm` com um
// `SeeleUI` de mentira: a entrada na navegação, o aceite, a chave, a escolha
// do servidor, a prévia, a importação e o relatório — contra o falso Discord.
//
// E o que ele não pode fazer: desenhar mais de 12 KiB de uma vez, ou deixar o
// valor da chave aparecer em qualquer coisa que ele monte ou mande.

"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const { iniciar } = require(path.join(__dirname, "../../../ferramentas/falso-discord/servidor.cjs"));
const { criarBuscar, criarSeele } = require("./apoio.cjs");
const { montado, embutido, MAIN, IMPORTADOR } = require("../montar.cjs");

const TOKEN = "chave-do-robo-que-ninguem-pode-ver";
const FONTE = fs.readFileSync(MAIN, "utf8");
const bytes = (t) => Buffer.byteLength(t, "utf8");

test("o main.js tem o importador.js de agora embutido", () => {
  const importador = fs.readFileSync(IMPORTADOR, "utf8");
  assert.equal(embutido(FONTE), importador.endsWith("\n") ? importador : `${importador}\n`);
  assert.equal(montado(FONTE, importador), FONTE, "rode node mods/importar-do-discord/montar.cjs");
});

test("o manifesto pede o poder importar, só no app, com as três origens", () => {
  const m = JSON.parse(fs.readFileSync(path.join(__dirname, "../mod.json"), "utf8"));
  assert.equal(m.id, "seele/importar-do-discord");
  assert.equal(m.api, 9);
  assert.deepEqual(m.poderes, ["importar"]);
  assert.deepEqual(m.plataformas, ["app"]);
  assert.deepEqual(m.origens, ["discord.com", "cdn.discordapp.com", "media.discordapp.net"]);
  assert.equal(m.client, "cliente/main.js");
  assert.equal(m.server, undefined);
  // E o JS do MOD não tem lugar para o token: nada de Authorization nem «Bot » montado à mão.
  assert.equal(/authorization/i.test(FONTE), false);
  assert.equal(FONTE.includes("`Bot "), false);
});

/** A janela de mentira: o produto, do ponto de vista do MOD. */
function criarJanela({ falso, s, aceite = true, dono = true, chaveJaGuardada = false, respostas = null }) {
  // A regra da casca (base.js, `exigirOCliqueDepoisDeRecusar`): uma janela
  // que a pessoa recusou só reabre com o bilhete do clique, que só existe na
  // mesma volta do ouvinte do `botao`, antes de qualquer `await`.
  let naVolta = false;
  const pedeClique = { aceite: false, chave: false };
  const janela = async (qual, decide) => {
    if (pedeClique[qual] && !naVolta) throw { erro: "fora-de-um-clique" };
    const sim = await decide();
    pedeClique[qual] = !sim;
    return sim;
  };
  // Respostas da pessoa, na ordem: `respostas.aceite = [false, true]` recusa a
  // primeira tela do aceite e aceita a segunda.
  const proxima = (qual, padrao) => (respostas?.[qual]?.length ? respostas[qual].shift() : padrao);
  let ouvinte = null;
  const montagens = [];
  const avisos = [];
  const contribuicoes = [];
  const cofre = { discord: chaveJaGuardada ? TOKEN : null };
  const { buscar } = criarBuscar({ token: TOKEN });
  const deMod = [];

  // O app troca os endereços de verdade pelos do falso, como se fosse a rede.
  const trocar = (url) => url.replace("https://discord.com/api/v10", falso.api).replace("https://cdn.discordapp.com", falso.cdn);
  const registrar = (nome, args) => {
    deMod.push({ nome, args });
    if (bytes(JSON.stringify(args ?? null)) > 12 * 1024) throw new Error(`pedido ${nome} acima de 12 KiB`);
  };

  const punho = {
    async montar(nos) {
      const texto = JSON.stringify(nos);
      if (bytes(texto) > 12 * 1024) throw new Error(`desenho de ${bytes(texto)} bytes`);
      montagens.push(JSON.parse(texto));
    },
    async mostrar() {},
    async fechar() {},
  };

  const SeeleUI = {
    capacidades: () => ["superficies", "contribuicoes", "importar"],
    aoEvento: (fn) => {
      ouvinte = fn;
    },
    superficies: {
      criar: async (d) => {
        assert.equal(d.tipo, "pagina");
        return punho;
      },
      avisar: async (t) => void avisos.push(t),
    },
    contribuicoes: {
      registrar: async (c) => {
        contribuicoes.push(c);
        return { handle: contribuicoes.length };
      },
    },
    importar: {
      dono: async () => ({ dono, cego: false }),
      aceite: async () => {
        const sim = await janela("aceite", async () => proxima("aceite", aceite));
        if (!sim) throw new Error("recusado");
        return { aceito: true };
      },
      chave: {
        // A janela do produto: a pessoa cola, o valor vai ao cofre, e o MOD só sabe que deu certo.
        pedir: async (pedido) => {
          registrar("chave.pedir", pedido);
          const colou = await janela("chave", async () => proxima("chave", true));
          if (!colou) return null;
          cofre[pedido.nome] = TOKEN;
          return { guardada: true };
        },
        tem: async (nome) => cofre[nome] != null,
        esquecer: async (nome) => {
          cofre[nome] = null;
          return null;
        },
      },
      buscar: async (pedido) => {
        registrar("buscar", pedido);
        if (pedido.chave && cofre[pedido.chave] == null) return { erro: "sem-chave" };
        return buscar({ ...pedido, url: trocar(pedido.url) });
      },
      cargo: async (a) => (registrar("cargo", a), s.seele.cargo(a)),
      canal: async (a) => (registrar("canal", a), s.seele.canal(a)),
      pessoa: async (a) => (registrar("pessoa", a), s.seele.pessoa(a)),
      historico: async (a) => (registrar("historico", a), s.seele.historico(a)),
      anexo: async (a) => (registrar("anexo", a), s.seele.anexo(a)),
      estado: {
        ler: async (k) => s.seele.estado.ler(k),
        gravar: async (k, t) => (registrar("estado.gravar", { k, t }), s.seele.estado.gravar(k, t)),
      },
    },
  };

  const contexto = vm.createContext({ SeeleUI, setTimeout, clearTimeout });
  vm.runInContext(FONTE, contexto, { filename: "cliente/main.js" });

  const ultima = () => montagens.at(-1) ?? [];
  const textoDe = (nos) => JSON.stringify(nos);
  const titulo = () => ultima().find((n) => n.forma === "titulo")?.dentro ?? "";
  const ocupado = () => ultima().some((n) => n.chave === "ocupado");
  const aviso = () => ultima().find((n) => n.chave === "aviso")?.dentro ?? "";
  const emitir = (evento) => {
    // O bilhete vale só na parte síncrona do ouvinte.
    naVolta = evento.nome === "botao";
    try {
      return ouvinte(evento);
    } finally {
      naVolta = false;
    }
  };
  async function esperarAte(pred, o_que) {
    const limite = Date.now() + 10000;
    while (!pred()) {
      if (Date.now() > limite) throw new Error(`não chegou: ${o_que}; última tela: ${textoDe(ultima()).slice(0, 600)}`);
      await new Promise((r) => setTimeout(r, 5));
    }
  }
  return { montagens, avisos, contribuicoes, deMod, cofre, ultima, textoDe, titulo, ocupado, aviso, emitir, esperarAte };
}

test("o fluxo inteiro: navegação → aceite → chave → servidor → escolhas → prévia → importação → relatório", async () => {
  const falso = await iniciar({ token: TOKEN, retryAfter: 0.02 });
  const s = criarSeele();
  try {
    const j = criarJanela({ falso, s });
    await j.esperarAte(() => j.contribuicoes.length === 1, "a entrada na navegação");
    assert.equal(j.contribuicoes[0].ponto, "servidor.navegacao");
    assert.equal(j.contribuicoes[0].rotulo, "Importar do Discord");

    j.emitir({ nome: "acao", acao: j.contribuicoes[0].acaoPrincipal });
    await j.esperarAte(() => j.titulo() === "IMPORTAR DO DISCORD", "a página de início");

    // O passo a passo, com o portal e sem link de convite (ainda não há robô).
    j.emitir({ nome: "botao", chave: "guia" });
    await j.esperarAte(() => j.titulo() === "COMO CRIAR O ROBÔ DO DISCORD", "o guia");
    const guia = j.textoDe(j.ultima());
    assert.ok(guia.includes("Message Content Intent"));
    assert.ok(guia.includes("https://discord.com/developers/applications"));
    assert.ok(guia.includes("sem-convite"));

    j.emitir({ nome: "botao", chave: "comecar" });
    await j.esperarAte(() => j.titulo() === "QUAL SERVIDOR DO DISCORD?" && !j.ocupado(), "a lista de servidores");
    assert.equal(j.cofre.discord, TOKEN, "a chave foi pedida pela janela do produto");
    const servidores = j.ultima().find((n) => n.chave === "servidor");
    assert.deepEqual(servidores.opcoes, [{ valor: falso.dados.GUILDA, dentro: "Clube do Café" }]);
    // O convite já sai com o id do robô e só as permissões de leitura.
    const convite = j.ultima().find((n) => n.chave === "convite");
    assert.equal(convite.endereco, `https://discord.com/oauth2/authorize?client_id=${falso.dados.robo.id}&scope=bot&permissions=66560`);

    j.emitir({ nome: "botao", chave: "escolher-servidor" });
    await j.esperarAte(() => j.titulo().startsWith("O QUE TRAZER") && !j.ocupado(), "as escolhas");
    const marcasDeCanal = j.ultima().filter((n) => n.forma === "marca" && n.chave.startsWith("canal-"));
    assert.equal(marcasDeCanal.length, 6, "4 de texto e 2 salas");

    // Uma data que não existe é dita, e não engolida.
    j.emitir({ nome: "campo", chave: "desde", valor: "31/02/2024" });
    j.emitir({ nome: "botao", chave: "ver-previa" });
    await j.esperarAte(() => j.aviso().includes("dd/mm/aaaa"), "a recusa da data");
    j.emitir({ nome: "campo", chave: "desde", valor: "" });
    // Sem a sala «Palco».
    j.emitir({ nome: "marca", chave: `canal-${falso.dados.C.palco}`, valor: false });
    j.emitir({ nome: "botao", chave: "ver-previa" });
    await j.esperarAte(() => j.titulo() === "PRÉVIA" && !j.ocupado(), "a prévia");
    const previa = j.textoDe(j.ultima());
    assert.ok(previa.includes("Vai criar 3 cargos, 4 canais de texto e 1 sala de voz."), previa);
    assert.ok(previa.includes("#geral: 230 mensagens"));
    assert.ok(previa.includes("Threads"));

    j.emitir({ nome: "botao", chave: "importar" });
    await j.esperarAte(() => j.titulo() === "IMPORTAÇÃO CONCLUÍDA", "o relatório");
    assert.ok(j.montagens.some((nos) => nos[0]?.dentro === "IMPORTANDO…" && JSON.stringify(nos).includes("#geral")), "a barra por canal");
    const relatorio = j.textoDe(j.ultima());
    assert.ok(relatorio.includes("Trazidos agora: 3 cargos, 4 canais, 1 sala de voz, 4 pessoas, 235 mensagens, 3 anexos."), relatorio);
    assert.ok(relatorio.includes("Anexos grandes demais"));
    assert.equal(s.mensagens.size, 235);
    assert.equal([...s.canais.values()].some((c) => c.nome === "Palco"), false);

    // Nada coube mal, e a chave não apareceu em lugar nenhum que o MOD tocou.
    assert.deepEqual(j.avisos, []);
    const tudo = JSON.stringify([j.montagens, j.deMod, s.chamadas, [...s.estado.entries()]]);
    assert.equal(tudo.includes(TOKEN), false);

    // Abrir de novo e escolher o mesmo servidor diz que a importação já começou.
    j.emitir({ nome: "botao", chave: "voltar-servidores" });
    await j.esperarAte(() => j.titulo() === "QUAL SERVIDOR DO DISCORD?", "de volta aos servidores");
    j.emitir({ nome: "botao", chave: "escolher-servidor" });
    await j.esperarAte(() => j.titulo().startsWith("O QUE TRAZER") && !j.ocupado(), "as escolhas de novo");
    assert.ok(j.ultima().some((n) => n.chave === "retomada"));
    const palco = j.ultima().find((n) => n.chave === `canal-${falso.dados.C.palco}`);
    assert.equal(palco.valor, false, "a escolha da última vez voltou");
  } finally {
    await falso.fechar();
  }
});

test("o aceite recusado não importa nada, e diz isso", async () => {
  const falso = await iniciar({ token: TOKEN });
  const s = criarSeele();
  try {
    const j = criarJanela({ falso, s, aceite: false });
    await j.esperarAte(() => j.contribuicoes.length === 1, "a entrada");
    j.emitir({ nome: "acao", acao: "abrir-importador" });
    await j.esperarAte(() => j.titulo() === "IMPORTAR DO DISCORD", "o início");
    j.emitir({ nome: "botao", chave: "comecar" });
    await j.esperarAte(() => j.aviso().includes("nada foi importado"), "a frase da recusa");
    assert.equal(j.cofre.discord, null, "nem a chave foi pedida");
    assert.equal(falso.pedidos.length, 0);
    assert.equal(s.chamadas.length, 0);
  } finally {
    await falso.fechar();
  }
});

test("depois de um «agora não», o aceite e a chave reabrem pelo clique (o bilhete da volta)", async () => {
  const falso = await iniciar({ token: TOKEN });
  try {
    const j = criarJanela({ falso, s: criarSeele(), respostas: { aceite: [false, true], chave: [false, true] } });
    await j.esperarAte(() => j.contribuicoes.length === 1, "a entrada");
    j.emitir({ nome: "acao", acao: "abrir-importador" });
    await j.esperarAte(() => j.titulo() === "IMPORTAR DO DISCORD", "o início");
    // 1. Recusa o aceite; o segundo COMEÇAR reabre, porque o MOD o chama na volta do clique.
    j.emitir({ nome: "botao", chave: "comecar" });
    await j.esperarAte(() => j.aviso().includes("nada foi importado"), "a frase da recusa");
    await j.esperarAte(() => !j.ocupado(), "o fim do passo");
    j.emitir({ nome: "botao", chave: "comecar" });
    // 2. Aceita, e a primeira janela da chave (sem clique) a pessoa fecha sem colar.
    await j.esperarAte(() => j.aviso().includes("COLAR A CHAVE DO ROBÔ"), "o aviso sem a chave");
    await j.esperarAte(() => !j.ocupado(), "o fim do passo");
    assert.ok(j.textoDe(j.ultima()).includes("\"colar-chave\""), "o botão de colar a chave");
    // 3. O botão reabre a janela da chave, com o bilhete do clique.
    j.emitir({ nome: "botao", chave: "colar-chave" });
    await j.esperarAte(() => j.cofre.discord === TOKEN, "a chave guardada");
    await j.esperarAte(() => j.titulo() === "QUAL SERVIDOR DO DISCORD?", "a lista de servidores");
  } finally {
    await falso.fechar();
  }
});

test("quem não é o proprietário vê a frase, e não o botão", async () => {
  const falso = await iniciar({ token: TOKEN });
  try {
    const j = criarJanela({ falso, s: criarSeele(), dono: false });
    await j.esperarAte(() => j.contribuicoes.length === 1, "a entrada");
    j.emitir({ nome: "acao", acao: "abrir-importador" });
    await j.esperarAte(() => j.titulo() === "IMPORTAR DO DISCORD", "o início");
    const tela = j.textoDe(j.ultima());
    assert.ok(tela.includes("Só o proprietário deste servidor pode importar"));
    assert.equal(tela.includes("\"comecar\""), false);
  } finally {
    await falso.fechar();
  }
});
