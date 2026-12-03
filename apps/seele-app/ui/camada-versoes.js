// Versões lado a lado — ADR 0046.
//
// # O que estava faltando
//
// O núcleo (`seele-lancador`) estava pronto, com noventa testes, e **nenhum
// crate dependia dele**. Depois de ligado, ele listava e abria versões
// instaladas — e nada nunca instalava uma, então a lista era sempre vazia e o
// bloco ficava sempre escondido. Um caminho alcançável sobre uma fonte que
// nunca tinha nada é a mesma coisa que caminho nenhum.
//
// Este arquivo fecha as duas pontas que faltavam:
//
// - **baixar uma versão do catálogo**, que é o que faz a lista deixar de ser
//   vazia;
// - **abrir a versão do servidor ao entrar nele**, que é a frase da decisão:
//   «ao conectar, o cliente roda a versão daquele servidor».
//
// # Por que o link, e não o fio
//
// A versão que hospeda viaja no `seele://`, e é lida **antes** de conectar. Um
// servidor de uma versão anterior pode falar um protocolo que este cliente já
// não alcança: ele é recusado com «versão incompatível» sem chegar a dizer uma
// palavra sobre si. O link chega antes disso, por uma conversa, e não depende
// de protocolo nenhum.

"use strict";

/**
 * As frases das recusas do launcher, uma por variante de
 * `versoes::FalhaAoAbrirVersao` e `versoes::FalhaAoBaixarVersao`.
 *
 * Aqui, e não no `FRASES` de `frases.js`, porque aquele arquivo é editado em
 * série por outra frente; estas recusas só aparecem nas telas deste arquivo.
 * Sem «linha» nas frases: o ADR 0033 tirou a palavra da tela.
 */
const FRASES_DA_VERSAO = {
  IdentificadorInvalido: "Não dá para saber qual versão abrir.",
  SemCatalogo:
    "Ainda não temos a lista de versões.\nConecte-se à internet uma vez para baixá-la.",
  NaoPublicada: "Esta versão não existe na lista oficial.",
  LinhaNaoDeclarada: "A lista de versões não diz com qual servidor esta versão funciona.",
  InstalacaoIncompleta:
    "A instalação desta versão ficou incompleta.\nBaixe de novo.",
  ExecutavelAusente: "Esta versão não está mais no computador.\nBaixe de novo.",
  ExecutavelNaoDeclarado:
    "Esta versão não existe para o seu sistema.",
  ExecutavelInvalido:
    "Por segurança, esta versão não foi aberta: a lista aponta para um arquivo fora da pasta dela.",
  InstalacaoAlterada:
    "Esta versão foi alterada depois de instalada e não vai abrir.\nApague em Configurações › Versões; ela é baixada de novo quando precisar.",
  ListaDeRevogacaoRecusada:
    "Não deu para confirmar a lista de versões com problema.\nTente de novo mais tarde.",
  CatalogoNaoRespondeu:
    "Não deu para baixar a lista de versões.\nConfira sua internet e tente de novo daqui a pouco.",
  // O link curto aponta para uma versão anterior ao código do servidor (ADR 0069).
  NaoEntraPorCodigo: "Esta versão do SEELE precisa do link de convite inteiro, não só do código. Peça o link a quem te convidou.",
};

/** A frase de uma recusa do launcher, ou a de sempre quando não é dele. */
function fraseDaVersao(falha) {
  if (typeof falha === "string" && falha in FRASES_DA_VERSAO) {
    return FRASES_DA_VERSAO[falha];
  }
  if (falha && typeof falha === "object") {
    // O link curto que não abre (ADR 0069): a frase do motivo, a do `ler_entrada`.
    if (falha.LinkComErro) return fraseDoCodigoDoServidor(falha.LinkComErro);
    if (falha.LinhaNaoPublicada) {
      return `Não existe versão publicada do servidor ${falha.LinhaNaoPublicada}.`;
    }
    if (falha.Revogada) {
      const { defeito, corrigida_em: corrigida } = falha.Revogada;
      return (
        "Esta versão foi retirada por um problema.\n" +
        `O problema: ${defeito}` +
        (corrigida ? `\nA ${corrigida} corrige.` : "")
      );
    }
    if (falha.NaoInstalada) {
      return falha.NaoInstalada.tem_pacote
        ? "Esta versão ainda não foi baixada."
        : "Esta versão não existe para o seu sistema.";
    }
    if (falha.SemPacoteParaEsteSistema) {
      return "Esta versão não existe para o seu sistema.";
    }
    if (falha.NaoBaixei) return "O download não terminou.\nTente de novo.";
    if (falha.PacoteRecusado) {
      return "O arquivo baixado não passou na verificação de segurança. Nada foi instalado.";
    }
    if (falha.CatalogoNaoServe) return "Não deu para ler a lista de versões.";
    if (falha.NaoIniciou) return "O sistema não deixou abrir a outra janela.";
  }
  return fraseDeErro(falha);
}

