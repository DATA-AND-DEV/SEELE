// **Um GIF de 3 MB no perfil anima no botão da entrada, no Chromium e no WebKit.**
//
// O achado (frente servidores-da-conta, 05/12/2026): o Chromium — e o WebView2
// do Windows — descarta **em silêncio** uma propriedade CSS personalizada
// acima de 2 MiB. O rodapé da entrada pintava a foto e a capa do perfil padrão
// por `--entrada-miolo` e `--entrada-contorno`, com a imagem em `data:`: uma
// foto ou um GIF de ~1,5 MB (2 MiB depois do base64) sumia no Windows e
// aparecia no Mac. A 2.0.5 trocou as duas por `<img>` (`pintarImagemDaEntrada`,
// em `tela-boot.js`): a foto num `<img>`, a capa numa camada com o fundo no
// estilo do próprio elemento (propriedade comum, sem o teto das variáveis).
//
// O que esta bancada mede, com um GIF de verdade de 3 MB (dois quadros de
// ruído, um vermelho e um azul, codificados sem compressão para o tamanho ser
// o de um GIF grande de verdade):
//
//   0. a causa, medida: no Chromium, uma variável com esse `data:` fica vazia
//      (e é o motivo de não usar variável); no WebKit ela cabe;
//   1. a foto (bolinha) e a capa (o botão) desenham o GIF: a imagem decodificou
//      (`naturalWidth`) e os pixels da tela são do GIF, não do recuo;
//   2. as duas **animam**: a mesma região capturada em momentos diferentes
//      muda de quadro;
//   3. nenhuma variável com `data:` sobra no botão.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/perfil-com-gif-grande.cjs
//
// Com `SEELE_PREVIEW_DIR=<pasta>`, deixa lá a captura do botão.

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir } = require("./telas.cjs");
const pw = require("./playwright.cjs");
const MOTORES = [["chromium", pw.chromium()], ["webkit", pw.webkit()]];

/**
 * Um GIF animado de `quadros` quadros `lado`×`lado`, ruído na paleta: o quadro
 * par em tons de vermelho (índices 0–127), o ímpar em tons de azul (128–255).
 *
 * O LZW vai **sem compressão**: códigos de 9 bits, um por ponto, e um CLEAR a
 * cada 250 para a tabela nunca crescer (a técnica do «GIF não comprimido»).
 * Assim o tamanho é o que se pede, e o decodificador trabalha de verdade.
 */
function gifGrande(lado, quadros, atrasoCs = 12) {
  const bytes = [];
  const u16 = (n) => bytes.push(n & 0xff, (n >> 8) & 0xff);
  bytes.push(...Buffer.from("GIF89a"));
  u16(lado);
  u16(lado);
  bytes.push(0xf7, 0, 0); // tabela global de 256 cores
  for (let i = 0; i < 256; i++) {
    const t = i & 127;
    if (i < 128) bytes.push(128 + t, t >> 2, t >> 2);
    else bytes.push(t >> 2, t >> 2, 128 + t);
  }
  // Repetir para sempre (NETSCAPE2.0).
  bytes.push(0x21, 0xff, 0x0b, ...Buffer.from("NETSCAPE2.0"), 0x03, 0x01, 0x00, 0x00, 0x00);
  let semente = 12345;
  const acaso = () => {
    semente = (semente * 1103515245 + 12345) & 0x7fffffff;
    return semente >> 16;
  };
  for (let q = 0; q < quadros; q++) {
    bytes.push(0x21, 0xf9, 0x04, 0x00);
    u16(atrasoCs);
    bytes.push(0x00, 0x00);
    bytes.push(0x2c);
    u16(0);
    u16(0);
    u16(lado);
    u16(lado);
    bytes.push(0x00);
    bytes.push(0x08); // tamanho mínimo do código LZW
    // Os códigos, empacotados do bit menos significativo para o mais.
    const dados = [];
    let acumulado = 0;
    let bits = 0;
    const emitir = (codigo) => {
      acumulado |= codigo << bits;
      bits += 9;
      while (bits >= 8) {
        dados.push(acumulado & 0xff);
        acumulado >>>= 8;
        bits -= 8;
      }
    };
    const base = q % 2 === 0 ? 0 : 128;
    emitir(256);
    let desdeOClear = 0;
    for (let i = 0; i < lado * lado; i++) {
      if (desdeOClear === 250) {
        emitir(256);
        desdeOClear = 0;
      }
      emitir(base + (acaso() & 127));
      desdeOClear += 1;
    }
    emitir(257);
    if (bits > 0) dados.push(acumulado & 0xff);
    for (let i = 0; i < dados.length; i += 255) {
      const bloco = dados.slice(i, i + 255);
      bytes.push(bloco.length, ...bloco);
    }
    bytes.push(0x00);
  }
  bytes.push(0x3b);
  return Buffer.from(bytes);
}

function initScript(estado) {
  const imagem = (url) => (url ? { hash: url.slice(-16), tipo: "image/gif", bytes: 1, url } : null);
  const respostas = {
    snapshot: () => Promise.reject("NotConnected"),
    apelido_local: () => "Alex",
    meu_retrato: () => null,
    perfil_padrao: () => ({
      revisao: 1, nome_exibido: "Alex", pronomes: "", status: "", bio: "",
      cor: "#6bffb6", efeito: "Nenhum", foto: imagem(estado.gif), capa: imagem(estado.gif),
    }),
    versoes_instaladas: () => [], servidores_guardados: () => [], conhecidos: () => [],
    mods_instalados: () => [], aceite_de_mods: () => ({ aceitos: [] }), plataforma: () => "windows",
  };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => (respostas[cmd] ? respostas[cmd](args ?? {}) : null) },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

