// SEELE — o perfil público (0.19, `docs/0.19/perfis-oficiais.md` §5).
//
// O PERFIS deixou de ser MOD: o servidor 0.19 guarda nome exibido, pronomes,
// status, bio, cor, efeito, foto e capa de cada pessoa (protocolo 12), e esta
// casca os desenha. Aqui moram:
//
// - **o armazém**, alimentado pelo `perfis` quando o `perfis_revision` do
//   retrato anda (o acordo do `cargos_revision`), e as imagens, pedidas uma vez
//   por hash pelo `imagem_do_perfil` e guardadas por ele para sempre;
// - **a precedência** (§5.2): `fotoOficial`/`capaOficial` são o segundo degrau
//   de `aplicarAvatar`/`aplicarCapa` (`tela-sessao.js`) — a contribuição de
//   outro MOD vence, por ser escolha de quem hospeda; depois o perfil; depois o
//   ícone nativo; por fim as iniciais;
// - **o diretório**, com uma linha por pessoa no Ramal. A capa fica na ficha
//   e na prévia viva do editor;
// - **o editor**, que é o «Seu perfil» (`#perfil`, `camada-nomear.js`) com os
//   campos do perfil: a abertura, a saída única e o SALVAR moram lá; o que é do
//   perfil — os campos, a prévia, as imagens, as recusas por campo — mora aqui.
//
// E **o selo do perfil** (2.0.2): «Premium» ou «Premium · Beta tester», ao
// lado do nome no cartão, na lista de pessoas e no «Seu perfil». O núcleo já
// conferiu cada selo contra a chave do serviço de contas e o relógio (o
// `selos` só devolve os que valem); aqui ele só é desenhado, e o próprio é
// publicado a cada leitura (`publicar_selo`, que não envia nada repetido).
//
// **Num servidor 0.18 nada disto aparece.** O `perfis_revision` fica em zero
// (o servidor 11 não manda `Perfis`), o armazém fica vazio, e o MOD PERFIS,
// que ali ainda roda, segue desenhando pelas contribuições como sempre.

"use strict";

/** A cor de quem nunca escolheu uma: a do MOD, que a migração manteve. */
const COR_PADRAO_DO_PERFIL = "#f2521f";

/** As oito amostras de cor do editor (§5.4, item 7). */
const AMOSTRAS_DE_COR = Object.freeze([
  "#f2521f", "#f47732", "#ffd166", "#6bffb6", "#4fd1c5", "#2f8fe0", "#b48cff", "#eae3cf",
]);

/** Os efeitos, na ordem das pílulas; o nome é o do fio (`Efeito`). A
 * «Prisma» (2.0.3) é da turma beta: a pílula só aparece com o próprio selo da
 * turma, e quem vê só a desenha com o selo da pessoa conferido. */
const EFEITOS_DO_PERFIL = Object.freeze(["Nenhum", "Aurora", "Brilho", "Pulso", "Prisma"]);

/** Os selos, pelo `tipo` que o Rust dá, e o glifo de cada um. A roseta é o
 * Premium; o hexágono é a turma beta (2.0.3). */
const GLIFO_DO_SELO = Object.freeze({ premium: "selo", premium_beta: "selo-beta", beta: "selo-turma" });

/** Se o selo é da turma beta: é o que libera a moldura Prisma (2.0.3). */
function seloDaTurma(selo) {
  return selo?.tipo === "premium_beta" || selo?.tipo === "beta";
}

/** Se **esta conta** tem o selo da turma agora (o `meu_selo`, conferido). A
 * escolha «Mostrar o selo no perfil» não entra: esconder o selo é esconder a
 * regalia, e a Prisma publicada sem selo seria Aurora para todo mundo. */
function souDaTurma() {
  return seloDaTurma(meuSeloDaConta) && Boolean(meuSeloDaConta?.mostrar);
}

/** O que o armazém sabe da sessão da vista. */
const perfisOficiais = {
  /** `String(pessoa)` → `PerfilNaTela`, como o `perfis` devolve. */
  porPessoa: new Map(),
  /** O `perfis_revision` da última leitura pedida; `null` relê no próximo quadro. */
  marca: null,
  /** A leitura em curso, ou `null`. */
  lendo: null,
  relerDepois: false,
  /** `perfis_revision > 0`: o servidor fala o protocolo 12 e mandou a lista. */
  disponivel: false,
  /** Os lados do próprio perfil que a migração deixou para trás. */
  pendencia: [],
  /** Quem usa esta janela, no servidor da vista. */
  me: null,
  /** `String(pessoa)` → `{ tipo, nome }`, os selos que valem (`selos`, 2.0.2). */
  selos: new Map(),
};

/**
 * **O selo desta conta**, como o `meu_selo` o deu: `{ tipo, nome, mostrar }`,
 * ou `null` antes da primeira leitura. É o que o «Seu perfil» mostra fora de
 * um servidor (o perfil padrão) e o que CONFIGURAÇÕES › CONTA oferece esconder.
 */
let meuSeloDaConta = null;

/** De quanto em quanto tempo o próprio selo é publicado de novo, mesmo parado. */
const RENOVAR_O_SELO_MS = 60 * 60 * 1000;

/** O relógio da publicação de hora em hora (`publicarOSelo`), ou `null`. */
let renovacaoDoSelo = null;

/**
 * **As imagens, pelo hash** — o endereço delas, que não muda: a mesma imagem
 * nunca é pedida duas vezes nesta janela. `{ estado, url, estatico, falhouEm }`.
 */
const imagensDosPerfis = new Map();

/** Quantas imagens o mapa segura antes de esquecer as mais antigas. */
const TETO_DE_IMAGENS_DOS_PERFIS = 400;

/** Uma imagem que falhou é pedida de novo depois disto, e não a cada quadro. */
const ESPERA_DEPOIS_DA_FALHA_MS = 30_000;

/** O perfil oficial de uma pessoa, ou `null`. */
function perfilOficial(id) {
  if (id === null || id === undefined || id === "") return null;
  return perfisOficiais.porPessoa.get(String(id)) ?? null;
}

/** Se o servidor da vista tem perfis oficiais (protocolo 12). */
function perfisOficiaisDisponiveis() {
  return perfisOficiais.disponivel;
}

/**
 * A imagem pronta de um lado do perfil, ou `null` — e, quando ainda não foi
 * pedida, o pedido. Quem chama desenha o degrau seguinte enquanto isso, e o
 * redesenho vem quando ela chegar.
 */
function imagemOficialPronta(id, lado) {
  const perfil = perfilOficial(id);
  const imagem = lado === "Capa" ? perfil?.capa : perfil?.foto;
  if (!imagem?.hash) return null;
  const guardada = imagensDosPerfis.get(imagem.hash);
  if (guardada?.estado === "pronta") return guardada;
  const podeTentar = !guardada
    || (guardada.estado === "falhou" && Date.now() - guardada.falhouEm > ESPERA_DEPOIS_DA_FALHA_MS);
  if (podeTentar) carregarImagemDoPerfil(perfil.pessoa, lado, imagem);
  return null;
}

/** A foto oficial em `data:`, ou `null` (o degrau 2 de `aplicarAvatar`). */
function fotoOficial(id) {
  return imagemOficialPronta(id, "Foto")?.url ?? null;
}

/** A capa oficial `{ url, estatico }`, ou `null` (o degrau 2 de `aplicarCapa`). */
function capaOficial(id) {
  const pronta = imagemOficialPronta(id, "Capa");
  return pronta ? { url: pronta.url, estatico: pronta.estatico } : null;
}

/** O primeiro quadro de uma imagem animada, para o movimento reduzido. */
async function quadroParadoDoPerfil(url) {
  const imagem = new Image();
  imagem.src = url;
  try {
    await imagem.decode();
  } catch {
    return null;
  }
  return typeof quadroEstatico === "function" ? quadroEstatico(imagem) : null;
}

/** Esquece as imagens mais antigas quando o mapa passa do teto. */
function podarImagensDosPerfis() {
  while (imagensDosPerfis.size > TETO_DE_IMAGENS_DOS_PERFIS) {
    const primeira = imagensDosPerfis.keys().next().value;
    imagensDosPerfis.delete(primeira);
  }
}

/**
 * Pede uma imagem pelo hash. `Mudou` quer dizer que o perfil trocou a imagem
 * entre a leitura e o pedido: o armazém relê, e a nova vem pelo hash novo.
 * Qualquer outra falha é dita no console e tentada de novo mais tarde — uma
 * foto que não chega não pode ser uma pergunta sem dado dias depois.
 */
async function carregarImagemDoPerfil(pessoa, lado, imagem) {
  const registro = { estado: "carregando", url: null, estatico: null, falhouEm: 0 };
  imagensDosPerfis.set(imagem.hash, registro);
  podarImagensDosPerfis();
  try {
    const url = await invoke("imagem_do_perfil", { pessoa, lado, hash: imagem.hash });
    registro.url = url;
    // Só GIF e WebP animam; das outras, a própria imagem já é o quadro parado.
    const animada = /gif|webp/.test(imagem.tipo ?? "");
    registro.estatico = animada ? await quadroParadoDoPerfil(url) : url;
    registro.estado = "pronta";
  } catch (falha) {
    if (falha === "Mudou" || falha?.Mudou !== undefined) {
      imagensDosPerfis.delete(imagem.hash);
      perfisOficiais.marca = null;
      return;
    }
    console.warn(`imagem_do_perfil (${lado} de ${pessoa}):`, falha);
    registro.estado = "falhou";
    registro.falhouEm = Date.now();
    return;
  }
  agendarRedesenhoDosPerfis();
}

/**
 * **O armazém acompanha o retrato**, chamado por `desenhar` a cada quadro: a
 * lista é relida só quando a marca anda, e uma leitura por vez.
 */
