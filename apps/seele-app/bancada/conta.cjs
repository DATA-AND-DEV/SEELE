// **CONFIGURAÇÕES › CONTA, no app** (desenho da conta; plano alcance e conta,
// C3), com o HTML, o CSS e o JS reais; só a ponte nativa é simulada, com a
// forma que o Rust devolve (`conta.rs`: `TelaDaConta`, `Entrada`, `FraseNaTela`).
// O caminho de verdade, contra o `seele-contas` de pé, é o de
// `crates/seele-core/tests/conta_no_aparelho.rs`; esta prende a tela.
//
// # O que ela prende
//
//  1. **A seção abre** pela lista de CONFIGURAÇÕES, sem conta: a frase diz que
//     o PC funciona como sempre, o texto da LGPD e o aviso da frase (item 7 do
//     desenho, com as palavras dele) estão à vista; aparelhos e servidores não.
//  2. **Criar**: o e-mail e a senha vão ao `conta_criar`, o campo da senha se
//     esvazia, e a tela pede o link de confirmação.
//  3. **A recusa** volta pelo código e vira a frase de `frases.js`.
//  4. **Confirmar e entrar**: o link vai ao `conta_confirmar_email`; entrar com
//     outro aparelho aberto mostra o aviso da decisão M; os servidores da conta
//     aparecem com «hospedado no PC X»; os aparelhos, com ENCERRAR.
//  5. **A frase**: só sob pedido, uma casa por palavra, na ordem; a confirmação pede
//     as posições que o Rust sorteou; errada diz que não confere, certa diz
//     que confere e a frase sai da tela.
//  6. **Sair** volta a «sem conta» sem trocar de pessoa.
//  7. **Entrar sendo outra pessoa**: nada muda até TROCAR; a tela mostra os dois
//     códigos e os hospedados que passam; TROCAR chama `conta_confirmar_troca`
//     e a identidade antiga aparece em IDENTIDADES GUARDADAS, com a frase dela.
//  8. **Recuperar pela frase**: sugere a palavra da lista enquanto digita, e o
//     campo se esvazia ao pedir.
//  9. **Remover a identidade** pergunta antes, pela caixa de confirmação.
// 10. Nada estoura no console da página.
//
// Rodar:  node apps/seele-app/bancada/conta.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;

