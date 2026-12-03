// A cifra do grupo e a voz que chega pela nuvem, DENTRO dos `.wasm` (N7 do
// plano «a voz e a tela pela nuvem»).
//
//     node xtask/web/nuvem.mjs <seele_web_cifra.wasm> <seele_web.wasm>
//
// Três instâncias do `seele_web_cifra.wasm` fazem o papel dos workers da
// `RTCRtpScriptTransform` (quem publica, quem assina e quem saiu), e uma do
// `seele_web.wasm` o da página que toca a voz. O JavaScript daqui faz o que o
// worker faz: move a chave, a alça e os quadros, e não lê nada deles. E o
// `.wasm` da página **não leva a cifra** (o teto dele): nenhuma `nuvem_*`.
import { readFileSync } from "node:fs";

const [caminhoDaCifra, caminhoDaPagina] = process.argv.slice(2);
const bytesDaCifra = readFileSync(caminhoDaCifra);
const bytesDaPagina = readFileSync(caminhoDaPagina);
async function instancia(bytesDoWasm = bytesDaCifra) {
  const { instance } = await WebAssembly.instantiate(bytesDoWasm, {});
  const e = instance.exports;
  const memoria = () => new Uint8Array(e.memory.buffer);
  const saida = () => memoria().slice(e.saida_ptr(), e.saida_ptr() + e.saida_len());
  const comBytes = (bytes, f) => {
    const p = e.alocar(bytes.length);
    memoria().set(bytes, p);
    try {
      return f(p, bytes.length);
    } finally {
      e.liberar(p, bytes.length);
    }
  };
  return { e, saida, comBytes, texto: () => new TextDecoder().decode(saida()) };
}

const falhas = [];
const confere = (caso, condicao, detalhe = "") => condicao || falhas.push(`${caso}: ${detalhe}`);
const igual = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

const VOZ = 0;
const TELA = 1;
const quemPublica = await instancia();
const quemAssina = await instancia();
const quemSaiu = await instancia();

// Sem chave, nenhum cifrador.
confere("sem chave", quemPublica.e.nuvem_cifrador(3, VOZ) === 0, quemPublica.texto());
confere("chave torta", quemPublica.comBytes(new Uint8Array(31), (p, n) => quemPublica.e.nuvem_chave(1, p, n)) === 1);
confere("o motivo em texto", quemPublica.texto().includes("32 bytes"), quemPublica.texto());

const chave1 = new Uint8Array(32).fill(1);
for (const quem of [quemPublica, quemAssina, quemSaiu]) {
  confere("chave", quem.comBytes(chave1, (p, n) => quem.e.nuvem_chave(1, p, n)) === 0, quem.texto());
}
const voz = quemPublica.e.nuvem_cifrador(3, VOZ);
const tela = quemPublica.e.nuvem_cifrador(4, TELA);
confere("alças", voz > 0 && tela > 0 && voz !== tela, `${voz} ${tela}`);

const cifrar = (alca, quadro) => {
  const codigo = quemPublica.comBytes(quadro, (p, n) => quemPublica.e.nuvem_cifrar(alca, p, n));
  if (codigo !== 0) throw new Error(`cifrar: ${quemPublica.texto()}`);
  return quemPublica.saida();
};
const decifrar = (quem, tipo, remetente, quadro) => {
  const codigo = quem.comBytes(quadro, (p, n) => quem.e.nuvem_decifrar(tipo, remetente, p, n));
  return codigo === 0 ? quem.saida() : null;
};