function sincronizarPerfis(snapshot) {
  if (!snapshot) return;
  const marca = Number(snapshot.perfis_revision ?? 0);
  const pendencia = Array.isArray(snapshot.pendencia_do_perfil) ? snapshot.pendencia_do_perfil : [];
  let mudou = false;
  if (perfisOficiais.me !== (snapshot.me ?? null)) {
    perfisOficiais.me = snapshot.me ?? null;
    mudou = true;
    // Uma sessão nova na vista: quem hospeda lê o relatório da migração.
    if (perfisOficiais.me !== null && typeof desenharRelatorioDosPerfis === "function") {
      desenharRelatorioDosPerfis().catch((falha) => console.warn("relatório dos perfis:", falha));
    }
  }
  const disponivel = marca > 0;
  if (perfisOficiais.disponivel !== disponivel) {
    perfisOficiais.disponivel = disponivel;
    mudou = true;
  }
  if (pendencia.join() !== perfisOficiais.pendencia.join()) {
    perfisOficiais.pendencia = [...pendencia];
    mudou = true;
  }
  if (mudou) agendarRedesenhoDosPerfis();
  if (marca === perfisOficiais.marca) return;
  if (perfisOficiais.lendo) {
    perfisOficiais.relerDepois = true;
    return;
  }
  perfisOficiais.marca = marca;
  if (!disponivel) {
    if (perfisOficiais.porPessoa.size > 0) {
      perfisOficiais.porPessoa = new Map();
      agendarRedesenhoDosPerfis();
    }
    return;
  }
  perfisOficiais.lendo = lerOsPerfis().finally(() => {
    perfisOficiais.lendo = null;
    if (perfisOficiais.relerDepois) {
      perfisOficiais.relerDepois = false;
      perfisOficiais.marca = null;
      if (typeof desenhado !== "undefined" && desenhado) sincronizarPerfis(desenhado);
    }
  });
}

async function lerOsPerfis() {
  let lista;
  try {
    lista = await invoke("perfis");
  } catch (falha) {
    // A leitura que falhou é dita, e tentada de novo no próximo quadro depois
    // de um respiro: nada de uma volta de IPC por quadro.
    console.warn("perfis:", falha);
    setTimeout(() => {
      perfisOficiais.marca = null;
    }, 2000);
    return;
  }
  const novo = new Map();
  for (const perfil of Array.isArray(lista) ? lista : []) novo.set(String(perfil.pessoa), perfil);
  perfisOficiais.porPessoa = novo;
  await lerOsSelos();
  agendarRedesenhoDosPerfis();
  avisarQuemEsperaOPerfil();
  // **O perfil padrão** (`perfil-padrao.js`): com a lista nova, a conferência
  // de «não tenho perfil aqui» e de «este servidor segue o padrão».
  // Depois de quem esperava esta lista seguir (o SALVAR do editor, que desliga
  // o «segue» deste servidor antes de a conferência o ler).
  if (typeof conferirOPadrao === "function") {
    setTimeout(() => conferirOPadrao().catch((falha) => console.warn("perfil padrão:", falha)), 0);
  }
}

// ------------------------------------------------------------ o selo do perfil

/**
 * **Os selos da sessão**, relidos com os perfis (um `SeloDoMembro` sobe o
 * mesmo `perfis_revision`), e o próprio publicado em seguida. Um servidor 17
 * devolve a lista vazia e recusa a publicação com `ServidorAntigo`: os dois
 * calam. Nunca falha: um selo que não veio é um nome sem selo.
 */
async function lerOsSelos() {
  let lista = [];
  try {
    lista = await invoke("selos");
  } catch (falha) {
    console.warn("selos:", falha);
  }
  const novo = new Map();
  for (const selo of Array.isArray(lista) ? lista : []) novo.set(String(selo.pessoa), { tipo: selo.tipo, nome: selo.nome });
  perfisOficiais.selos = novo;
  publicarOSelo();
}

/**
 * **Publica o próprio selo** no servidor da vista, ou o tira (a escolha
 * «Mostrar o selo no perfil», ou sem selo). O Rust confere o que o servidor já
 * guarda e não envia o mesmo de novo, então chamar a cada leitura é barato.
 */
async function publicarOSelo() {
  if (!perfisOficiais.disponivel) return;
  // O selo vence em sete dias e o núcleo o renova um dia antes: a publicação
  // de hora em hora leva o renovado aos servidores abertos mesmo sem ninguém
  // mexer nos perfis. Armada na primeira publicação, e não ao carregar.
  if (renovacaoDoSelo === null && typeof setInterval === "function") {
    renovacaoDoSelo = setInterval(() => publicarOSelo(), RENOVAR_O_SELO_MS);
  }
  try {
    await invoke("publicar_selo");
  } catch (falha) {
    if (falha === "ServidorAntigo" || falha?.ServidorAntigo !== undefined) return;
    console.warn("publicar_selo:", falha);
  }
}

/**
 * O selo que vale para `id` nesta sessão, `{ tipo, nome }`, ou `null`. O
 * selo dos **outros** some quando quem vê o desligou (2.0.6, «Selo no perfil
 * das pessoas», `efeitoDosOutrosLigado`); o próprio fica.
 */
function seloDe(id) {
  const outro = String(id) !== String(perfisOficiais.me ?? "");
  if (outro && typeof efeitoDosOutrosLigado === "function" && !efeitoDosOutrosLigado("selo")) return null;
  return seloConferidoDe(id);
}

/** O selo conferido de `id`, mesmo com os selos dos outros escondidos: é o
 * que libera a Prisma (esconder o selo não troca a moldura de ninguém). */
function seloConferidoDe(id) {
  if (id === null || id === undefined || id === "") return null;
  return perfisOficiais.selos.get(String(id)) ?? null;
}

// Quem vê mudou os efeitos dos outros: os selos e as molduras de novo.
document.addEventListener("seele:efeitos-dos-outros", () => {
  if (typeof agendarRedesenhoDosPerfis === "function") agendarRedesenhoDosPerfis();
});

/** Relê o selo desta conta (`meu_selo`) e redesenha quem o mostra. */
async function lerMeuSelo() {
  try {
    meuSeloDaConta = await invoke("meu_selo");
  } catch (falha) {
    console.warn("meu_selo:", falha);
    return meuSeloDaConta;
  }
  mostrarAPilulaDaPrisma();
  agendarRedesenhoDosPerfis();
  return meuSeloDaConta;
}

/**
 * **O selo, desenhado.** `selo` é `{ tipo, nome }`. Na forma `"icone"` (a
 * lista de pessoas), só o glifo, com o nome no `aria-label` do desenho e no
 * `title` da caixa — sem texto dentro, para a busca da lista, que lê o
 * `textContent` do nome, não achar «Premium» em quem tem o selo; na
 * forma `"pastilha"` (o cartão, o «Seu perfil», a conta), o glifo e o nome
 * escrito, e o glifo calado. Um tipo desconhecido não desenha nada.
 */
function marcaDoSelo(selo, forma = "pastilha") {
  const nomeDoGlifo = selo && Object.hasOwn(GLIFO_DO_SELO, selo.tipo) ? GLIFO_DO_SELO[selo.tipo] : null;
  if (!nomeDoGlifo || !selo.nome) return null;
  if (forma === "icone") {
    const caixa = elemento("span", "selo-icone");
    caixa.dataset.selo = selo.tipo;
    caixa.title = selo.nome;
    caixa.append(glifo(nomeDoGlifo, selo.nome));
    return caixa;
  }
  const pastilha = elemento("span", "selo-pastilha");
  pastilha.dataset.selo = selo.tipo;
  pastilha.append(glifo(nomeDoGlifo), elemento("span", "selo-pastilha-nome", selo.nome));
  return pastilha;
}

/**
 * O selo que o «Seu perfil» mostra na prévia: o que esta sessão tem para mim
 * (o que os outros veem); fora de um servidor, o da conta, se a pessoa quer
 * mostrá-lo.
 */
function seloDoEditor(modo) {
  if (modo !== "padrao") {
    const daSessao = seloDe(perfisOficiais.me);
    if (daSessao) return daSessao;
  }
  return meuSeloDaConta?.mostrar && meuSeloDaConta.tipo ? meuSeloDaConta : null;
}

/** A sessão acabou: o armazém da próxima começa vazio. As imagens ficam (o hash é o endereço). */
function esquecerOsPerfis() {
  perfisOficiais.porPessoa = new Map();
  perfisOficiais.selos = new Map();
  perfisOficiais.marca = null;
  perfisOficiais.relerDepois = false;
  perfisOficiais.disponivel = false;
  perfisOficiais.pendencia = [];
  perfisOficiais.me = null;
  if (typeof esquecerOPadraoDaSessao === "function") esquecerOPadraoDaSessao();
  fecharDiretorioDosPerfis();
  fecharFolhaDoPerfil();
  desenharEntradaDosPerfis();
  const relatorio = $("relatorio-perfis");
  if (relatorio) relatorio.hidden = true;
}

/** Um redesenho por quadro, por mais imagens e listas que cheguem nele. */
let redesenhoDosPerfisAgendado = false;
function agendarRedesenhoDosPerfis() {
  if (redesenhoDosPerfisAgendado) return;
  redesenhoDosPerfisAgendado = true;
  requestAnimationFrame(() => {
    redesenhoDosPerfisAgendado = false;
    redesenharOsPerfis();
  });
}

/** Tudo o que mostra um perfil, com o armazém de agora. */
function redesenharOsPerfis() {
  if (typeof redesenharAsPessoas === "function") redesenharAsPessoas();
  if (typeof redesenharAvatares === "function") redesenharAvatares();
  if (typeof redesenharCapas === "function") redesenharCapas();
  document.querySelectorAll("[data-moldura-do-perfil]").forEach((no) => vestirMolduraDoPerfil(no, no.dataset.molduraDoPerfil));
  desenharEntradaDosPerfis();
  if (diretorioDosPerfisAberto()) desenharDiretorioDosPerfis();
  if (folhaDoPerfil.id !== null) desenharFolhaDoPerfil();
  if (editorDoPerfil.aberto) atualizarEditorDoPerfil();
}

// --------------------------------------------------------- a moldura do efeito

