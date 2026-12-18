// A conta na página (C4), DENTRO do `.wasm` do `seele-web` e pela fronteira
// de verdade.
//
//     node xtask/web/conta.mjs <seele_web_conta.wasm> <seele_web.wasm>
//
// A conta mora num segundo `.wasm` (a feature `conta` do `seele-web`): o da
// página, o mesmo da voz e do celular, **não a leva** — o passo 0 confere.
//
// # Por que isto não se prova só no nativo
//
// A página abre o cofre com o Argon2id e a AES-GCM compilados para o
// `wasm32-unknown-unknown`, e o app, com os mesmos crates no nativo. Se os dois
// divergissem (um parâmetro, a normalização da senha, o tamanho da palavra),
// a conta criada no app não abriria na página. O vetor fixo de
// `crates/seele-conta/tests/senha_e_cofre.rs` (calculado fora deste código,
// pela referência em C do Argon2) se repete aqui, dentro do `.wasm`:
//
// 1. `derivar` dá a chave de autenticação do vetor, e a chave do cofre não
//    sai pela fronteira;
// 2. a bancada cria uma conta de teste (`conta_prova_criar`, só na `prova`) e
//    o `abrir` dá a identidade, o PKCS#8 e a chave pública, que o WebCrypto
//    do node importa e com que assina e verifica;
// 3. uma senha errada não abre (`nao-abre`), e um `abrir` sem `derivar` é
//    `sem-senha`;
// 4. as listas: um amigo mudado aqui sobe cifrado, e o que sobe se junta de
//    volta numa lista vazia com o nome legível;
// 5. **criar pela página** (acréscimo de 03/12/2026 à decisão F, a página de
//    criar do get.seele.sh): o `criar` dá, dentro do `.wasm`, o vetor fixo do
//    app (`crates/seele-conta/tests/api.rs`) byte a byte; o `gerar` dá uma
//    identidade cujas 24 palavras o `conferir` aceita nas posições sorteadas;
//    e a conta criada assim abre pelo `derivar` + `abrir`;
// 6. **«esqueci a senha»** (o `POST /v1/senha` pela frase, decisão B): o
//    `ler_frase` lê as 24 palavras coladas dos blocos numerados, em
//    maiúsculas e com quebras de linha, e dá a mesma identidade e a chave
//    pública da conta (em base64url); o `criar` dessa identidade com a senha
//    nova sela um cofre que a senha nova abre; e uma palavra errada ou que
//    falta é recusada com o código que a página mostra;
// 7. **o perfil inteiro** (2.0.2): a maior imagem (10 MiB) selada e aberta
//    igual, com o sha256 do node; outra identidade não abre; um tipo que não
//    é o dos bytes é recusado; o `perfil_validar` normaliza e diz o campo; e
//    o `listas_mudar` aceita o `perfil_completo` com a revisão contada.
import { readFileSync } from "node:fs";
import { webcrypto } from "node:crypto";

const [caminhoDoWasm, caminhoDoWasmDaPagina] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(readFileSync(caminhoDoWasm), {});
const e = instance.exports;
const enc = new TextEncoder();
const dec = new TextDecoder();
const memoria = () => new Uint8Array(e.memory.buffer);

function chamar(funcao, pedido) {
  const bytes = enc.encode(JSON.stringify(pedido));
  const p = e.alocar(bytes.length);
  memoria().set(bytes, p);
  let codigo;
  try {
    codigo = funcao(p, bytes.length);
  } finally {
    e.liberar(p, bytes.length);
  }
  const saida = JSON.parse(dec.decode(memoria().slice(e.saida_ptr(), e.saida_ptr() + e.saida_len())));
  return { codigo, saida };
}
const conta = (pedido) => chamar(e.conta_operar, pedido);

const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const deB64 = (texto) => new Uint8Array(Buffer.from(texto, "base64url"));
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const acaso = (n) => b64(webcrypto.getRandomValues(new Uint8Array(n)));

const falhas = [];
const confere = (caso, condicao, detalhe) => {
  if (!condicao) falhas.push(`${caso}: ${detalhe}`);
};

const VETOR_AUTH = "b6ba78c1a1b6af501d52d30ffd507f3396e88ba949b722e2a0b2155ca01f428a";
const VETOR_COFRE = "36b226447d8e9204c46a34710606f461621059163cb45d34e26d8b75d8cc6ee5";