/**
 * Pergunta, no painel de servidores, se abre o SEELE do outro servidor.
 *
 * Devolve uma promessa que resolve `true` para ABRIR e `false` para VOLTAR. A
 * frase das conversas vem **antes** (spec 0.16, §1): elas não atravessam de um
 * servidor para o outro.
 */
function confirmarOutraVersao(servidor, perdeConversas, vaiBaixar) {
  const caixa = $("versoes-confirmar");
  const sim = $("versoes-confirmar-sim");
  const nao = $("versoes-confirmar-nao");
  $("versoes-confirmar-frase").textContent =
    `Este servidor usa outra versão. Ele abre em outra janela do SEELE, ` +
    `com as conversas dele. ${CONVERSAS_NAO_PASSAM}` +
    (perdeConversas ? " Neste computador ele ainda não tem conversas." : "");
  $("versoes-confirmar-estado").textContent = "";
  sim.textContent = vaiBaixar ? "Baixar e abrir" : "Abrir";
  sim.hidden = false;
  sim.disabled = false;
  caixa.hidden = false;
  // **O foco vai à pergunta**: ela é a próxima coisa que a pessoa decide, e
  // um diálogo que aparece sem o teclado é um diálogo que o leitor de tela
  // não anuncia.
  sim.focus();
  return new Promise((resolver) => {
    const responder = (resposta) => {
      sim.removeEventListener("click", aoSim);
      nao.removeEventListener("click", aoNao);
      resolver(resposta);
    };
    const aoSim = () => responder(true);
    const aoNao = () => {
      caixa.hidden = true;
      responder(false);
    };
    sim.addEventListener("click", aoSim);
    nao.addEventListener("click", aoNao);
  });
}

/**
 * Entra num servidor de outra linha: abre o SEELE dela, baixando antes se for
 * preciso, já indo para lá.
 *
 * `decisao` é o `versoes::ParaEntrar` que o `analisar_convite` (o link com
 * `v=`) ou o `para_entrar_pela_recusa` (a recusa do servidor) devolveu.
 * **Esta janela não fecha**: quem lançou não segura o processo filho, e fechar
 * daqui deixaria a pessoa sem nada na tela se o outro não subisse.
 *
 * `link` é o `seele://` inteiro, quando houve um: ele leva a outra versão já ao
 * servidor. Sem ele, ela abre na tela de entrada dela.
 *
 * `aoVoltar` devolve a pessoa ao lugar de onde ela veio quando recusa. Sem ele,
 * o campo do painel, que é de onde o link colado veio.
 */