/**
 * **A moldura do efeito** (§5.2): um anel na cor da pessoa em volta da foto,
 * animado pela folha do produto (`perfis.css`), que para com o movimento
 * reduzido. Só em volta da foto do perfil: quando outro MOD dá o avatar, a
 * moldura do perfil em volta dele seria o perfil assinando o que não é dele.
 */
function vestirMolduraDoPerfil(no, id, perfil = perfilOficial(id), selo = seloConferidoDe(id)) {
  if (!no) return no;
  no.dataset.molduraDoPerfil = id === null || id === undefined ? "" : String(id);
  const doMod = typeof avatarContribuido === "function" && id !== null && id !== undefined && id !== ""
    ? avatarContribuido(String(id)) : null;
  let efeito = !doMod && perfil?.efeito && perfil.efeito !== "Nenhum" ? perfil.efeito.toLowerCase() : null;
  // A Prisma (2.0.3) só com o selo da turma conferido para esta pessoa (na
  // prévia do editor, o que o cartão mostra); sem ele, a Aurora, que é o que
  // um app antigo também desenha.
  if (efeito === "prisma" && !seloDaTurma(selo)) efeito = "aurora";
  if (efeito) {
    no.dataset.efeito = efeito;
    no.style.setProperty("--perfil-cor", perfil.cor || COR_PADRAO_DO_PERFIL);
  } else {
    delete no.dataset.efeito;
    no.style.removeProperty("--perfil-cor");
  }
  return no;
}

// ------------------------------------------------------------------ o cartão

/** O apelido e a tag de uma pessoa, como o servidor a apresenta. */
function apelidoETagDe(id) {
  const par = typeof identidadesApresentadas !== "undefined" ? identidadesApresentadas?.[String(id)] : null;
  if (Array.isArray(par)) return { apelido: par[0] ?? "", tag: par[1] ?? "" };
  // Um membro FORA DO AR sem identidade apresentada: o apelido da lista de
  // membros (2.0.5), e não «pessoa 7».
  const membro = typeof foraDoAr !== "undefined" ? foraDoAr.find((m) => String(m.id) === String(id)) : null;
  const antigo = !membro && typeof mensagens !== "undefined"
    ? mensagens.find((fala) => String(fala.author) === String(id))?.author_nickname : null;
  const nome = typeof apelidoApresentado === "function" ? apelidoApresentado(Number(id), membro?.nickname ?? antigo ?? "") : "";
  return { apelido: nome || `pessoa ${id}`, tag: "" };
}

/** Se o servidor já disse quem a pessoa é (`IdentidadeApresentada`, protocolo 11 em diante). */
function identidadeConhecida(id) {
  return typeof identidadesApresentadas !== "undefined" && Array.isArray(identidadesApresentadas?.[String(id)]);
}

/** A linha «pronomes · status», ou vazio. */
function linhaDoPerfil(perfil) {
  return [perfil?.pronomes, perfil?.status].map((parte) => (parte ?? "").trim()).filter(Boolean).join(" · ");
}

/**
 * **O cartão de uma pessoa**: a capa recortada ao fundo de uma faixa (nunca
 * dita o tamanho), a foto com a moldura, o nome exibido, o apelido#tag, a
 * linha de pronomes e status e a bio. A capa e a foto passam por
 * `vestirCapa`/`vestirAvatar`: a mesma precedência e o mesmo teto de capas
 * animadas de toda a tela.
 *
 * `perfil` é o do armazém, ou o rascunho do editor (a prévia viva).
 */
function montarCartaoDoPerfil(id, { perfil = perfilOficial(id), comoBotao = false, comBio = true, apelido: apelidoDado = null, tag: tagDada = null, imagens = null, selo = seloDe(id) } = {}) {
  // `apelido` e `imagens` são do **perfil padrão** (`perfil-padrao.js`), que
  // não é de pessoa nenhuma de servidor nenhum: o apelido vem do campo, e a
  // foto e a capa, dos `data:` que esta máquina guarda. Na prévia do editor
  // dentro do servidor, o apelido é o do campo e a tag é a da chave: o nome
  // que o SALVAR vai registrar, com a tag que o servidor mantém.
  const { apelido, tag } = apelidoDado === null ? apelidoETagDe(id) : { apelido: apelidoDado, tag: tagDada ?? "" };
  const nome = perfil?.nome_exibido?.trim() || apelido;
  const raiz = elemento(comoBotao ? "button" : "article", "perfil-cartao");
  raiz.dataset.pessoa = String(id);
  raiz.style.setProperty("--perfil-cor", perfil?.cor || COR_PADRAO_DO_PERFIL);
  if (perfisNoRamal()) {
    raiz.classList.add("perfil-resumo");
    raiz.dataset.matiz = matizDoPerfil(id);
    if (perfil?.cor) raiz.dataset.comCor = "sim";
  }
  if (comoBotao) {
    raiz.type = "button";
    raiz.setAttribute("aria-label", FRASES_DOS_PERFIS.verPerfilDe(nome));
  }
  const capa = elemento("span", "perfil-cartao-capa");
  capa.setAttribute("aria-hidden", "true");
  const foto = elemento("span", "perfil-cartao-foto", iniciaisDoApelido(apelido));
  foto.setAttribute("aria-hidden", "true");
  if (imagens) {
    vestirComAsImagensDoPadrao(capa, foto, imagens);
    vestirMolduraDoPerfil(foto, null, perfil, selo);
    // Sem a marca: o redesenho dos perfis relê a moldura pelo id, e o padrão não tem id.
    delete foto.dataset.molduraDoPerfil;
  } else {
    // Sem capa, a faixa já pinta a cor do perfil (`--perfil-cor`, a do
    // rascunho na prévia): a camada de cor de `aplicarCapa`, que lê a cor do
    // armazém, mostraria a cor de antes enquanto se escolhe outra.
    capa.dataset.corPropria = "sim";
    vestirCapa(capa, id);
    vestirAvatar(foto, id);
    // A Prisma lê o selo conferido, mesmo com os selos dos outros escondidos.
    vestirMolduraDoPerfil(foto, id, perfil, selo ?? seloConferidoDe(id));
  }
  const nomes = elemento("span", "perfil-cartao-nomes");
  nomes.append(
    elemento("span", "perfil-cartao-nome", nome),
    elemento("span", "perfil-cartao-apelido", tag ? `${apelido}#${tag}` : apelido),
  );
  if (String(id) === String(perfisOficiais.me)) nomes.append(elemento("span", "perfil-cartao-voce", FRASES_DOS_PERFIS.voce));
  // O selo (2.0.2) embaixo do apelido, com o nome escrito: no cartão há lugar
  // para a palavra, e ela diz o que a forma só sugere.
  const marca = marcaDoSelo(selo);
  if (marca) nomes.append(marca);
  const corpo = elemento("span", "perfil-cartao-corpo");
  corpo.append(foto, nomes);
  const linha = linhaDoPerfil(perfil);
  if (linha) corpo.append(elemento("span", "perfil-cartao-linha", linha));
  if (comBio && perfil?.bio?.trim()) corpo.append(elemento("span", "perfil-cartao-bio", perfil.bio.trim()));
  raiz.append(capa, corpo);
  return raiz;
}

/**
 * A foto e a capa do perfil padrão num cartão: direto, sem a precedência (o
 * padrão não tem MOD nem ícone nativo por cima) e sem `data-pessoa-da-capa`,
 * que o redesenho das capas releria por um id que o padrão não tem.
 */
function vestirComAsImagensDoPadrao(capa, foto, { foto: urlDaFoto = null, capa: urlDaCapa = null } = {}) {
  if (urlDaCapa) {
    const camada = elemento("span", "capa-camada");
    camada.setAttribute("aria-hidden", "true");
    if (typeof porImagemQueSeMexe === "function") porImagemQueSeMexe(camada, urlDaCapa, { fundo: true });
    else camada.style.backgroundImage = `url(${urlDaCapa})`;
    capa.prepend(camada);
    capa.dataset.comCapa = "sim";
  }
  if (urlDaFoto) {
    // Um GIF anima, e para com o movimento reduzido (`base.js`).
    if (typeof porImagemQueSeMexe === "function") porImagemQueSeMexe(foto, urlDaFoto, { fundo: true });
    else foto.style.backgroundImage = `url(${urlDaFoto})`;
    foto.dataset.comRetrato = "sim";
    foto.textContent = "";
  }
}

// -------------------------------------------- a entrada «Perfis» e a pendência

/**
 * A entrada fixa «Perfis» na coluna do servidor, acima de «DOS MODS» (§9, Q5),
 * e o aviso gentil da pendência da migração logo abaixo dela. Escondidas num
 * servidor sem perfis oficiais.
 */
function desenharEntradaDosPerfis() {
  const lista = $("lista-perfis-navegacao");
  if (!lista) return;
  lista.hidden = !perfisOficiais.disponivel;
  const entrada = $("perfis-entrada");
  if (entrada) {
    if (diretorioDosPerfisAberto()) entrada.setAttribute("aria-current", "page");
    else entrada.removeAttribute("aria-current");
  }
  const aviso = $("perfis-pendencia");
  if (aviso) {
    const lados = perfisOficiais.disponivel ? perfisOficiais.pendencia : [];
    // A falha de aplicar o perfil padrão aqui (`perfil-padrao.js`) usa o mesmo
    // aviso gentil quando a migração não deixou nada: o produto que sabe que
    // não aplicou diz isso onde se olha, e não só no editor.
    const falhaDoPadrao = perfisOficiais.disponivel && typeof falhaDoPadraoNaVista === "function"
      ? falhaDoPadraoNaVista() : null;
    const texto = lados.length ? FRASES_DOS_PERFIS.pendenciaAviso(lados)
      : falhaDoPadrao ? FRASES_DOS_PERFIS.padrao.aviso : "";
    aviso.hidden = texto === "";
    aviso.textContent = texto;
  }
  $("tela-sessao")?.classList.toggle("com-diretorio-de-perfis", diretorioDosPerfisAberto());
}

// ------------------------------------------------------------- o diretório