// 0. O `.wasm` da página não leva a conta; o da conta, sim.
if (caminhoDoWasmDaPagina) {
  const daPagina = (await WebAssembly.instantiate(readFileSync(caminhoDoWasmDaPagina), {})).instance.exports;
  confere("separados", typeof daPagina.conta_operar === "undefined", "o seele_web.wasm leva a conta_operar");
}
confere("separados", typeof e.conta_operar === "function", "o .wasm da conta não tem a conta_operar");

// 1. O vetor fixo.
{
  const { codigo, saida } = conta({ acao: "derivar", senha: "SEELE é nosso", sal: b64(new Uint8Array(16).fill(0x5e)) });
  confere("vetor", codigo === 0, JSON.stringify(saida));
  confere("vetor", saida.auth && hex(deB64(saida.auth)) === VETOR_AUTH, `auth ${saida.auth}`);
  confere("vetor", !JSON.stringify(saida).includes(b64(Buffer.from(VETOR_COFRE, "hex"))), "a chave do cofre saiu pela fronteira");
  confere("vetor", Object.keys(saida).join() === "auth", `campos ${Object.keys(saida)}`);
}

// 2. A conta da bancada abre na página.
const identidade = webcrypto.getRandomValues(new Uint8Array(32));
const sal = b64(webcrypto.getRandomValues(new Uint8Array(16)));
const criar = chamar(e.conta_prova_criar, {
  identidade: b64(identidade),
  email: "ana@exemplo.com",
  senha: "Açaí na praça",
  sal,
  desafio: acaso(32),
  acaso: acaso(12),
});
confere("criar", criar.codigo === 0 && criar.saida.cofre, JSON.stringify(criar.saida));
{
  // A senha decomposta (NFD, como o macOS às vezes entrega) dá a mesma chave.
  const derivou = conta({ acao: "derivar", senha: "Açaí na praça".normalize("NFD"), sal });
  confere("abrir", derivou.codigo === 0 && derivou.saida.auth === criar.saida.hash_auth_cliente, "a autenticação não bate com a do pedido de criar");
  const { codigo, saida } = conta({ acao: "abrir", cofre: criar.saida.cofre, chave_publica: criar.saida.chave_publica });
  confere("abrir", codigo === 0, JSON.stringify(saida));
  confere("abrir", saida.identidade === b64(identidade), "a identidade que abriu não é a que entrou");
  confere("abrir", b64(Uint8Array.from(saida.publica ?? [])) === criar.saida.chave_publica, "a chave pública não é a da conta");
  const privada = await webcrypto.subtle.importKey("pkcs8", deB64(saida.pkcs8), { name: "Ed25519" }, false, ["sign"]);
  const publica = await webcrypto.subtle.importKey("raw", Uint8Array.from(saida.publica), { name: "Ed25519" }, true, ["verify"]);
  confere("abrir", privada.extractable === false, "a chave importada é exportável");
  const assinatura = await webcrypto.subtle.sign("Ed25519", privada, enc.encode("SEELE"));
  confere("abrir", await webcrypto.subtle.verify("Ed25519", publica, assinatura, enc.encode("SEELE")), "a chave importada não assina pela conta");
}

// 3. As recusas.
{
  conta({ acao: "derivar", senha: "outra senha", sal });
  const errada = conta({ acao: "abrir", cofre: criar.saida.cofre, chave_publica: criar.saida.chave_publica });
  confere("recusa", errada.codigo === 1 && errada.saida.erro === "nao-abre", JSON.stringify(errada.saida));
  const semSenha = conta({ acao: "abrir", cofre: criar.saida.cofre, chave_publica: criar.saida.chave_publica });
  confere("recusa", semSenha.saida.erro === "sem-senha", JSON.stringify(semSenha.saida));
}

// 4. As listas.
{
  // Um nome com espaço não pode ocorrer por acaso no alfabeto base64url
  // do identificador ou do item cifrado.
  const nome = "Bia da Serra";
  const mudou = conta({
    acao: "listas_mudar", identidade: b64(identidade), lista: null,
    conteudo: { tipo: "amigo", codigo: "bia-5678", nome }, agora_ms: Date.now(), aparelho: "navegador",
  });
  confere("listas", mudou.codigo === 0, JSON.stringify(mudou.saida));
  const envio = conta({ acao: "listas_enviar", identidade: b64(identidade), lista: mudou.saida.lista, acaso: acaso(12) });
  confere("listas", envio.codigo === 0 && envio.saida.pedido.itens.length === 1, JSON.stringify(envio.saida));
  const item = envio.saida.pedido.itens[0];
  confere("listas", !JSON.stringify(envio.saida).includes(nome), "o nome do amigo subiu às claras");
  confere("listas", !Buffer.from(item.cifrado, "base64url").includes(nome), "o nome do amigo subiu só em base64url");
  const juntou = conta({
    acao: "listas_juntar", identidade: b64(identidade), lista: null,
    resposta: { itens: [{ ...item, versao: 1 }], versao: 1 },
  });
  confere("listas", juntou.saida.amigos?.[0]?.nome === nome, JSON.stringify(juntou.saida));
}