async function entrarPelaLinha(decisao, link, aoVoltar) {
  $("servidores-erro").hidden = true;
  if (decisao.MaisNova) {
    recusarServidor(
      "Este servidor é de uma versão mais nova do SEELE. Atualize o app para entrar nele.",
    );
    return;
  }
  if (decisao.LinhaNaoOferecida) {
    recusarServidor(
      `Este servidor usa a versão ${decisao.LinhaNaoOferecida.linha}, que ` +
        "não tem mais suporte. Peça ao dono do servidor para atualizar.",
    );
    return;
  }
  const dados = decisao.Abrir ?? decisao.Baixar;
  if (!dados) return;
  const vaiBaixar = Boolean(decisao.Baixar);
  if (!(await confirmarOutraVersao(dados.servidor, dados.perde_conversas, vaiBaixar))) {
    if (aoVoltar) aoVoltar();
    else $("servidores-endereco").focus();
    return;
  }

  const sim = $("versoes-confirmar-sim");
  const estado = $("versoes-confirmar-estado");
  sim.disabled = true;
  try {
    if (vaiBaixar) {
      estado.textContent = `Baixando o SEELE ${dados.servidor}…`;
      try {
        await invoke("baixar_versao", { linha: dados.linha });
      } catch (falha) {
        // Já estar guardada não é falha: é a resposta certa para quem apertou
        // duas vezes, e o que se quer depois é abrir.
        if (!(falha && typeof falha === "object" && "JaInstalada" in falha)) throw falha;
      }
    }
    estado.textContent = `Abrindo o SEELE ${dados.servidor}…`;
    await invoke("abrir_versao", {
      versao: null,
      linha: dados.linha,
      hospedar: false,
      nomePublico: null,
      link,
    });
    // **Sem link, ela não vai sozinha ao servidor**, e a frase não promete:
    // uma entrada da lista e um endereço digitado não têm o `seele://` que a
    // outra versão lê no `--entrar`.
    estado.textContent = link
      ? `O SEELE ${dados.servidor} abriu em outra janela, já indo para lá. ` +
        "Esta continua aberta."
      : `O SEELE ${dados.servidor} abriu em outra janela. Entre no servidor ` +
        "por lá, pela lista ou pelo link. Esta continua aberta.";
    sim.hidden = true;
  } catch (falha) {
    estado.textContent = "";
    sim.disabled = false;
    const frase = fraseDaVersao(falha);
    // **Uma falha daqui não volta calada** (medida com tela no Mac, 23/10):
    // ela vai ao `seele.log`, com o motivo e sem o link, que pode levar um
    // convite de uso único; e a frase fica à vista mesmo quando o painel
    // fechou no meio do ABRIR, na linha vermelha da tela de entrada.
    registrarNoAnfitriao(
      "versoes",
      `não abri o SEELE do Servidor ${dados.servidor}: ${JSON.stringify(falha)}`,
      "aviso",
    );
    recusarServidor(frase);
    if ($("servidores").hidden) {
      const erro = $("boot-erro");
      erro.hidden = false;
      erro.textContent = frase;
    }
  }
}

/**
 * O caminho pela recusa (tarefa 13 da F6, passo 5; P8 da F1; ADR 0058).
 *
 * O servidor recusou o número deste app e disse, no byte 0 da resposta, qual
 * fala. **Só com o `servidor` presente** — a FFI o manda só para uma versão que
 * o launcher abre — a casca pergunta ao Rust o que fazer e segue pelo mesmo
 * `entrarPelaLinha` do link com `v=`. Sem ele (um servidor mais novo, ou de
 * antes da 0.15), não há versão a abrir: mais nova quer dizer «atualize», e a
 * frase da recusa é tudo.
 *
 * `link` é o `seele://` colado nesta tentativa, quando houve um. Ele vai ao
 * `abrir_versao` e a nenhum outro lugar: pode levar um convite de uso único,
 * que não foi gasto, porque a recusa por versão vem antes do Hello, e por isso
 * não entra em registro nem em frase.
 *
 * A pergunta mora no painel de servidores, que está fechado na hora da recusa:
 * ele reabre, e o VOLTAR o fecha e devolve o foco ao CONECTAR, de onde a
 * pessoa veio.
 *
 * Responde se ofereceu.
 */
async function entrarPelaRecusa(motivo, link) {
  const servidor = motivo?.OutraLinha?.servidor;
  if (!servidor) return false;
  let decisao;
  try {
    decisao = await invoke("para_entrar_pela_recusa", { linha: servidor });
  } catch (falha) {
    console.warn("para_entrar_pela_recusa:", falha);
    return false;
  }
  if (!decisao || typeof decisao !== "object") return false;
  await entrarPelaOutraVersao(decisao, link);
  return true;
}