/**
 * A folha do celular, quando a casca é a dele: o ajudante só existe lá
 * (`celular-folhas.js`). O desktop não lê a marca da casca.
 */
const folhaDoCelular = () => globalThis.CELULAR?.ajudante("folhaDeConteudo") ?? null;

/** O navegador largo continua com a apresentação dele. */
function perfisNoRamal() {
  return $("tela-sessao")?.dataset.moldura === "ramal" || Boolean(folhaDoCelular());
}

/** As mesmas três combinações de iniciais dos ramais de voz (celular-servidor.js). */
const matizDoPerfil = (id) => String(Number(id) % 5);

/**
 * Quem aparece no diretório: quem tem perfil, quem está no servidor agora e
 * quem é membro e está FORA DO AR (2.0.5: «os perfis das pessoas devem ser
 * possíveis de ver quando estão offline»). O cartão de um membro sem perfil é
 * a foto (a imagem nativa, `aplicarAvatar`) e o apelido.
 */
function pessoasDoDiretorio() {
  const ids = new Set(perfisOficiais.porPessoa.keys());
  const retrato = typeof desenhado !== "undefined" ? desenhado : null;
  for (const pessoa of retrato?.presentes ?? []) if (pessoa?.id !== undefined && pessoa?.id !== null) ids.add(String(pessoa.id));
  for (const membro of typeof foraDoAr !== "undefined" ? foraDoAr : []) if (membro?.id !== undefined && membro?.id !== null) ids.add(String(membro.id));
  const eu = perfisOficiais.me === null ? null : String(perfisOficiais.me);
  if (eu !== null) ids.add(eu);
  const nome = (id) => (perfilOficial(id)?.nome_exibido || apelidoETagDe(id).apelido).toLocaleLowerCase();
  return [...ids].sort((a, b) => {
    if (a === eu) return -1;
    if (b === eu) return 1;
    const comA = perfilOficial(a) ? 0 : 1;
    const comB = perfilOficial(b) ? 0 : 1;
    return comA - comB || nome(a).localeCompare(nome(b));
  });
}

function diretorioDosPerfisAberto() {
  const pagina = $("perfis-diretorio");
  return Boolean(pagina && !pagina.hidden);
}

/** No diretório do Ramal não se cria nem se veste uma capa por membro. */
function linhaDoDiretorio(id) {
  const perfil = perfilOficial(id);
  const { apelido, tag } = apelidoETagDe(id);
  const nome = perfil?.nome_exibido?.trim() || apelido;
  const botao = elemento("button", "perfis-linha");
  botao.type = "button";
  botao.dataset.pessoa = String(id);
  botao.dataset.matiz = matizDoPerfil(id);
  botao.setAttribute("aria-label", FRASES_DOS_PERFIS.verPerfilDe(nome));

  const avatar = elemento("span", "perfis-avatar", iniciaisDoApelido(apelido));
  avatar.setAttribute("aria-hidden", "true");
  vestirAvatar(avatar, id);
  vestirMolduraDoPerfil(avatar, id);

  const nomes = elemento("span", "perfis-nomes");
  nomes.append(elemento("span", "perfis-nome", nome));
  if (String(id) === String(perfisOficiais.me)) nomes.append(elemento("span", "perfis-eu", FRASES_DOS_PERFIS.voce));
  const selo = marcaDoSelo(seloDe(id));
  if (selo) nomes.append(selo);
  nomes.append(elemento("span", "perfis-tag", tag ? `${apelido}#${tag}` : apelido));
  botao.append(avatar, nomes);

  const recado = linhaDoPerfil(perfil);
  const bio = perfil?.bio?.trim();
  if (recado || bio) {
    const texto = elemento("span", "perfis-texto");
    if (recado) texto.append(elemento("span", "perfis-recado", recado));
    if (bio) texto.append(elemento("span", "perfis-bio", bio));
    botao.append(texto);
  }
  return botao;
}

function listaDosPerfis() {
  const emLinhas = perfisNoRamal();
  const lista = elemento("ul", emLinhas ? "perfis-lista" : "perfis-grade");
  const ids = pessoasDoDiretorio();
  for (const id of ids) {
    const item = elemento("li", emLinhas ? "perfis-item" : "perfis-grade-item");
    const botao = emLinhas ? linhaDoDiretorio(id) : montarCartaoDoPerfil(id, { comoBotao: true });
    botao.addEventListener("click", () => abrirPerfilDaPessoa(id));
    item.append(botao);
    lista.append(item);
  }
  return { lista, quantos: ids.length };
}

function desenharDiretorioDosPerfis() {
  const corpo = $("perfis-diretorio-corpo");
  if (!corpo) return;
  const { lista, quantos } = listaDosPerfis();
  $("perfis-diretorio-sub").textContent = FRASES_DOS_PERFIS.diretorioSub(quantos);
  const vazio = perfisOficiais.porPessoa.size === 0;
  const nota = elemento("p", "nota perfis-diretorio-vazio", FRASES_DOS_PERFIS.diretorioVazio);
  nota.hidden = !vazio;
  corpo.replaceChildren(nota, lista);
}

/**
 * **Abre o diretório**: no desktop e no navegador largo, uma página na coluna
 * central, por cima da conversa (como a página de um MOD); no celular, uma
 * folha que cresce com a lista, aberta pela entrada de AJUSTES.
 */
function abrirDiretorioDosPerfis() {
  if (typeof CASCA !== "undefined" && CASCA.modaisDoServidor) return CASCA.modaisDoServidor.pessoas(true);
  const folha = folhaDoCelular();
  if (folha) {
    const { lista, quantos } = listaDosPerfis();
    const editar = elemento("button", "botao-fantasma perfis-editar-o-seu", FRASES_DOS_PERFIS.editarOSeu);
    editar.type = "button";
    editar.prepend(glifo("lapis"));
    editar.addEventListener("click", () => abrirPerfil());
    const sub = elemento("p", "nota perfis-diretorio-sub", FRASES_DOS_PERFIS.diretorioSub(quantos));
    folha({
      id: "cel-folha-perfis",
      titulo: FRASES_DOS_PERFIS.diretorioTitulo,
      conteudo: [sub, editar, lista],
    });
    return;
  }
  // Uma página de MOD aberta sai, como a conversa: o centro é um lugar só.
  if (typeof mostrarDestinoNativo === "function") mostrarDestinoNativo();
  $("perfis-diretorio").hidden = false;
  desenharDiretorioDosPerfis();
  desenharEntradaDosPerfis();
  $("perfis-diretorio-titulo").focus?.();
}

function fecharDiretorioDosPerfis() {
  const pagina = $("perfis-diretorio");
  if (!pagina || pagina.hidden) return;
  pagina.hidden = true;
  $("perfis-diretorio-corpo")?.replaceChildren();
  desenharEntradaDosPerfis();
}

// ------------------------------------------------- a folha de outra pessoa

/** A folha aberta: de quem, e o foco de antes. */
const folhaDoPerfil = { id: null, focoAntes: null };

/**
 * **O perfil de outra pessoa** (§5.3): no desktop, uma folha à direita no
 * lugar do painel PESSOAS; no celular, uma folha que sobe da borda. Capa,
 * foto, nome exibido, apelido#tag, pronomes, status e bio.
 */
function abrirPerfilDaPessoa(id) {
  if (id === null || id === undefined) return;
  // **0.19, pedido do dono: um modal, e não a folha à direita.** A ficha da
  // pessoa (`abrirFichaDaPessoa`, em `tela-sessao.js`) traz este mesmo
  // conteúdo (`conteudoDaFolhaDoPerfil`) num modal centrado no desktop, e na
  // folha que sobe da borda no celular — com o volume e o MODERAR junto.
  if (typeof abrirFichaDaPessoa === "function") {
    abrirFichaDaPessoa(id);
    return;
  }
  const folha = folhaDoCelular();
  if (folha) {
    const { apelido } = apelidoETagDe(id);
    const nome = perfilOficial(id)?.nome_exibido || apelido;
    folha({
      id: "cel-folha-perfil",
      titulo: FRASES_DOS_PERFIS.perfilDe(nome),
      conteudo: conteudoDaFolhaDoPerfil(id),
    });
    return;
  }
  folhaDoPerfil.focoAntes = document.activeElement;
  folhaDoPerfil.id = String(id);
  $("perfil-folha").hidden = false;
  desenharFolhaDoPerfil();
  $("perfil-folha-fechar").focus();
}

function conteudoDaFolhaDoPerfil(id) {
  const perfil = perfilOficial(id);
  const nos = [montarCartaoDoPerfil(id, { comBio: true })];
  if (!perfil) nos.push(elemento("p", "nota perfil-folha-vazia", FRASES_DOS_PERFIS.semPerfil));
  if (String(id) === String(perfisOficiais.me)) {
    const editar = elemento("button", "botao-fantasma perfis-editar-o-seu", FRASES_DOS_PERFIS.editarOSeu);
    editar.type = "button";
    editar.addEventListener("click", () => abrirPerfil());
    nos.push(editar);
  }
  return nos;
}

function desenharFolhaDoPerfil() {
  const id = folhaDoPerfil.id;
  if (id === null) return;
  const { apelido } = apelidoETagDe(id);
  const nome = perfilOficial(id)?.nome_exibido || apelido;
  $("perfil-folha-titulo").textContent = FRASES_DOS_PERFIS.perfilDe(nome);
  $("perfil-folha-fechar").setAttribute("aria-label", FRASES_DOS_PERFIS.fecharPerfilDe(nome));
  $("perfil-folha-corpo").replaceChildren(...conteudoDaFolhaDoPerfil(id));
}

function fecharFolhaDoPerfil() {
  const folha = $("perfil-folha");
  if (!folha || folha.hidden) {
    folhaDoPerfil.id = null;
    return;
  }
  folha.hidden = true;
  folhaDoPerfil.id = null;
  $("perfil-folha-corpo").replaceChildren();
  const antes = folhaDoPerfil.focoAntes;
  folhaDoPerfil.focoAntes = null;
  if (typeof focavel === "function" && focavel(antes)) antes.focus();
}