// A voz vai e volta inteira; com outro remetente, não decifra.
const opus = Uint8Array.from([0x78, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
const cifrada = cifrar(voz, opus);
confere("a voz cifrada não é o Opus", !igual([...cifrada.subarray(0, opus.length)], [...opus]));
const volta = decifrar(quemAssina, VOZ, 3, cifrada);
confere("a voz volta", volta && igual([...volta], [...opus]), String(volta));
confere("repetida", decifrar(quemAssina, VOZ, 3, cifrada) === null);

// A tela: o começo do H.264 em claro (o empacotador do navegador o lê) e a
// volta inteira.
const h264 = Uint8Array.from([0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80, 0, 0, 0, 1, 0x65, 0x88, 0x84, ...Array.from({ length: 400 }, (_, i) => (i * 13 + 1) & 0xff)]);
const telaCifrada = cifrar(tela, h264);
confere("o claro do H.264", igual([...telaCifrada.subarray(0, 23)], [...h264.subarray(0, 23)]));
const telaDeVolta = decifrar(quemAssina, TELA, 4, telaCifrada);
confere("a tela volta", telaDeVolta && igual([...telaDeVolta], [...h264]));

// **A chave real do VideoToolbox** (N12, ADR 0075): `SPS, PPS, SEI, IDR`, o
// SPS sem VUI. O desempacotador do Chromium e do WebKit o reescreve antes da
// transformação de quem assiste (o vetor `…-chave-no-navegador.bin` é a chave
// como ela chegou lá); o SPS fica fora do que se confere, e a chave decifra.
// O PPS mudado no caminho continua recusado.
{
  const vetores = new URL("../../crates/seele-proto/tests/vetores/", import.meta.url);
  const gravado = readFileSync(new URL("h264-videotoolbox.bin", vetores));
  const enviada = gravado.subarray(5, 5 + gravado.readUInt32BE(1));
  const noNavegador = readFileSync(new URL("h264-videotoolbox-chave-no-navegador.bin", vetores));
  // O SPS de quem envia, e o que chegou: só ele muda (11 → 16 bytes).
  const fimDoSps = (q) => q.indexOf(Buffer.from([0, 0, 0, 1, 0x28]));
  const cifradaVt = cifrar(tela, enviada);
  const pelaRede = Buffer.concat([noNavegador.subarray(0, fimDoSps(noNavegador)), cifradaVt.subarray(fimDoSps(enviada))]);
  const vtDeVolta = decifrar(quemAssina, TELA, 4, pelaRede);
  confere("a chave do VideoToolbox com o SPS reescrito", vtDeVolta && igual([...vtDeVolta], [...noNavegador]), String(vtDeVolta?.length));
  const ppsTorto = Buffer.from(cifrar(tela, enviada));
  ppsTorto[fimDoSps(enviada) + 6] ^= 0x10;
  confere("o PPS mudado é recusado", decifrar(quemAssina, TELA, 4, ppsTorto) === null);
}

// A troca de época: quem publica passa à chave nova com o mesmo remetente;
// quem assina e tem a nova decifra; quem saiu (sem a nova) não.
const chave2 = new Uint8Array(32).fill(2);
for (const quem of [quemPublica, quemAssina]) quem.comBytes(chave2, (p, n) => quem.e.nuvem_chave(2, p, n));
const depois = cifrar(voz, opus);
confere("depois da troca", decifrar(quemAssina, VOZ, 3, depois) !== null);
confere("quem saiu não decifra", decifrar(quemSaiu, VOZ, 3, depois) === null);

// O cifrador solto some.
quemPublica.e.nuvem_soltar(voz);
confere("solto", quemPublica.comBytes(opus, (p, n) => quemPublica.e.nuvem_cifrar(voz, p, n)) === 1);

// A voz calada: um byte, e a recepção a ignora.
quemPublica.e.nuvem_voz_calada();
const calada = quemPublica.saida();
confere("a voz calada", calada.length === 1, String(calada));
{
  // O número escrito no `seele-proto`, lido da fonte: o worker usa o do `.wasm`.
  const fonte = readFileSync(new URL("../../crates/seele-proto/src/nuvem.rs", import.meta.url), "utf8");
  const escrito = Number(/INTERVALO_DA_VOZ_CALADA_MS: u32 = (\d+)/.exec(fonte)?.[1]);
  const doWasm = quemPublica.e.nuvem_intervalo_da_voz_calada_ms();
  confere("o intervalo da voz calada é o do seele-proto", escrito > 0 && doWasm === escrito, `${doWasm} contra ${escrito}`);
}

// O vigia da queda: 800 ms sem pacote com duas vozes assinadas
// (`SILENCIO_QUE_E_QUEDA_MS`), 1500 com uma (`…_COM_UMA_VOZ_MS`), é queda; sem
// voz assinada, não.
{
  const v = quemAssina.e;
  v.nuvem_vigia_assinou(0);
  v.nuvem_vigia_chegou(100);
  confere("o vigia no limiar de duas vozes", v.nuvem_vigia_calou(900, 2) === 0 && v.nuvem_vigia_calou(901, 2) === 1);
  confere("o vigia no limiar de uma voz", v.nuvem_vigia_calou(1600, 1) === 0 && v.nuvem_vigia_calou(1601, 1) === 1);
  confere("o vigia sem voz assinada", v.nuvem_vigia_calou(5000, 0) === 0);
}

// A voz que chega pela nuvem entra na recepção pela fonte opaca.
const pagina = await instancia(bytesDaPagina);
const cifraNaPagina = Object.keys(pagina.e).filter((nome) => nome.startsWith("nuvem_"));
confere("o .wasm da página sem a cifra", cifraNaPagina.length === 0, cifraNaPagina.join(", "));
pagina.e.voz_recepcao(5);
const fonte = Uint8Array.from([7, 0, 0, 0]);
const chegar = (corpo, seq, carimbo) => {
  const pf = pagina.e.alocar(4);
  const po = pagina.e.alocar(corpo.length);
  new Uint8Array(pagina.e.memory.buffer).set(fonte, pf);
  new Uint8Array(pagina.e.memory.buffer).set(corpo, po);
  try {
    return pagina.e.voz_chegou_da_nuvem(pf, 4, seq, carimbo, po, corpo.length, 0);
  } finally {
    pagina.e.liberar(pf, 4);
    pagina.e.liberar(po, corpo.length);
  }
};
confere("chegou da nuvem", chegar(opus, 0x1_0029, 96000) === 0, pagina.texto());
{
  const d = new DataView(pagina.saida().buffer);
  confere("alça, sequência e carimbo", d.getUint32(0, true) === 1 && d.getUint16(4, true) === 0x29 && d.getUint32(6, true) === 96000);
}
confere("a voz calada não chega", chegar(calada, 1, 960) === 2);

if (falhas.length) {
  console.error(falhas.join("\n"));
  process.exit(1);
}
console.log("a cifra do grupo e a voz da nuvem pela fronteira: ok");