(async () => {
  const gif = gifGrande(1150, 2);
  const uri = `data:image/gif;base64,${gif.toString("base64")}`;
  assert.ok(gif.length >= 3_000_000, `o GIF da cena tem ${gif.length} bytes, e não 3 MB`);
  assert.ok(uri.length > 2 * 1024 * 1024, "o data: da cena não passa de 2 MiB");
  console.log(`GIF de ${(gif.length / 1e6).toFixed(2)} MB (data: de ${(uri.length / 1048576).toFixed(2)} MiB)`);

  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${server.address().port}`;
  try {
    for (const [motor, tipo] of MOTORES) {
      const browser = await tipo.launch({ headless: true });
      try {
        const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
        page.setDefaultTimeout(20000);
        const erros = [];
        page.on("pageerror", (e) => erros.push(e.message));
        await page.addInitScript(initScript, { gif: uri });
        await page.goto(url);

        // 0. A causa, medida no motor: a variável com o data: inteiro.
        const cabeNaVariavel = await page.evaluate((u) => {
          const e = document.createElement("div");
          e.style.setProperty("--prova", `url("${u}")`);
          return e.style.getPropertyValue("--prova").length > 0;
        }, uri);
        console.log(`${motor} 0. variável CSS com o data: de ${(uri.length / 1048576).toFixed(2)} MiB: ${cabeNaVariavel ? "cabe" : "descartada"}`);
        if (motor === "chromium") assert.equal(cabeNaVariavel, false, "o Chromium passou a aceitar a variável grande: o achado mudou, confira");

        // 1. A foto e a capa decodificaram, em <img>.
        await page.waitForFunction(() => {
          const foto = document.querySelector("#boot-perfil-inicial > img.boot-perfil-foto");
          const capa = document.querySelector("#boot-perfil > .boot-perfil-capa");
          return foto?.complete && foto.naturalWidth > 0 && (capa?.style.backgroundImage ?? "").includes("data:image/gif");
        });
        await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== "running"));
        const estado = await page.evaluate(() => {
          const botao = document.getElementById("boot-perfil");
          return {
            foto: document.querySelector("#boot-perfil-inicial > img.boot-perfil-foto").naturalWidth,
            capa: document.querySelector("#boot-perfil > .boot-perfil-capa").style.backgroundImage.length,
            contorno: botao.dataset.contorno,
            variaveis: [...botao.style].filter((p) => p.startsWith("--")).map((p) => [p, botao.style.getPropertyValue(p).slice(0, 12)]),
          };
        });
        assert.equal(estado.foto, 1150, `${motor}: a foto não decodificou o GIF: ${JSON.stringify(estado)}`);
        // O estilo comum guardou o data: inteiro (a variável o descartaria).
        assert.ok(estado.capa > 2 * 1048576, `${motor}: o fundo da capa não guardou o data: inteiro: ${JSON.stringify(estado)}`);
        assert.equal(estado.contorno, "capa", `${motor}: ${JSON.stringify(estado)}`);
        // 3. Nenhuma variável com imagem no botão.
        assert.ok(estado.variaveis.every(([, v]) => !v.includes("url(")), `${motor}: sobrou variável com imagem: ${JSON.stringify(estado)}`);

        // 1 e 2. Os pixels são do GIF (vermelho ou azul, não o laranja nem o
        // verde do recuo), e mudam de quadro.
        const corMedia = async (seletor) => {
          const png = await page.locator(seletor).screenshot();
          return page.evaluate(async (b64) => {
            const img = new Image();
            img.src = `data:image/png;base64,${b64}`;
            await img.decode();
            const c = document.createElement("canvas");
            c.width = img.width;
            c.height = img.height;
            const g = c.getContext("2d");
            g.drawImage(img, 0, 0);
            const d = g.getImageData(Math.floor(img.width * 0.3), Math.floor(img.height * 0.3), Math.max(1, Math.floor(img.width * 0.4)), Math.max(1, Math.floor(img.height * 0.4))).data;
            let r = 0, gg = 0, b = 0;
            for (let i = 0; i < d.length; i += 4) { r += d[i]; gg += d[i + 1]; b += d[i + 2]; }
            const n = d.length / 4;
            return [r / n, gg / n, b / n].map(Math.round);
          }, png.toString("base64"));
        };
        for (const [nome, seletor] of [["foto", "#boot-perfil-inicial"], ["capa", "#boot-perfil"]]) {
          const vistos = new Set();
          for (let i = 0; i < 16 && vistos.size < 2; i++) {
            const [r, , b] = await corMedia(seletor);
            assert.ok(Math.abs(r - b) > 40, `${motor}: a ${nome} não mostra o GIF (cor média ${r},${b}): está no recuo?`);
            vistos.add(r > b ? "vermelho" : "azul");
            await page.waitForTimeout(60);
          }
          assert.equal(vistos.size, 2, `${motor}: a ${nome} não anima (só ${[...vistos]})`);
          console.log(`${motor} 1-2. ${nome}: GIF de 3 MB desenhado e animando (${[...vistos].join(" ↔ ")})`);
        }
        if (process.env.SEELE_PREVIEW_DIR) {
          await page.locator("#boot-perfil").screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfil-gif-3mb-${motor}.png`) });
        }
        assert.deepEqual(erros, [], `${motor}: a página lançou: ${erros.join(" | ")}`);
        await page.close();
      } finally {
        await browser.close();
      }
    }
    console.log("perfil com GIF grande: ok");
  } finally {
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