// ---------------------------------------------------------------- o editor

/**
 * O que o editor sabe: se está aberto no modo do perfil, o perfil como ele
 * estava ao abrir (`base`, para saber o que mudou e com que revisão gravar), e
 * quem espera o desfecho de um SALVAR.
 */
const editorDoPerfil = {
  aberto: false,
  /**
   * O nome que o campo mostrou ao abrir: o nome exibido do perfil, ou o
   * apelido quando o perfil não tem um. É contra ele que «tem alteração» se
   * mede — um perfil cujo nome exibido difere do apelido abre sem alteração, e
   * o SALVAR alinha os dois.
   */
  nomeNoCampo: "",
  /**
   * `true` quando os campos do perfil aparecem: no servidor da vista com
   * perfis oficiais (`modo` `"oficial"`) e na tela inicial, onde o que se
   * edita é o perfil padrão desta máquina (`modo` `"padrao"`).
   */
  oficial: false,
  /** `"oficial"`, `"padrao"` ou `"nativo"` (o «Seu perfil» de sempre: imagem e apelido). */
  modo: "nativo",
  base: null,
  apelido: "",
  esperando: [],
  estadoDaImagem: { Foto: "", Capa: "" },
  /** O lado cujo ESCOLHER espera o foco de volta, depois do passo de recorte; ou `null`. */
  focoNoEscolher: null,
};

/** Os campos do editor, pelo nome do campo no fio (`CampoDoPerfil`). */
const CAMPOS_DO_EDITOR = Object.freeze({
  // Um nome só (0.19): o campo do nome é o do apelido, e a recusa do
  // `nome_exibido` volta a ele.
  NomeExibido: { id: "perfil-apelido", chave: "nome_exibido" },
  Pronomes: { id: "perfil-pronomes", chave: "pronomes" },
  Status: { id: "perfil-status", chave: "status" },
  Bio: { id: "perfil-bio", chave: "bio" },
  Cor: { id: "perfil-cor-hex", chave: "cor" },
});

/** Os textos de um perfil (ou do padrão, para quem ainda não tem). */
function textosDoPerfil(perfil) {
  return {
    nome_exibido: perfil?.nome_exibido ?? "",
    pronomes: perfil?.pronomes ?? "",
    status: perfil?.status ?? "",
    bio: perfil?.bio ?? "",
    cor: (perfil?.cor ?? COR_PADRAO_DO_PERFIL).toLowerCase(),
    efeito: perfil?.efeito ?? "Nenhum",
  };
}

/** O que está escrito no editor agora, no formato do `gravar_perfil`. */
function entradaDoEditor() {
  const efeito = document.querySelector("#perfil-efeitos [aria-pressed='true']")?.dataset.efeito ?? "Nenhum";
  return {
    nome_exibido: $("perfil-apelido").value,
    pronomes: $("perfil-pronomes").value,
    status: $("perfil-status").value,
    bio: $("perfil-bio").value,
    cor: $("perfil-cor-hex").value.trim().toLowerCase(),
    efeito,
  };
}

/** Dois conjuntos de textos dizem o mesmo (aparados, como o servidor grava). */
function mesmosTextos(a, b) {
  return ["nome_exibido", "pronomes", "status", "bio"].every((k) => (a[k] ?? "").trim() === (b[k] ?? "").trim())
    && (a.cor ?? "").toLowerCase() === (b.cor ?? "").toLowerCase()
    && a.efeito === b.efeito;
}

/** Se o editor tem alguma coisa escrita que ainda não foi salva. */
function perfilTemAlteracoes() {
  if (!editorDoPerfil.aberto) return false;
  if ($("perfil-apelido").value.trim() !== editorDoPerfil.nomeNoCampo.trim()) return true;
  return editorDoPerfil.oficial
    && !mesmosTextos(entradaDoEditor(), { ...editorDoPerfil.base, nome_exibido: editorDoPerfil.nomeNoCampo });
}

/**
 * **Prepara o editor ao abrir** (`abrirPerfil`). Com perfis oficiais, os
 * campos aparecem e começam com o perfil de agora. **Fora de sessão**, com o
 * perfil padrão desta máquina lido (`padrao`, de `perfil-padrao.js`), os
 * mesmos campos editam o padrão. Num servidor 0.18 (ou sem padrão legível), o
 * «Seu perfil» é o de sempre: a imagem desta máquina e o apelido.
 */
function prepararOEditorDoPerfil(snapshot, apelido, padrao = null) {
  const noServidor = Boolean(snapshot && perfisOficiais.disponivel && snapshot.me !== null && snapshot.me !== undefined);
  const modo = noServidor ? "oficial" : !snapshot && padrao ? "padrao" : "nativo";
  const oficial = modo !== "nativo";
  editorDoPerfil.aberto = true;
  editorDoPerfil.oficial = oficial;
  editorDoPerfil.modo = modo;
  editorDoPerfil.apelido = apelido ?? "";
  editorDoPerfil.nomeNoCampo = editorDoPerfil.apelido;
  editorDoPerfil.estadoDaImagem = { Foto: "", Capa: "" };
  // O selo da conta para a prévia (2.0.2): chega depois, e redesenha.
  if (oficial) lerMeuSelo();
  const raiz = $("perfil");
  raiz.dataset.oficial = oficial ? "sim" : "nao";
  raiz.dataset.modo = modo;
  for (const no of raiz.querySelectorAll("[data-so-oficial]")) no.hidden = !oficial;
  $("perfil-imagem").hidden = oficial;
  mostrarRodapeDeSaida(false);
  limparErrosDoEditor();
  // O andamento das imagens é de uma abertura: a seguinte começa limpa.
  for (const id of ["perfil-foto-estado", "perfil-capa-estado"]) {
    $(id).dataset.frase = "";
    $(id).dataset.tomDaFrase = "";
  }
  if (!oficial) {
    editorDoPerfil.base = null;
    if (typeof desenharFaixaDoPadrao === "function") desenharFaixaDoPadrao();
    return;
  }
  const fonte = modo === "padrao" ? padrao : perfilOficial(snapshot.me);
  editorDoPerfil.base = { ...textosDoPerfil(fonte), revisao: fonte?.revisao ?? 0 };
  preencherOEditor(editorDoPerfil.base);
  atualizarEditorDoPerfil();
}

/** As imagens que o editor mostra agora: as do perfil do servidor, ou as do padrão. */
function imagensDoEditor() {
  if (editorDoPerfil.modo === "padrao") {
    const padrao = typeof perfilPadraoAtual === "function" ? perfilPadraoAtual() : null;
    return { foto: padrao?.foto ?? null, capa: padrao?.capa ?? null, pessoa: null };
  }
  const atual = perfilOficial(perfisOficiais.me);
  return { foto: atual?.foto ?? null, capa: atual?.capa ?? null, pessoa: atual?.pessoa ?? null };
}

function preencherOEditor(textos) {
  // **Um nome só**: o nome exibido, e o apelido quando o perfil não tem um.
  const nome = (textos.nome_exibido ?? "").trim() || editorDoPerfil.apelido;
  $("perfil-apelido").value = nome;
  editorDoPerfil.nomeNoCampo = nome;
  $("perfil-pronomes").value = textos.pronomes;
  $("perfil-status").value = textos.status;
  $("perfil-bio").value = textos.bio;
  escolherACor(textos.cor);
  escolherOEfeito(textos.efeito);
  contarABio();
}

/** O editor fechou: nada mais espera por ele. */
function soltarOEditorDoPerfil() {
  editorDoPerfil.aberto = false;
  editorDoPerfil.oficial = false;
  editorDoPerfil.modo = "nativo";
  for (const esperando of editorDoPerfil.esperando.splice(0)) esperando({ fechou: true });
}

function escolherACor(cor) {
  const valor = /^#[0-9a-fA-F]{6}$/.test(cor ?? "") ? cor.toLowerCase() : (cor ?? "");
  $("perfil-cor-hex").value = valor;
  for (const amostra of $("perfil-amostras").querySelectorAll("button[data-cor]")) {
    amostra.setAttribute("aria-checked", amostra.dataset.cor === valor ? "true" : "false");
  }
}

function escolherOEfeito(efeito) {
  for (const pilula of $("perfil-efeitos").querySelectorAll("button[data-efeito]")) {
    pilula.setAttribute("aria-pressed", pilula.dataset.efeito === efeito ? "true" : "false");
  }
  mostrarAPilulaDaPrisma();
}

/**
 * **A pílula «Prisma»** (2.0.3) só aparece com o selo da turma desta conta, ou
 * quando ela já é a escolha guardada: sair da turma não apaga a escolha (quem
 * vê desenha Aurora até o selo voltar), e a pessoa ainda a vê marcada.
 */
function mostrarAPilulaDaPrisma() {
  const pilula = document.querySelector("#perfil-efeitos button[data-efeito='Prisma']");
  if (!pilula) return;
  pilula.hidden = !souDaTurma() && pilula.getAttribute("aria-pressed") !== "true";
}

/** O contador da bio, em code points, como o servidor conta. */
function contarABio() {
  const max = FRASES_DOS_PERFIS.limites.Bio;
  const n = [...$("perfil-bio").value].length;
  const contador = $("perfil-bio-contador");
  contador.textContent = FRASES_DOS_PERFIS.contador(n, max);
  contador.dataset.passou = n > max ? "sim" : "nao";
}