// 5. Criar pela página.
{
  const acasoDoVetor = Uint8Array.from({ length: 28 }, (_, i) => (i * 37 + 11) & 0xff);
  const { codigo, saida } = conta({
    acao: "criar", identidade: b64(new Uint8Array(32).fill(0x42)), email: "ana@exemplo.com",
    senha: "Açaí na praça", desafio: b64(new Uint8Array(32).fill(0x07)), acaso: b64(acasoDoVetor),
  });
  confere("criar", codigo === 0, JSON.stringify(saida));
  const vetor = {
    chave_publica: "IVL40Zt5HSRFMkLhXy6rbLfP-ntqXtMAl5YOBpiB2xI",
    sal: "CzBVep_E6Q4zWH2ix-wRNg",
    hash_auth_cliente: "0RGRa6ano4BwehhALDhPJs6YMGdyNQigyzAcorGRWe4",
    cofre: "AVuApcrvFDleg6jN8hLFvlulNE8uUBzkcU5J650qaTaw6Ag831LC6m7JZR1GHZIQPwDufU6BsM5ujAZdzg",
    assinatura: "gdHbpUE_xiPooWxMkQHHy8QXQ6Fs0qwG1SuVhDdMxtS1p2q52_Mrv_fWF70CayhWoubCeWtYdG6QdcApfq-_Cw",
  };
  for (const [campo, valor] of Object.entries(vetor)) {
    confere("criar", saida.pedido?.[campo] === valor, `o vetor fixo do app mudou em ${campo}: ${saida.pedido?.[campo]}`);
  }

  const gerou = conta({ acao: "gerar", acaso: acaso(96) });
  confere("gerar", gerou.codigo === 0 && gerou.saida.blocos?.flat().length === 24 && gerou.saida.posicoes?.length === 3, JSON.stringify(gerou.saida));
  const palavras = gerou.saida.blocos.flat().map(([, palavra]) => palavra);
  const respostas = gerou.saida.posicoes.map((n) => [n, palavras[n - 1]]);
  confere("conferir", conta({ acao: "conferir", identidade: gerou.saida.identidade, respostas }).saida.confere === true, "as palavras certas não conferem");
  const trocadas = respostas.map(([n], i) => [n, palavras[(n + i) % 24]]);
  confere("conferir", conta({ acao: "conferir", identidade: gerou.saida.identidade, respostas: trocadas }).saida.confere === false, "palavras trocadas conferem");

  const criou = conta({ acao: "criar", identidade: gerou.saida.identidade, email: "caio@exemplo.com", senha: "senha do caio", desafio: acaso(32), acaso: acaso(28) });
  confere("criar", criou.codigo === 0, JSON.stringify(criou.saida));
  conta({ acao: "derivar", senha: "senha do caio", sal: criou.saida.pedido.sal });
  const abriu = conta({ acao: "abrir", cofre: criou.saida.pedido.cofre, chave_publica: criou.saida.pedido.chave_publica });
  confere("criar", abriu.saida.identidade === gerou.saida.identidade && abriu.saida.pkcs8 === criou.saida.pkcs8, JSON.stringify(abriu.saida));
  const privada = await webcrypto.subtle.importKey("pkcs8", deB64(criou.saida.pkcs8), { name: "Ed25519" }, false, ["sign"]);
  const publica = await webcrypto.subtle.importKey("raw", Uint8Array.from(criou.saida.publica), { name: "Ed25519" }, true, ["verify"]);
  const assinatura = await webcrypto.subtle.sign("Ed25519", privada, enc.encode("SEELE"));
  confere("criar", await webcrypto.subtle.verify("Ed25519", publica, assinatura, enc.encode("SEELE")), "a chave da conta criada não assina");

  const colada = palavras.map((p, i) => `${i + 1}. ${i % 2 ? p : p.toUpperCase()}${i % 4 === 3 ? "\n\n" : "  "}`).join("");
  const lida = conta({ acao: "ler_frase", frase: colada });
  confere("frase", lida.codigo === 0 && lida.saida.identidade === gerou.saida.identidade, JSON.stringify(lida.saida));
  confere("frase", lida.saida.publica === criou.saida.pedido.chave_publica, "a chave pública da frase não é a da conta");
  const trocou = conta({ acao: "criar", identidade: lida.saida.identidade, email: "caio@exemplo.com", senha: "senha nova do caio", desafio: acaso(32), acaso: acaso(28) });
  confere("frase", trocou.codigo === 0 && trocou.saida.pedido.chave_publica === lida.saida.publica && trocou.saida.pkcs8 === criou.saida.pkcs8, JSON.stringify(trocou.saida));
  conta({ acao: "derivar", senha: "senha nova do caio", sal: trocou.saida.pedido.sal });
  const reaberto = conta({ acao: "abrir", cofre: trocou.saida.pedido.cofre, chave_publica: lida.saida.publica });
  confere("frase", reaberto.saida.identidade === gerou.saida.identidade, "o cofre da senha nova não abre");
  const errada = [...palavras];
  errada[4] = "xyzwq";
  const recusa = conta({ acao: "ler_frase", frase: errada.join(" ") });
  confere("frase", recusa.codigo === 1 && recusa.saida.erro === "frase-palavras" && recusa.saida.erradas?.[0]?.posicao === 5 && recusa.saida.erradas[0].sugestao === null, JSON.stringify(recusa.saida));
  const curta = conta({ acao: "ler_frase", frase: palavras.slice(1).join(" ") });
  confere("frase", curta.saida.erro === "frase-quantidade" && curta.saida.achadas === 23, JSON.stringify(curta.saida));
}