/** A ponte nativa de mentira: a conta deste PC, e cada pedido anotado. */
function ponteDaConta() {
  const PALAVRAS = Array.from({ length: 24 }, (_, i) => `palavra${i + 1}`);
  const mundo = {
    pedidos: [],
    codigo: "AAAA-BBBB-CCCC-DDDD",
    estado: {
      url: "https://contas.seele.sh",
      url_padrao: true,
      email: null,
      entrou: false,
      aparelho: "MacBook-da-Ana",
      codigo: "AAAA-BBBB-CCCC-DDDD",
      sincronizado_em: null,
    },
    arquivadas: [],
    servidores: [],
    troca: null,
    // Quem a conta é: o mesmo código deste PC, ou outro.
    codigoDaConta: "AAAA-BBBB-CCCC-DDDD",
    outrosAparelhos: 0,
    // O próximo `conta_entrar` recusa com este código, se houver.
    recusa: null,
  };
  window.contaDeMentira = mundo;
  const anotar = (cmd, args) => mundo.pedidos.push({ cmd, args: args ?? null });
  const recusar = (codigo) => Promise.reject(codigo);
  const tela = () => ({
    estado: { ...mundo.estado, codigo: mundo.codigo },
    arquivadas: [...mundo.arquivadas],
    servidores: [...mundo.servidores],
    troca: mundo.troca,
  });
  const entrarDeVez = () => {
    mundo.estado = { ...mundo.estado, entrou: true, sincronizado_em: Date.UTC(2026, 11, 2, 9, 30) };
    mundo.servidores = [
      { chave: "abc", nome: "Clube do Livro", endereco: "seele://clube", convite: null, icone: null, hospedado_em: null },
      { chave: "hospedado/a1/mesa", nome: "Mesa de RPG", endereco: null, convite: null, icone: null, hospedado_em: "Torre" },
    ];
  };
  Object.assign(window.testTable, {
    conta_estado: (args) => {
      anotar("conta_estado", args);
      return tela();
    },
    conta_criar: (args) => {
      anotar("conta_criar", args);
      if (!args.senha) return recusar("senha_vazia");
      mundo.estado = { ...mundo.estado, email: args.email };
      return tela();
    },
    conta_confirmar_email: (args) => {
      anotar("conta_confirmar_email", args);
      if (!/token=/.test(args.link)) return recusar("token_invalido");
      return tela();
    },
    conta_entrar: (args) => {
      anotar("conta_entrar", args);
      if (mundo.recusa) {
        const codigo = mundo.recusa;
        mundo.recusa = null;
        return recusar(codigo);
      }
      mundo.estado = { ...mundo.estado, email: args.email };
      if (mundo.codigoDaConta !== mundo.codigo) {
        mundo.troca = {
          codigo_atual: mundo.codigo,
          codigo_novo: mundo.codigoDaConta,
          outros_aparelhos: mundo.outrosAparelhos,
          hospedados: ["Mesa de RPG"],
        };
        return { outros_aparelhos: 0, tela: tela() };
      }
      entrarDeVez();
      return { outros_aparelhos: mundo.outrosAparelhos, tela: tela() };
    },
    conta_confirmar_troca: (args) => {
      anotar("conta_confirmar_troca", args);
      if (!mundo.troca) return recusar("sem_troca");
      mundo.arquivadas = [{ nome: "AAAABBBBCCCCDDDD-1796200000.key", codigo: mundo.codigo, arquivada_em: 1796200000 }];
      mundo.codigo = mundo.troca.codigo_novo;
      mundo.troca = null;
      entrarDeVez();
      return tela();
    },
    conta_desistir_da_troca: (args) => {
      anotar("conta_desistir_da_troca", args);
      mundo.troca = null;
      return tela();
    },
    conta_sair: (args) => {
      anotar("conta_sair", args);
      mundo.estado = { ...mundo.estado, entrou: false, email: null };
      mundo.servidores = [];
      return tela();
    },
    conta_aparelhos: (args) => {
      anotar("conta_aparelhos", args);
      return [
        { id: "s1", nome: "MacBook-da-Ana", criado_em: 1796200000, visto_em: 1796203600 },
        { id: "s2", nome: "Torre", criado_em: 1796100000, visto_em: 1796103600 },
      ];
    },
    conta_encerrar_aparelho: (args) => {
      anotar("conta_encerrar_aparelho", args);
      return [{ id: "s1", nome: "MacBook-da-Ana", criado_em: 1796200000, visto_em: 1796203600 }];
    },
    conta_mostrar_frase: (args) => {
      anotar("conta_mostrar_frase", args);
      const blocos = [];
      for (let b = 0; b < 6; b += 1) blocos.push(PALAVRAS.slice(b * 4, b * 4 + 4).map((p, i) => [b * 4 + i + 1, p]));
      return { blocos, posicoes: [3, 9, 15, 22] };
    },
    conta_conferir_frase: (args) => {
      anotar("conta_conferir_frase", args);
      return args.respostas.every(([n, p]) => PALAVRAS[n - 1] === p);
    },
    conta_frase_arquivada: (args) => {
      anotar("conta_frase_arquivada", args);
      return { blocos: [[[1, "velha1"], [2, "velha2"], [3, "velha3"], [4, "velha4"]]], posicoes: [1, 2, 3, 4] };
    },
    conta_sugerir_palavra: (args) => {
      anotar("conta_sugerir_palavra", args);
      return args.palavra === "abando" ? "abandon" : args.palavra;
    },
    conta_recuperar_pela_frase: (args) => {
      anotar("conta_recuperar_pela_frase", args);
      return tela();
    },
    conta_remover_identidade: (args) => {
      anotar("conta_remover_identidade", args);
      mundo.arquivadas = [
        { nome: "ZZZZ-1796300000.key", codigo: mundo.codigo, arquivada_em: 1796300000 },
        ...mundo.arquivadas,
      ];
      mundo.codigo = "NOVO-CODI-GODO-PCPC";
      mundo.estado = { ...mundo.estado, entrou: false, email: null };
      return tela();
    },
  });
}