/** Redesenha a prévia, os blocos das imagens e a pendência com o armazém de agora. */
function atualizarEditorDoPerfil() {
  if (typeof desenharFaixaDoPadrao === "function") desenharFaixaDoPadrao();
  if (!editorDoPerfil.aberto || !editorDoPerfil.oficial) return;
  const me = perfisOficiais.me;
  const imagens = imagensDoEditor();
  // A prévia viva: o rascunho dos textos, com as imagens que valem agora.
  const rascunho = { ...entradaDoEditor(), foto: imagens.foto, capa: imagens.capa };
  if (!/^#[0-9a-f]{6}$/.test(rascunho.cor)) rascunho.cor = editorDoPerfil.base?.cor ?? COR_PADRAO_DO_PERFIL;
  const previa = $("perfil-previa-cartao");
  const cartao = editorDoPerfil.modo === "padrao"
    ? montarCartaoDoPerfil(null, {
      perfil: rascunho,
      apelido: $("perfil-apelido").value.trim() || editorDoPerfil.apelido || "?",
      imagens: { foto: imagens.foto?.url || null, capa: imagens.capa?.url || null },
      selo: seloDoEditor("padrao"),
    })
    : montarCartaoDoPerfil(me, {
      perfil: rascunho,
      apelido: $("perfil-apelido").value.trim() || editorDoPerfil.apelido || "?",
      tag: apelidoETagDe(me).tag,
      selo: seloDoEditor("servidor"),
    });
  // A amostra inicial do seletor não é uma cor escolhida pela pessoa.
  // Na primeira edição, a prévia começa como a ficha sem capa.
  if (typeof CASCA !== "undefined" && CASCA.perfilDesktop) {
    const apelido = cartao.querySelector(".perfil-cartao-apelido");
    if (apelido && apelido.textContent === cartao.querySelector(".perfil-cartao-nome")?.textContent) apelido.remove();
  }
  if (cartao.dataset.comCor && editorDoPerfil.modo === "oficial"
      && rascunho.cor === COR_PADRAO_DO_PERFIL && !perfilOficial(me)?.cor) {
    delete cartao.dataset.comCor;
  }
  previa.replaceChildren(cartao);
  for (const lado of ["Foto", "Capa"]) desenharBlocoDaImagem(lado, imagens);
}

/**
 * O bloco de uma imagem: a amostra, os botões, a nota de formato e o estado.
 * `imagens` é o que `imagensDoEditor` dá: as do servidor (pelo hash, pedidas
 * pela ponte) ou as do padrão (já em `data:`).
 */
function desenharBlocoDaImagem(lado, imagens) {
  const prefixo = lado === "Capa" ? "perfil-capa" : "perfil-foto";
  const amostra = $(`${prefixo}-amostra`);
  const imagem = lado === "Capa" ? imagens?.capa : imagens?.foto;
  let url = null;
  if (imagem && editorDoPerfil.modo === "padrao") {
    url = imagem.url || null;
  } else if (imagem) {
    const pronta = imagemOficialPronta(imagens.pessoa, lado);
    url = lado === "Capa" ? (pronta?.estatico ?? pronta?.url) : pronta?.url;
  }
  if (url) {
    amostra.style.backgroundImage = `url(${url})`;
    amostra.dataset.tem = "sim";
    amostra.textContent = "";
  } else {
    amostra.style.removeProperty("background-image");
    amostra.dataset.tem = "nao";
    amostra.textContent = lado === "Foto" ? iniciaisDoApelido($("perfil-apelido").value || editorDoPerfil.apelido || "?") : "";
  }
  $(`${prefixo}-remover`).disabled = !imagem || editorDoPerfil.estadoDaImagem[lado] === "enviando";
  $(`${prefixo}-escolher`).disabled = editorDoPerfil.estadoDaImagem[lado] === "enviando";
  // Depois do passo de recorte, o foco volta ao ESCOLHER assim que ele religa
  // (`escolherERecortar`) — se ninguém o levou para outro lugar nesse meio.
  if (editorDoPerfil.focoNoEscolher === lado && !$(`${prefixo}-escolher`).disabled) {
    editorDoPerfil.focoNoEscolher = null;
    const solto = !document.activeElement || document.activeElement === document.body;
    if (solto && !$("perfil").hidden) $(`${prefixo}-escolher`).focus({ preventScroll: true });
  }
  // O estado do bloco: a recusa ou o andamento, e, sem nada disso, a pendência
  // da migração. Sempre no próprio bloco, onde se acabou de apertar.
  const estado = $(`${prefixo}-estado`);
  const frase = estado.dataset.frase ?? "";
  const pendente = editorDoPerfil.modo === "oficial" && perfisOficiais.pendencia.includes(lado) && !imagem;
  const texto = frase || (pendente ? FRASES_DOS_PERFIS.pendencia(lado) : "");
  estado.textContent = texto;
  estado.hidden = texto === "";
  estado.dataset.tom = estado.dataset.tomDaFrase || (pendente ? "pendencia" : "");
}

/** Escreve (ou limpa) a frase do bloco de uma imagem. */
function dizerNoBlocoDaImagem(lado, frase, tom = "") {
  const estado = $(lado === "Capa" ? "perfil-capa-estado" : "perfil-foto-estado");
  estado.dataset.frase = frase;
  estado.dataset.tomDaFrase = tom;
  desenharBlocoDaImagem(lado, imagensDoEditor());
}

/**
 * **O seletor e, depois, o passo de recorte** (1.0.1, `camada-recorte.js`).
 * `escolher_imagem_para_recortar` abre o seletor — é a primeira coisa que
 * acontece no gesto, como o navegador exige —, confere a imagem e devolve a
 * prévia; a camada de recorte devolve o pedaço. Resolve com
 * `{ alca, recorte }`, o que os comandos de mandar e de guardar recebem, ou com
 * `null` quando a pessoa desiste (do seletor ou do recorte): nada muda, e a
 * imagem que esperava é solta. A recusa da imagem (o HEIC pelo nome) rejeita.
 */
async function escolherERecortar(lado) {
  const escolhida = await invoke("escolher_imagem_para_recortar", { lado });
  if (!escolhida?.escolheu) return null;
  const recorte = await recortarAImagem({ lado, ...escolhida });
  // **O teclado volta ao ESCOLHER do lado.** O botão fica desligado enquanto a
  // imagem anda, e um botão desligado perde o foco: o recorte, ao fechar, não
  // tem a quem devolvê-lo. Assim que o bloco o religar, é nele que se está.
  editorDoPerfil.focoNoEscolher = lado;
  if (!recorte) {
    invoke("esquecer_imagem_a_recortar", { alca: escolhida.alca })
      .catch((falha) => console.warn("esquecer_imagem_a_recortar:", falha));
    return null;
  }
  return { alca: escolhida.alca, recorte };
}

/**
 * **Devolve a vez à tela antes do trabalho pesado.** Recortar e reduzir, no
 * navegador, é o `.wasm` na linha principal (uma foto grande leva um tempo que
 * se vê): sem um quadro no meio, o diálogo de recorte que acabou de fechar
 * ficaria parado na tela, e o «Enviando…» só apareceria quando já não
 * adiantasse. O prazo é para a janela escondida, onde o quadro não vem.
 */
function depoisDeDesenhar() {
  return new Promise((seguir) => {
    requestAnimationFrame(() => requestAnimationFrame(seguir));
    setTimeout(seguir, 120);
  });
}

/**
 * **ESCOLHER manda na hora, depois do recorte** (F4: a imagem sobe ao
 * confirmar): o bloco diz «Abrindo a imagem…», «Enviando…» e depois «enviada»,
 * ou a recusa — o HEIC pelo nome.
 */
async function escolherImagemDoPerfil(lado) {
  if (typeof CASCA !== "undefined" && CASCA.perfilDesktop && !CASCA.perfilDesktop.podeGravar()) return;
  // Na tela inicial, a imagem vai para o perfil padrão desta máquina.
  if (editorDoPerfil.modo === "padrao") return escolherImagemDoPadrao(lado);
  editorDoPerfil.estadoDaImagem[lado] = "enviando";
  dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.abrindo);
  let feito;
  try {
    const escolhida = await escolherERecortar(lado);
    if (!escolhida) {
      editorDoPerfil.estadoDaImagem[lado] = "";
      dizerNoBlocoDaImagem(lado, "");
      return;
    }
    dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.enviando);
    await depoisDeDesenhar();
    if (typeof CASCA !== "undefined" && CASCA.perfilDesktop && !CASCA.perfilDesktop.podeGravar()) {
      editorDoPerfil.estadoDaImagem[lado] = "";
      dizerNoBlocoDaImagem(lado, "");
      return;
    }
    feito = await invoke("enviar_imagem_do_perfil", { lado, alca: escolhida.alca, recorte: escolhida.recorte });
  } catch (falha) {
    console.warn(`enviar_imagem_do_perfil (${lado}):`, falha);
    editorDoPerfil.estadoDaImagem[lado] = "";
    dizerNoBlocoDaImagem(lado, fraseDaImagemDoPerfil(falha), "erro");
    return;
  }
  editorDoPerfil.estadoDaImagem[lado] = "";
  const nota = lado === "Foto" && feito.icone_nativo ? ` ${FRASES_DOS_PERFIS.iconeAntigo}` : "";
  dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.enviada(lado) + nota, "feito");
  anunciar(FRASES_DOS_PERFIS.enviada(lado));
  // Mexer no perfil aqui é personalizar este servidor: ele deixa de seguir o padrão.
  if (typeof deixarDeSeguirOPadrao === "function") deixarDeSeguirOPadrao();
}

/** ESCOLHER na tela inicial: o seletor, a conferência, o recorte, e a imagem guardada no padrão. */
async function escolherImagemDoPadrao(lado) {
  editorDoPerfil.estadoDaImagem[lado] = "enviando";
  dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.abrindo);
  try {
    const escolhida = await escolherERecortar(lado);
    if (!escolhida) {
      editorDoPerfil.estadoDaImagem[lado] = "";
      dizerNoBlocoDaImagem(lado, "");
      return;
    }
    dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.padrao.guardando);
    await depoisDeDesenhar();
    await invoke("guardar_imagem_do_perfil_padrao", { lado, alca: escolhida.alca, recorte: escolhida.recorte });
    await lerOPerfilPadrao();
  } catch (falha) {
    console.warn(`guardar_imagem_do_perfil_padrao (${lado}):`, falha);
    editorDoPerfil.estadoDaImagem[lado] = "";
    dizerNoBlocoDaImagem(lado, fraseDaImagemDoPerfil(falha), "erro");
    return;
  }
  editorDoPerfil.estadoDaImagem[lado] = "";
  dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.padrao.guardada(lado), "feito");
  atualizarEditorDoPerfil();
  anunciar(FRASES_DOS_PERFIS.padrao.guardada(lado));
}