// 6. O perfil inteiro (2.0.2): a imagem selada e aberta, a maior que cabe
// (10 MiB, para a memória do .wasm crescer de verdade), a regra do perfil e o
// item na lista.
{
  const { createHash } = await import("node:crypto");
  const dono = b64(new Uint8Array(32).fill(0x24));
  const png = new Uint8Array(10 * 1024 * 1024);
  png.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const selou = conta({ acao: "imagem_selar", identidade: dono, bytes: b64(png), tipo: "image/png", acaso: acaso(12) });
  confere("imagem", selou.codigo === 0 && selou.saida.sha256 === createHash("sha256").update(png).digest("hex"), JSON.stringify(selou.saida).slice(0, 200));
  const abriu = conta({ acao: "imagem_abrir", identidade: dono, cifrado: selou.saida.cifrado });
  confere("imagem", abriu.codigo === 0 && abriu.saida.tipo === "image/png" && abriu.saida.bytes === b64(png), "a maior imagem não volta igual");
  const outra = conta({ acao: "imagem_abrir", identidade: b64(new Uint8Array(32).fill(0x25)), cifrado: selou.saida.cifrado });
  confere("imagem", outra.saida.erro === "nao-abre", JSON.stringify(outra.saida));
  const trocado = conta({ acao: "imagem_selar", identidade: dono, bytes: b64(png.slice(0, 64)), tipo: "image/webp", acaso: acaso(12) });
  confere("imagem", trocado.saida.erro === "imagem-tipo", JSON.stringify(trocado.saida));

  const perfil = {
    revisao: 0, nome_exibido: " Ana ", pronomes: "ela/dela", status: "", bio: "um\ndois", cor: "#B48CFF", efeito: "Brilho",
    foto: { id: acaso(32), tipo: "image/png", bytes: png.length, sha256: selou.saida.sha256 }, capa: null,
  };
  const validou = conta({ acao: "perfil_validar", perfil });
  confere("perfil", validou.codigo === 0 && validou.saida.perfil.nome_exibido === "Ana" && validou.saida.perfil.cor === "#b48cff", JSON.stringify(validou.saida));
  const recusou = conta({ acao: "perfil_validar", perfil: { ...perfil, efeito: "Fogo" } });
  confere("perfil", recusou.saida.erro === "perfil-invalido" && recusou.saida.campo === "efeito", JSON.stringify(recusou.saida));
  const mudou = conta({
    acao: "listas_mudar", identidade: dono, lista: null,
    conteudo: { tipo: "perfil_completo", ...perfil }, agora_ms: Date.now(), aparelho: "navegador",
  });
  confere("perfil", mudou.codigo === 0 && mudou.saida.perfil?.revisao === 1 && mudou.saida.perfil?.foto?.sha256 === selou.saida.sha256, JSON.stringify(mudou.saida.perfil));
}

if (falhas.length) {
  console.error(`conta: ${falhas.length} falha(s)\n${falhas.join("\n")}`);
  process.exit(1);
}
console.log("conta: o vetor fixo, o cofre, a chave no WebCrypto, as listas, criar pela página, a frase do «esqueci a senha» e o perfil inteiro com as imagens, dentro do .wasm");