/**
 * Leva à outra versão quem chegou de fora do painel de servidores: a recusa
 * por versão (`entrarPelaRecusa`) e a abertura com `--entrar` cujo `v=` já diz
 * outra linha (`cumprirAAbertura`, em `tela-boot.js`).
 *
 * A pergunta mora no painel, fechado nas duas horas: ele reabre, e o VOLTAR o
 * fecha e devolve o foco ao CONECTAR. `decisao` é o `versoes::ParaEntrar`, e
 * `link` é o `seele://` inteiro, quando houve um.
 */
async function entrarPelaOutraVersao(decisao, link) {
  await abrirServidores($("botao-conectar"));
  entrarPelaLinha(decisao, link ?? null, fecharServidores);
}

/** Um tamanho em bytes, para gente: «12 MB», «840 KB». */
function tamanhoLegivel(bytes) {
  if (bytes >= 1048576) return `${Math.round(bytes / 1048576)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/**
 * Desenha a lista de versões em CONFIGURAÇÕES, com o que cada uma ocupa.
 *
 * A tela de disco mínima (spec 0.16, §2, F6; ADR 0046: «uma tela que diz quanto
 * e permite apagar»). Cada app guardado tem o tamanho e um REMOVER; as
 * conversas de cada versão do servidor aparecem à parte, **sem** botão, e
 * dizendo que ficam: apagar o app não as leva, e o próximo app da mesma versão
 * do servidor as abre.
 */
async function desenharPainelDeVersoes() {
  let versoes = [];
  let ocupacao = { total: 0, versoes: [], dados: [] };
  try {
    versoes = await invoke("versoes_instaladas");
    ocupacao = await invoke("ocupacao_do_deposito");
  } catch (falha) {
    console.warn("versoes:", falha);
  }
  const tamanhoDe = new Map(ocupacao.versoes.map((o) => [o.versao, o.bytes]));

  const lista = $("lista-versoes-instaladas");
  if (versoes.length === 0 && ocupacao.dados.length === 0) {
    // **Vazia não é defeito**, e a frase precisa dizer isso: é o estado de toda
    // instalação que nunca guardou uma segunda versão, que é quase todas.
    repovoar(lista, [
      elemento("li", "server-dispositivos-vazio", "Nenhuma outra versão instalada"),
    ]);
    return;
  }
  const itens = versoes.map((v) => {
    const linha = elemento("li");
    const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
    const texto = elemento("span", "server-dispositivo-nome");
    texto.append(elemento("span", "mods-id", v.versao));
    if (v.em_uso) {
      texto.append(elemento("span", "mods-versao", "Esta é a versão aberta agora"));
    } else if (!v.abrivel) {
      // Dita, e não oferecida: a instalação está lá e não sabe dizer o que
      // rodar — marcador antigo, ou executável apagado depois.
      texto.append(elemento("span", "mods-recusado", "Origem desconhecida: apague para baixar de novo"));
    }
    if (tamanhoDe.has(v.versao)) {
      texto.append(elemento("span", "mods-versao", tamanhoLegivel(tamanhoDe.get(v.versao))));
    }
    caixa.append(texto);
    if (!v.em_uso && v.abrivel) {
      const abrir = elemento("button", "botao-fantasma");
      abrir.type = "button";
      abrir.textContent = "Abrir";
      abrir.addEventListener("click", () => {
        invoke("abrir_versao", {
          versao: v.versao,
          linha: null,
          hospedar: false,
          nomePublico: null,
          link: null,
        }).catch((falha) => console.warn("abrir versão:", falha));
      });
      caixa.append(abrir);
    }
    if (!v.em_uso && tamanhoDe.has(v.versao)) {
      const remover = elemento("button", "botao-fantasma");
      remover.type = "button";
      remover.textContent = "Remover";
      remover.addEventListener("click", () => {
        removerVersao(v.versao).catch((falha) => console.warn("remover versão:", falha));
      });
      caixa.append(remover);
    }
    linha.append(caixa);
    return linha;
  });
  for (const d of ocupacao.dados) {
    const linha = elemento("li");
    const caixa = elemento("div", "server-dispositivo mods-linha-gestao");
    const texto = elemento("span", "server-dispositivo-nome");
    texto.append(elemento("span", "mods-id", `Conversas do servidor ${d.linha}`));
    texto.append(
      elemento("span", "mods-versao", `${tamanhoLegivel(d.bytes)} · continuam aqui mesmo se você apagar o app`),
    );
    caixa.append(texto);
    linha.append(caixa);
    itens.push(linha);
  }
  repovoar(lista, itens);
}

/** Apaga um app guardado, sem tocar nas conversas, e diz o que houve. */
async function removerVersao(versao) {
  const estado = $("versoes-estado");
  estado.classList.remove("mods-recusado");
  try {
    const liberado = await invoke("remover_versao", { versao });
    estado.textContent =
      `${versao} apagada, ${tamanhoLegivel(liberado)} liberados. As conversas continuam guardadas ` +
      "e voltam quando você instalar essa versão de novo.";
  } catch (falha) {
    estado.textContent =
      falha && typeof falha === "object" && "NaoRemovi" in falha
        ? "Não deu para apagar: ela está aberta? Feche a janela dela e tente de novo."
        : fraseDaVersao(falha);
    estado.classList.add("mods-recusado");
  }
  await desenharPainelDeVersoes();
}

/** Baixa do catálogo a versão mais nova e a guarda ao lado desta. */
async function baixarAMaisNova() {
  const botao = $("versoes-baixar");
  const estado = $("versoes-estado");
  botao.disabled = true;
  estado.textContent = "Procurando no catálogo…";
  estado.classList.remove("mods-recusado");
  try {
    const versao = await invoke("baixar_versao", { linha: null });
    estado.textContent = `${versao} instalada ao lado desta. Ela não substituiu nada: a versão aberta continua a mesma.`;
  } catch (falha) {
    // `JaInstalada` não é falha e não merece vermelho: é a resposta certa para
    // quem apertou duas vezes.
    const jaTem = falha && typeof falha === "object" && "JaInstalada" in falha;
    estado.textContent = jaTem
      ? `${falha.JaInstalada} já está guardada aqui.`
      : fraseDaVersao(falha);
    if (!jaTem) estado.classList.add("mods-recusado");
  } finally {
    botao.disabled = false;
  }
  await desenharPainelDeVersoes();
}

/**
 * O que a primeira abertura desta versão fez com as conversas da 0.15.
 *
 * Spec 0.16, §1: as conversas da 0.15 são copiadas para o Servidor 0.15 antes
 * de esta versão mexer na pasta dela, e as conversas de um não aparecem no
 * outro. Dito uma vez — só a abertura que copiou responde `Guardados` —, e dito
 * também quando não deu, porque aí o Servidor 0.15 vai abrir vazio.
 *
 * Sem «linha» na frase: o ADR 0033 tirou a palavra da tela.
 */
async function dizerOQueAPrimeiraAberturaFez() {
  let estado = null;
  try {
    estado = await invoke("estado_da_primeira_abertura");
  } catch (falha) {
    console.warn("primeira abertura:", falha);
    return;
  }
  const dados = estado?.dados;
  if (!dados || typeof dados !== "object") return;
  const nota = $("boot-linha-legada");
  // **Qual versão anterior**: desde a 0.17 a cópia pode ser da 0.16, para o
  // Servidor 1.0 (`Guardados.linha`, do compat). Sem o campo, é a 0.15, como
  // a 0.16 escrevia.
  if ("Guardados" in dados) {
    nota.textContent =
      `As conversas da versão anterior ficaram guardadas para o servidor antigo. ${CONVERSAS_NAO_PASSAM}`;
    nota.hidden = false;
  } else if ("BancoJaMigrado" in dados || "NaoGuardei" in dados) {
    nota.textContent =
      `Não deu para guardar as conversas da versão anterior para o servidor antigo: ele vai ` +
      "abrir vazio. As conversas continuam aqui, nesta versão.";
    nota.hidden = false;
  }
}

dizerOQueAPrimeiraAberturaFez();

$("versoes-baixar").addEventListener("click", () => {
  baixarAMaisNova().catch((falha) => console.warn("baixar versão:", falha));
});