async function removerImagemDoPerfil(lado) {
  if (typeof CASCA !== "undefined" && CASCA.perfilDesktop && !CASCA.perfilDesktop.podeGravar()) return;
  const doPadrao = editorDoPerfil.modo === "padrao";
  editorDoPerfil.estadoDaImagem[lado] = "enviando";
  dizerNoBlocoDaImagem(lado, FRASES_DOS_PERFIS.removendo);
  try {
    if (doPadrao) {
      await invoke("tirar_imagem_do_perfil_padrao", { lado });
      await lerOPerfilPadrao();
    } else {
      await invoke("tirar_imagem_do_perfil", { lado });
    }
    editorDoPerfil.estadoDaImagem[lado] = "";
    const frase = doPadrao ? FRASES_DOS_PERFIS.padrao.removida(lado) : FRASES_DOS_PERFIS.removida(lado);
    dizerNoBlocoDaImagem(lado, frase, "feito");
    anunciar(frase);
    if (doPadrao) atualizarEditorDoPerfil();
    else if (typeof deixarDeSeguirOPadrao === "function") deixarDeSeguirOPadrao();
  } catch (falha) {
    console.warn(`tirar_imagem_do_perfil (${lado}):`, falha);
    editorDoPerfil.estadoDaImagem[lado] = "";
    dizerNoBlocoDaImagem(lado, fraseDaImagemDoPerfil(falha), "erro");
  }
}

// -------------------------------------------------------- as recusas, por campo

function limparErrosDoEditor() {
  for (const { id } of Object.values(CAMPOS_DO_EDITOR)) {
    const erro = $(`${id}-erro`);
    if (erro) {
      erro.hidden = true;
      erro.textContent = "";
    }
    $(id)?.removeAttribute("aria-invalid");
  }
  const geral = $("perfil-erro");
  geral.hidden = true;
  geral.textContent = "";
  $("perfil-recarregar").hidden = true;
}

/** A frase de um `ErroDeCampo`. */
function fraseDoCampo({ campo, motivo }) {
  const f = FRASES_DOS_PERFIS.campo;
  if (motivo === "Longo") return f.Longo(FRASES_DOS_PERFIS.limites[campo] ?? "");
  if (motivo === "Formato") return f.Formato;
  return campo === "Bio" ? f.Controle : f.ControleSemQuebra;
}

/** **Cada recusa volta ao campo dela** (§5.4), e o foco vai à primeira. */
function mostrarErrosDeCampo(campos) {
  let primeiro = null;
  for (const erro of campos ?? []) {
    const alvo = CAMPOS_DO_EDITOR[erro.campo];
    if (!alvo) continue;
    const onde = $(`${alvo.id}-erro`);
    onde.textContent = fraseDoCampo(erro);
    onde.hidden = false;
    $(alvo.id).setAttribute("aria-invalid", "true");
    primeiro ??= $(alvo.id);
  }
  primeiro?.focus();
}

function mostrarErroDoPerfil(frase, { recarregar = false } = {}) {
  const geral = $("perfil-erro");
  geral.textContent = frase;
  geral.hidden = false;
  $("perfil-recarregar").hidden = !recarregar;
}

// ------------------------------------------------------------- o nome
//
// **Um nome só** (0.19, pedido do dono). O editor tinha o apelido e o nome
// exibido, e a lista mostrava os dois; agora o campo é um, e o SALVAR o manda
// ao registro do servidor (`SetNickname`, que mantém a tag da chave) e depois
// ao perfil (`GravarPerfil`, o `nome_exibido`). A regra é a mais estrita das
// duas: não vazio, o teto do fio do apelido (em bytes, lido da FFI pelo
// `passaDoTeto`), os caracteres que o perfil recusa e o limite do nome exibido.

/**
 * Se `c` é recusado no nome: o `seele_proto::perfil::e_recusado` fora da bio
 * (os controles C0 e C1, U+061C, LRM/RLM, U+202A–202E e U+2066–2069; a quebra
 * de linha é um C0). O guarda `o_nome_recusa_os_mesmos_caracteres_que_o_perfil`
 * o confere contra o Rust, código a código.
 */
function caractereRecusadoNoNome(c) {
  const n = c.codePointAt(0);
  return n <= 0x1f || (n >= 0x7f && n <= 0x9f) || n === 0x061c || n === 0x200e || n === 0x200f
    || (n >= 0x202a && n <= 0x202e) || (n >= 0x2066 && n <= 0x2069);
}

/**
 * **A conferência do nome antes de qualquer pedido**: a frase da recusa, ou
 * `null`. `nome` já vem aparado, como os dois lados gravam.
 */
async function conferirONome(nome) {
  const f = FRASES_DOS_PERFIS;
  if (nome === "") return f.nome.vazio;
  if ([...nome].some(caractereRecusadoNoNome)) return f.campo.ControleSemQuebra;
  const grandeDemais = typeof passaDoTeto === "function" ? await passaDoTeto("apelido", nome) : null;
  if (grandeDemais) return grandeDemais;
  if ([...nome].length > f.limites.NomeExibido) return f.campo.Longo(f.limites.NomeExibido);
  return null;
}

/** Diz no campo do nome por que ele não passou, e leva o teclado até lá. */
function dizerNoNome(frase) {
  const onde = $("perfil-apelido-erro");
  onde.textContent = frase;
  onde.hidden = false;
  $("perfil-apelido").setAttribute("aria-invalid", "true");
  $("perfil-apelido").focus();
}

/** Quem espera a recusa de um `SetNickname` (o `PedidoRecusado` do servidor). */
const esperandoOApelido = new Set();

/**
 * **O nome ao registro do servidor, e o desfecho.** O `SetNickname` não tem
 * resposta: o sim é a identidade apresentada da pessoa (`[base, tag]`)
 * passar a ter este nome; o não é o aviso `PedidoRecusado` do `SetNickname`,
 * que só quem pediu recebe; e sem nenhum dos dois, o prazo. `{ ok }` ou
 * `{ frase }` — e quem recebe a frase não grava o perfil: um nome exibido que
 * o registro recusou seria o nome divergente que este pedido veio acabar.
 */
async function mandarONomeAoServidor(nome, { carimbo = null, prazoMs = 10_000 } = {}) {
  let feito = false;
  let prazo = null;
  let resolver;
  const desfecho = new Promise((r) => { resolver = r; });
  const acabar = (valor) => {
    if (feito) return;
    feito = true;
    clearTimeout(prazo);
    esperandoOApelido.delete(recusar);
    resolver(valor);
  };
  const recusar = (causa) => acabar({ frase: FRASES_DOS_PERFIS.nome.recusado(causa) });
  const olhar = () => {
    if (feito) return;
    if (apelidoETagDe(perfisOficiais.me).apelido.trim() === nome) return acabar({ ok: true });
    setTimeout(olhar, 50);
  };
  esperandoOApelido.add(recusar);
  prazo = setTimeout(() => acabar({ frase: FRASES_DOS_PERFIS.nome.semResposta }), prazoMs);
  try {
    await invoke("escolher_apelido", carimbo ? { apelido: nome, carimbo } : { apelido: nome });
  } catch (falha) {
    console.warn("escolher_apelido:", falha);
    acabar({ frase: fraseDeErro(falha), falha });
    return desfecho;
  }
  olhar();
  return desfecho;
}

// ------------------------------------------------------------- o SALVAR

/** Acorda quem espera o desfecho de um SALVAR, com o armazém novo. */
function avisarQuemEsperaOPerfil(evento = null) {
  for (const esperando of [...editorDoPerfil.esperando]) esperando(evento);
  // E quem aplica o perfil padrão (`perfil-padrao.js`), que espera o mesmo.
  if (typeof avisarQuemAplicaOPadrao === "function") avisarQuemAplicaOPadrao(evento);
}

/**
 * **O desfecho de um `GravarPerfil`**: o servidor não responde ao pedido, ele
 * difunde o `PerfilMudou` (o sim) ou manda o `PerfilRecusado` só a quem pediu
 * (o não). Espera um dos dois, ou o prazo.
 */
function esperarODesfechoDoPerfil(entrada, revisao) {
  return new Promise((resolver) => {
    let feito = false;
    const acabar = (valor) => {
      if (feito) return;
      feito = true;
      clearTimeout(prazo);
      editorDoPerfil.esperando = editorDoPerfil.esperando.filter((f) => f !== olhar);
      resolver(valor);
    };
    const olhar = (evento) => {
      if (evento?.fechou) return acabar({ fechou: true });
      if (evento?.PerfilRecusado) return acabar({ recusa: evento.PerfilRecusado });
      const meu = perfilOficial(perfisOficiais.me);
      if (meu && meu.revisao > revisao && mesmosTextos(textosDoPerfil(meu), entrada)) acabar({ ok: true });
    };
    const prazo = setTimeout(() => acabar({ semResposta: true }), 10_000);
    editorDoPerfil.esperando.push(olhar);
  });
}

/**
 * **A revisão com que gravar.** Trocar a foto ou a capa sobe a revisão, e
 * isso não é conflito: se os textos de agora são os que o editor viu ao abrir,
 * vale a revisão de agora. Se os textos mudaram por baixo (outra janela), vale
 * a de quando abriu — e o servidor responde `RevisaoVelha`, que é a verdade.
 */
function revisaoParaGravar() {
  const atual = perfilOficial(perfisOficiais.me);
  if (atual && mesmosTextos(textosDoPerfil(atual), editorDoPerfil.base)) return atual.revisao;
  return editorDoPerfil.base?.revisao ?? 0;
}

/**
 * **SALVAR, a parte do perfil**: `GravarPerfil` com os textos, se mudaram, e
 * a espera do desfecho. `true` fecha o editor. O nome já foi antes ao registro
 * do servidor (`SetNickname`, por `guardarOApelido`), e só seguiu até aqui
 * porque o servidor o aceitou; as imagens já foram ao escolher.
 */