module.exports = { ponteDaConta };

if (require.main === module) (async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  let falhou = false;
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    await page.addInitScript((table) => {
      window.testTable = table;
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            const resposta = testTable[cmd];
            return typeof resposta === "function" ? resposta(args) : (resposta ?? null);
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.addInitScript(ponteDaConta);
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(() => abrirServer("tela-boot"));

    const visivel = (id) =>
      page.evaluate((id) => {
        const el = document.getElementById(id);
        if (!el) return false;
        for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
          const e = getComputedStyle(n);
          if (n.hidden || e.display === "none" || e.visibility === "hidden") return false;
        }
        const r = el.getBoundingClientRect();
        return r.width > 0 && r.height > 0;
      }, id);
    const texto = (id) => page.evaluate((id) => document.getElementById(id).textContent.replace(/\s+/g, " ").trim(), id);
    const valor = (id) => page.evaluate((id) => document.getElementById(id).value, id);
    const pedidos = (cmd) => page.evaluate((cmd) => window.contaDeMentira.pedidos.filter((p) => p.cmd === cmd), cmd);
    const esperarStatus = async (antes) => {
      await page.waitForFunction((antes) => {
        const agora = document.getElementById("conta-status").textContent;
        return agora !== antes && agora !== FRASES_DA_CONTA.aguarde;
      }, antes);
      return texto("conta-status");
    };
    const clicar = async (id) => {
      const antes = await texto("conta-status");
      await page.click(`#${id}`);
      return esperarStatus(antes);
    };

    // 1. A seção abre, sem conta.
    await page.click("#secao-conta");
    await page.waitForFunction(() => window.contaDeMentira.pedidos.some((p) => p.cmd === "conta_estado"));
    await page.waitForTimeout(50);
    assert.equal(await visivel("painel-conta"), true, "a seção CONTA não abriu");
    assert.match(await texto("conta-estado"), /Sem conta\. Este computador funciona como sempre/);
    assert.match(await texto("conta-lgpd"), /some em até 30 dias/);
    assert.match(await texto("conta-lgpd"), /o serviço não consegue abri-la/);
    assert.match(
      await texto("conta-frase-aviso"),
      /Esquecer a senha e perder as 24 palavras perde a identidade/,
      "o aviso da frase perdeu as palavras do desenho",
    );
    assert.match(await texto("conta-criar-nota"), /o seu código continua o mesmo/);
    assert.match(await texto("conta-esqueci-nota"), /só com as 24 palavras/);
    for (const id of ["conta-bloco-aparelhos", "conta-bloco-servidores", "conta-bloco-senha", "conta-exportar", "conta-apagar", "conta-troca"]) {
      assert.equal(await visivel(id), false, `\`${id}\` aparece sem conta`);
    }

    // 2. Criar.
    await page.fill("#conta-email", "ana@exemplo.com");
    await page.fill("#conta-senha", "uma senha longa");
    assert.match(await clicar("conta-criar"), /Mandamos um e-mail/);
    assert.deepEqual((await pedidos("conta_criar")).at(-1).args, { email: "ana@exemplo.com", senha: "uma senha longa" });
    assert.equal(await valor("conta-senha"), "", "a senha ficou no campo depois de criar");
    assert.match(await texto("conta-estado"), /Conta criada para ana@exemplo\.com/);
    assert.equal(await visivel("conta-confirmar"), true, "o campo do link não apareceu");

    // 3. A recusa vira a frase, pelo código.
    await page.fill("#conta-link", "https://contas.seele.sh/confirmar");
    assert.match(await clicar("conta-confirmar-email"), /Esse link de confirmação não vale mais/);

    // 4. Confirmar, e entrar com outro aparelho aberto.
    await page.fill("#conta-link", "https://contas.seele.sh/confirmar?token=abc");
    assert.match(await clicar("conta-confirmar-email"), /E-mail confirmado/);
    assert.equal(await valor("conta-link"), "");
    await page.evaluate(() => {
      window.contaDeMentira.recusa = "credenciais";
    });
    await page.fill("#conta-senha", "errada");
    assert.match(await clicar("conta-entrar"), /E-mail ou senha não conferem/);
    await page.evaluate(() => {
      window.contaDeMentira.outrosAparelhos = 1;
    });
    await page.fill("#conta-senha", "uma senha longa");
    assert.match(await clicar("conta-entrar"), /Pronto, você entrou/);
    assert.equal(await valor("conta-senha"), "", "a senha ficou no campo depois de entrar");
    assert.equal(await visivel("conta-aviso-aparelhos"), true, "o aviso da decisão M não apareceu");
    assert.match(await texto("conta-aviso-aparelhos"), /outro aparelho.*Só um aparelho deve ficar recebendo ligações/);
    assert.match(await texto("conta-estado"), /Conectado como ana@exemplo\.com, neste computador \(MacBook-da-Ana\)/);
    assert.match(await texto("conta-servidores"), /Clube do Livro/);
    assert.match(await texto("conta-servidores"), /Mesa de RPG · hospedado no computador Torre/);
    await page.waitForFunction(() => document.getElementById("conta-aparelhos").children.length === 2);
    assert.match(await texto("conta-aparelhos"), /MacBook-da-Ana \(este computador\)/);
    assert.match(await texto("conta-aparelhos-nota"), /quem estiver com ele continua com a sua identidade/);
    assert.equal(await visivel("conta-formulario"), false, "o formulário de entrar ficou com a conta aberta");
    await page.click("#conta-aparelhos li:nth-child(2) button");
    await page.waitForFunction(() => document.getElementById("conta-aparelhos").children.length === 1);
    assert.deepEqual((await pedidos("conta_encerrar_aparelho")).at(-1).args, { id: "s2" });

    if (capturas) await page.screenshot({ path: path.join(capturas, "conta-aberta.png"), fullPage: true });

    // 5. A frase.
    assert.equal(await visivel("conta-frase"), false, "a frase aparece sem ser pedida");
    assert.equal((await pedidos("conta_mostrar_frase")).length, 0, "a frase foi pedida sem o clique");
    await clicar("conta-mostrar-frase").catch(() => {});
    // Uma casa por palavra, na ordem (a grade do protótipo), cada uma lida como «n. palavra».
    await page.waitForFunction(() => document.getElementById("conta-frase").children.length === 24);
    const casas = await page.evaluate(() => [...document.getElementById("conta-frase").children].map((li) => li.getAttribute("aria-label")));
    assert.deepEqual(casas, Array.from({ length: 24 }, (_, i) => `${i + 1}. palavra${i + 1}`));
    assert.match(await texto("conta-frase-pedido"), /número 3, 9, 15 e 22/);
    const campos = "#conta-frase-campos input";
    assert.equal(await page.locator(campos).count(), 4);
    for (const [i, n] of [3, 9, 15, 22].entries()) await page.locator(campos).nth(i).fill(i === 0 ? "outra" : `palavra${n}`);
    assert.match(await clicar("conta-conferir-frase"), /não confere/);
    assert.equal(await visivel("conta-frase"), true);
    await page.locator(campos).nth(0).fill("palavra3");
    assert.match(await clicar("conta-conferir-frase"), /Confere/);
    assert.equal(await visivel("conta-frase"), false, "a frase ficou na tela depois de conferida");
    assert.equal(await texto("conta-frase"), "");

    // 6. Sair, sem trocar de pessoa.
    assert.match(await texto("conta-sair-nota"), /A sua identidade e o seu código continuam neste computador/);
    assert.match(await clicar("conta-sair"), /Este computador continua sendo você/);
    assert.match(await texto("conta-estado"), /Sem conta/);
    assert.equal(await visivel("conta-bloco-aparelhos"), false);
    assert.equal(await visivel("conta-aviso-aparelhos"), false);

    // 7. Entrar sendo outra pessoa.
    await page.evaluate(() => {
      window.contaDeMentira.codigoDaConta = "KKKK-LLLL-MMMM-NNNN";
      window.contaDeMentira.outrosAparelhos = 0;
    });
    await page.fill("#conta-email", "ana@exemplo.com");
    await page.fill("#conta-senha", "uma senha longa");
    await page.click("#conta-entrar");
    await page.waitForFunction(() => !document.getElementById("conta-troca").hidden);
    const troca = await texto("conta-troca");
    assert.match(troca, /Este computador já é outra pessoa \(código AAAA-BBBB-CCCC-DDDD\)/);
    assert.match(troca, /código KKKK-LLLL-MMMM-NNNN/);
    assert.match(troca, /fica guardada em «Identidades guardadas»/);
    assert.match(troca, /passam para a pessoa da conta.*Mesa de RPG/);
    assert.equal((await pedidos("conta_confirmar_troca")).length, 0, "trocou sem o clique");
    if (capturas) await page.screenshot({ path: path.join(capturas, "conta-troca.png"), fullPage: true });
    assert.match(await clicar("conta-troca-confirmar"), /Este computador agora é a pessoa da conta/);
    assert.equal(await visivel("conta-troca"), false);
    assert.match(await texto("conta-arquivadas"), /AAAA-BBBB-CCCC-DDDD · guardada/);
    await page.click("#conta-arquivadas button");
    await page.waitForFunction(() => !document.getElementById("conta-frase-arquivada").hidden);
    assert.equal(await page.evaluate(() => document.querySelector("#conta-frase-arquivada li")?.getAttribute("aria-label")), "1. velha1");
    assert.deepEqual((await pedidos("conta_frase_arquivada")).at(-1).args, { nome: "AAAABBBBCCCCDDDD-1796200000.key" });

    // 8. Recuperar pela frase.
    await page.fill("#conta-palavras", "zoo abando");
    await page.waitForFunction(() => /abandon/.test(document.getElementById("conta-sugestao").textContent));
    assert.match(await texto("conta-sugestao"), /Você quis dizer «abandon»/);
    assert.match(await clicar("conta-recuperar"), /já são a identidade deste computador/);
    assert.equal(await valor("conta-palavras"), "", "as palavras ficaram no campo");
    assert.deepEqual((await pedidos("conta_recuperar_pela_frase")).at(-1).args, { palavras: "zoo abando" });

    // 9. Remover pergunta antes.
    await page.click("#conta-remover-identidade");
    await page.waitForFunction(() => !document.getElementById("moderar").hidden);
    assert.equal((await pedidos("conta_remover_identidade")).length, 0, "removeu sem confirmar");
    assert.match(await texto("moderar-consequencia"), /código novo/);
    await page.click("#moderar-confirmar");
    await page.waitForFunction(() => window.contaDeMentira.pedidos.some((p) => p.cmd === "conta_remover_identidade"));
    await page.waitForFunction(() => /O código novo já vale/.test(document.getElementById("conta-status").textContent));
    assert.equal(await page.locator("#conta-arquivadas li").count(), 2);

    // 10. Nada estourou.
    assert.deepEqual(erros, [], `a página estourou: ${erros.join(" | ")}`);
    console.log("conta: tudo certo");
  } catch (falha) {
    falhou = true;
    console.error("conta:", falha.message);
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = falhou ? 1 : 0;
})();