async function gravarOPerfilOficial() {
  if (!editorDoPerfil.oficial) return true;
  if (editorDoPerfil.modo === "padrao") return gravarOPerfilPadrao();
  limparErrosDoEditor();
  const entrada = entradaDoEditor();
  if (mesmosTextos(entrada, editorDoPerfil.base)) return true;
  const salvar = $("perfil-salvar");
  salvar.disabled = true;
  try {
    let desfecho = await mandarOPerfil(entrada);
    // A troca de imagem desta janela subiu a revisão entre a leitura e o
    // pedido: os textos ainda são os que o editor viu, e o segundo pedido vai
    // com a revisão de agora.
    if (desfecho.recusa?.motivo === "RevisaoVelha"
      && mesmosTextos(textosDoPerfil(perfilOficial(perfisOficiais.me)), editorDoPerfil.base)) {
      desfecho = await mandarOPerfil(entrada);
    }
    if (desfecho.ok) {
      anunciar(FRASES_DOS_PERFIS.salvo);
      // Os textos mudaram aqui: este servidor passa a ter o perfil dele.
      if (typeof deixarDeSeguirOPadrao === "function") deixarDeSeguirOPadrao();
      return true;
    }
    if (desfecho.fechou) return false;
    if (desfecho.semResposta) {
      mostrarErroDoPerfil(FRASES_DOS_PERFIS.semResposta);
      return false;
    }
    const { motivo, campos } = desfecho.recusa;
    if (motivo === "Campos") mostrarErrosDeCampo(campos);
    else if (motivo === "RevisaoVelha") mostrarErroDoPerfil(FRASES_DOS_PERFIS.revisaoVelha, { recarregar: true });
    else mostrarErroDoPerfil(fraseDaImagemDoPerfil({ Recusada: { motivo } }));
    return false;
  } catch (falha) {
    // As recusas antes do fio: a mesma validação do servidor, por campo.
    if (falha?.Campos) {
      mostrarErrosDeCampo(falha.Campos.campos);
      return false;
    }
    console.warn("gravar_perfil:", falha);
    mostrarErroDoPerfil(falha?.ServidorAntigo ? FRASES_DOS_PERFIS.imagem.ServidorAntigo : fraseDeErro(falha));
    return false;
  } finally {
    salvar.disabled = false;
  }
}

/**
 * **SALVAR na tela inicial**: os textos vão ao perfil padrão desta máquina,
 * validados pela regra do servidor — a recusa volta por campo antes de
 * qualquer servidor. Depois, quem segue o padrão o recebe (`perfil-padrao.js`).
 */
async function gravarOPerfilPadrao() {
  limparErrosDoEditor();
  const entrada = entradaDoEditor();
  const salvar = $("perfil-salvar");
  salvar.disabled = true;
  try {
    const salvo = await invoke("gravar_perfil_padrao", { entrada });
    if (typeof padraoMudou === "function") padraoMudou(salvo);
    anunciar(FRASES_DOS_PERFIS.padrao.salvo);
    return true;
  } catch (falha) {
    if (falha?.Campos) {
      mostrarErrosDeCampo(falha.Campos.campos);
      return false;
    }
    console.warn("gravar_perfil_padrao:", falha);
    mostrarErroDoPerfil(fraseDaImagemDoPerfil(falha));
    return false;
  } finally {
    salvar.disabled = false;
  }
}

async function mandarOPerfil(entrada) {
  const revisao = revisaoParaGravar();
  const desfecho = esperarODesfechoDoPerfil(entrada, revisao);
  try {
    await invoke("gravar_perfil", { revisao, entrada });
  } catch (falha) {
    avisarQuemEsperaOPerfil({ fechou: true });
    throw falha;
  }
  return desfecho;
}

/** RECARREGAR, depois de `RevisaoVelha`: o perfil que vale agora, nos campos. */
function recarregarOEditorDoPerfil() {
  if (!editorDoPerfil.aberto || editorDoPerfil.modo !== "oficial") return;
  const atual = perfilOficial(perfisOficiais.me);
  editorDoPerfil.base = { ...textosDoPerfil(atual), revisao: atual?.revisao ?? 0 };
  preencherOEditor(editorDoPerfil.base);
  limparErrosDoEditor();
  atualizarEditorDoPerfil();
}

// ------------------------------------------------- o rodapé que pergunta

/** Troca o rodapé de SALVAR pelo «Descartar alterações?», ou volta. */
function mostrarRodapeDeSaida(perguntando) {
  $("perfil-fim-normal").hidden = perguntando;
  $("perfil-fim-descartar").hidden = !perguntando;
  if (perguntando) $("perfil-continuar").focus();
}

function perguntandoSeDescarta() {
  return !$("perfil-fim-descartar").hidden;
}

// --------------------------------------------------------------- a ligação

/** Os eventos do perfil: a lista andou, ou o servidor recusou um pedido. */
function perfisAoEvento(mensagem) {
  const evento = mensagem?.payload?.evento ?? mensagem?.payload;
  if (!evento || typeof evento !== "object") return;
  if (evento.PerfisChanged) {
    perfisOficiais.marca = null;
    return;
  }
  if (evento.PerfilRecusado) avisarQuemEsperaOPerfil(evento);
  // O servidor não aceitou o nome: quem espera o `SetNickname` ouve por quê.
  const recusa = evento.NoticeRaised?.notice?.reason?.PedidoRecusado;
  if (recusa?.pedido === "SetNickname") {
    for (const recusar of [...esperandoOApelido]) recusar(recusa.causa ?? null);
  }
}
Promise.resolve(listen("seele://event", perfisAoEvento)).catch((falha) => console.warn("perfis: ouvir os eventos", falha));

(() => {
  // A entrada, o diretório e a folha (desktop e navegador largo).
  $("perfis-entrada")?.addEventListener("click", () => {
    if (diretorioDosPerfisAberto()) fecharDiretorioDosPerfis();
    else abrirDiretorioDosPerfis();
  });
  $("perfis-pendencia")?.addEventListener("click", () => abrirPerfil());
  $("perfis-diretorio-voltar")?.addEventListener("click", fecharDiretorioDosPerfis);
  $("perfis-diretorio-editar")?.addEventListener("click", () => abrirPerfil());
  $("perfil-folha-fechar")?.addEventListener("click", fecharFolhaDoPerfil);
  // Uma página de MOD que abre toma o centro: o diretório sai.
  const palco = $("palco-de-paginas");
  if (palco) {
    new MutationObserver(() => {
      if (!palco.hidden) fecharDiretorioDosPerfis();
    }).observe(palco, { attributes: true, attributeFilter: ["hidden"] });
  }
  // O Escape fecha a folha da pessoa quando nenhuma caixa está por cima.
  window.addEventListener("keydown", (evento) => {
    if (evento.key !== "Escape" || folhaDoPerfil.id === null) return;
    if (!$("perfil").hidden || document.querySelector(".camada-nomear:not([hidden]), [aria-modal='true']:not([hidden])")) return;
    evento.preventDefault();
    fecharFolhaDoPerfil();
  });
  // «Ver perfil» de uma linha de pessoa, por delegação: a linha é redesenhada a cada quadro.
  document.addEventListener("click", (evento) => {
    const botao = evento.target.closest?.("button[data-ver-perfil]");
    if (!botao) return;
    evento.preventDefault();
    abrirPerfilDaPessoa(botao.dataset.verPerfil);
  });

  // O editor: os campos redesenham a prévia; as amostras e as pílulas escolhem.
  const amostras = $("perfil-amostras");
  for (const cor of AMOSTRAS_DE_COR) {
    const amostra = elemento("button", "perfil-amostra");
    amostra.type = "button";
    amostra.dataset.cor = cor;
    amostra.setAttribute("role", "radio");
    amostra.setAttribute("aria-checked", "false");
    amostra.setAttribute("aria-label", cor);
    amostra.style.setProperty("--amostra", cor);
    amostra.addEventListener("click", () => {
      escolherACor(cor);
      atualizarEditorDoPerfil();
    });
    amostras.append(amostra);
  }
  const efeitos = $("perfil-efeitos");
  for (const efeito of EFEITOS_DO_PERFIL) {
    // A da turma (Prisma) leva o hexágono antes do nome, e nasce escondida:
    // `mostrarAPilulaDaPrisma` a mostra quando o selo da turma chega.
    const daTurma = efeito === "Prisma";
    const nome = FRASES_DOS_PERFIS.efeitos[efeito];
    const pilula = daTurma
      ? elemento("button", "perfil-segmento perfil-segmento-turma")
      : elemento("button", "perfil-segmento", nome);
    if (daTurma) {
      if (typeof glifo === "function") pilula.append(glifo("selo-turma"));
      pilula.append(elemento("span", null, nome));
      pilula.hidden = true;
    }
    pilula.type = "button";
    pilula.dataset.efeito = efeito;
    pilula.setAttribute("aria-pressed", "false");
    pilula.addEventListener("click", () => {
      escolherOEfeito(efeito);
      atualizarEditorDoPerfil();
    });
    efeitos.append(pilula);
  }
  for (const id of ["perfil-pronomes", "perfil-status", "perfil-bio", "perfil-apelido"]) {
    $(id).addEventListener("input", () => {
      if (id === "perfil-bio") contarABio();
      atualizarEditorDoPerfil();
    });
  }
  $("perfil-cor-hex").addEventListener("input", () => {
    escolherACor($("perfil-cor-hex").value.trim());
    atualizarEditorDoPerfil();
  });
  $("perfil-foto-escolher").addEventListener("click", () => escolherImagemDoPerfil("Foto"));
  $("perfil-capa-escolher").addEventListener("click", () => escolherImagemDoPerfil("Capa"));
  $("perfil-foto-remover").addEventListener("click", () => removerImagemDoPerfil("Foto"));
  $("perfil-capa-remover").addEventListener("click", () => removerImagemDoPerfil("Capa"));
  $("perfil-recarregar").addEventListener("click", recarregarOEditorDoPerfil);
})();
