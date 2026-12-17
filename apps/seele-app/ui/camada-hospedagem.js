// SEELE — o servidor que esta janela hospeda, visto da entrada: VOLTAR AO MEU
// SERVIDOR e PARAR DE HOSPEDAR (tarefas 19 e 20 da F7, Plano 2).
//
// **Sair não derruba mais o servidor.** O SAIR, a troca de servidor, o
// RECONECTAR e o ATENDER desmontam só a sessão desta janela, e o servidor
// guardado continua no ar com quem estiver nele. Quem saiu precisa saber disso,
// e precisa de um jeito de voltar e de um jeito de derrubar:
//
// - a frase «VOCÊ CONTINUA HOSPEDANDO …», com o nome que a lista de servidores
//   mostra (`meu_servidor`, no `main.rs`);
// - VOLTAR AO MEU SERVIDOR entra pelo `conectar` de sempre, no endereço desta
//   máquina, na porta em que ele atende;
// - PARAR DE HOSPEDAR pergunta antes, porque derrubar tira todo mundo, e só
//   então chama o `parar_de_hospedar`. Com o servidor vai o link da porta. A
//   dispensa de conferir a própria chave não precisa ir: desde a tarefa 18 ela
//   é da chave (`onde_estou`, em `conectar`), e não de um endereço guardado.
//
// A pergunta «há servidor no ar?» é do Rust, e é feita quando a entrada
// aparece. No navegador, que não hospeda, a ponte responde que não há, e o
// bloco fica escondido.

"use strict";

/** O servidor guardado no ar, como o `meu_servidor` o descreve, ou `null`. */
let meuServidorNoAr = null;

/** O nome que a frase usa: o da lista, ou «o seu servidor». */
function nomeDoMeuServidor() {
  return meuServidorNoAr?.nome || "Seu servidor";
}

/**
 * **Ir ao servidor que esta máquina hospeda**: a conversa que já está aberta
 * nele, se há (várias sessões), ou uma conexão nova pelo endereço desta
 * máquina. Nunca um segundo `hospedar`: o servidor no ar é um só por janela, e
 * quem aperta qualquer um dos caminhos quer o que já está no ar (revisão do
 * Codex: o HOSPEDAR AQUI com o servidor no ar não pode hospedar de novo).
 */
async function irAoServidorHospedado(meu = meuServidorNoAr) {
  if (!meu?.alvo) return false;
  // `camada-sessoes.js` carrega depois deste arquivo; no clique, já está.
  const varias = typeof variasSessoes === "function" && variasSessoes();
  const aberta = varias ? sessoesNaTela.find((s) => s.onde === "Guardado" && !s.encerrada) : null;
  if (aberta) await verSessao(aberta.carimbo.sessao);
  else if (varias) abrirMaisUmaSessao(meu.alvo);
  else await conectar(meu.alvo);
  return true;
}

/**
 * O HOSPEDAR AQUI diz o que faz em cada estado: com o servidor no ar, VER O
 * SERVIDOR HOSPEDADO, ligado à frase que diz qual; sem, HOSPEDAR AQUI.
 */
function rotularOHospedarAqui(meu) {
  const botao = $("botao-hospedar");
  botao.textContent = meu ? FRASES_DA_HOSPEDAGEM.verOHospedado : botao.dataset.criar ?? FRASES_DA_HOSPEDAGEM.hospedarAqui;
  botao.dataset.estado = meu ? "no-ar" : "livre";
  if (meu) botao.setAttribute("aria-describedby", "boot-meu-servidor-frase");
  else botao.removeAttribute("aria-describedby");
}

/** Desenha o bloco, se a entrada está à vista e há servidor no ar. */
async function desenharMeuServidor() {
  const bloco = $("boot-meu-servidor");
  try {
    meuServidorNoAr = await invoke("meu_servidor");
  } catch {
    meuServidorNoAr = null;
  }
  rotularOHospedarAqui(meuServidorNoAr);
  if (!meuServidorNoAr || $("tela-boot").hidden) {
    bloco.hidden = true;
    return;
  }
  $("boot-meu-servidor-frase").textContent = FRASES_DA_HOSPEDAGEM.continuaHospedando(nomeDoMeuServidor());
  bloco.hidden = false;
}

/** Derruba o servidor guardado, depois do sim na caixa. */
async function pararDeHospedarOMeuServidor() {
  try {
    await invoke("parar_de_hospedar");
  } catch (falha) {
    console.warn("parar_de_hospedar:", falha);
  }
  // A hospedagem acabou: o que a portaria tinha aberto era dela.
  hospedagemMudou();
  esquecerOLinkDaPorta();
  await desenharMeuServidor();
}

$("boot-voltar-ao-meu-servidor").addEventListener("click", () => {
  irAoServidorHospedado().catch((falha) => console.warn("Voltar ao meu servidor:", falha));
});

$("boot-parar-de-hospedar").addEventListener("click", () => {
  const nome = nomeDoMeuServidor();
  abrirConfirmacao(
    "Desligar o servidor?",
    `${nome} vai ser desligado agora, e todo mundo que estiver nele vai sair.\n` +
      "O link de convite dele para de funcionar.",
    `Desligar ${nome}`,
    pararDeHospedarOMeuServidor,
  );
});

// A entrada aparece por mais de um caminho (o SAIR, o fim de uma sessão, a
// troca de servidor que não entrou); o bloco se redesenha quando ela aparece.
new MutationObserver(() => {
  desenharMeuServidor().catch((falha) => console.warn("o meu servidor:", falha));
}).observe($("tela-boot"), { attributes: true, attributeFilter: ["hidden"] });

desenharMeuServidor().catch(() => {});

// ------------------------------------------------- a confirmação ao fechar (21)
//
// **Fechar o SEELE com o servidor guardado no ar tira todo mundo dele** (tarefa
// 21 da F7). A sala pessoal não pergunta: ela se despede sozinha, e quem estava
// nela lê «chamada encerrada».
//
// **E fechar com um pedido esperando na portaria de alguém também pergunta**
// (decisão do dono em 31/10, que substitui, neste caso, a regra do spec de 23/09
// «a confirmação ao fechar vale só para o servidor guardado»; ver
// `docs/0.19/decisoes.md`): «muita gente confunde a espera com não ter dado
// certo». A caixa é a de `camada-sair-da-espera.js`.
//
// **Um ouvinte só, para todo fechar da janela:** o botão da casca (`close()`
// também pede o fechar), o botão vermelho do macOS, o Alt+F4 do Windows e o
// Cmd+Q do macOS, cujo Sair o `main.rs` troca por um que fecha a janela
// (`trocar_o_sair_do_mac`). O Sair do Dock e o logout não passam por janela
// nenhuma, e não perguntam.
//
// **É a exceção ao guarda da credencial** (lote R da F5, rodada 1, M2), decidida
// pela orquestradora em 10/10 no molde da do `beforeunload`: segurar o fechar
// mantém a página viva, e com ela o que estiver na memória. Por isso, antes de
// qualquer veto, as duas credenciais da tentativa somem: a da pergunta dos MODs
// (`fecharAceiteDeMods()`) e a que um apelido tomado deixou
// (`esquecerARecusaDoApelido()`, de `tela-boot.js`, que é quem a guarda). E o
// veto só acontece com o servidor guardado no ar, ou com um pedido pendente na
// portaria (`esperaPendenteNaTela()`).

/** A pessoa disse sim: o pedido de fechar seguinte passa direto. */
let fecharSemPerguntar = false;

const janelaDoApp = window.__TAURI__?.window?.getCurrentWindow?.();
// **O `Promise.resolve` e o `?.(` seguram a carga do script.** Um runtime sem o
// método, ou um cujo método não devolve promessa — os dubles das bancadas da
// janela devolvem `undefined` —, estourava aqui um `TypeError` na carga, e com
// ele o VOLTAR e o PARAR deste arquivo (medido pela F5 na `versao/0.16`, 11/10).
Promise.resolve(
  janelaDoApp?.onCloseRequested?.(async (pedido) => {
    if (fecharSemPerguntar) return;
    fecharAceiteDeMods();
    esquecerARecusaDoApelido();
    let meu = null;
    try {
      meu = await invoke("meu_servidor");
    } catch {
      meu = null;
    }
    // **Sem servidor no ar, só segura com um pedido esperando na portaria de
    // alguém** (decisão do dono, 31/10, por cima da regra de 23/09): quem fecha
    // ali lê, antes, que só está esperando a aprovação e que nada deu errado
    // (`camada-sair-da-espera.js`). Sem pedido, fecha direto. As duas
    // credenciais já foram esquecidas acima, antes de qualquer veto.
    if (!meu) {
      if (!esperaPendenteNaTela()) return;
      pedido.preventDefault();
      perguntarAntesDeSairDaEspera("fechar", async () => {
        fecharSemPerguntar = true;
        await janelaDoApp.close();
      });
      return;
    }
    // Com o servidor no ar, a pergunta dele vale mais: ela diz quem cai junto.
    pedido.preventDefault();
    const nome = meu.nome || "Seu servidor";
    abrirConfirmacao(
      "Fechar o SEELE?",
      `${nome} desliga quando o SEELE fecha, e todo mundo que estiver nele sai.\n` +
        "Para sair sem desligar o servidor, saia dele e deixe o SEELE aberto.",
      `Fechar e desligar ${nome}`,
      async () => {
        fecharSemPerguntar = true;
        await janelaDoApp.close();
      },
    );
  }),
).catch((falha) => console.warn("o pedido de fechar:", falha));

// ------------------------------- o relatório da migração dos perfis (0.19)
//
// O servidor 0.19 traz para o produto os perfis do MOD PERFIS na primeira
// subida (`docs/0.19/perfis-oficiais.md` §4) e grava um relatório: quantos
// vieram, o que não veio inteiro, se o banco falhou no meio. Quem hospeda o lê
// aqui, na coluna do servidor, até apertar ENTENDI — **nunca calado**: uma foto
// que não veio e ninguém disse é a pergunta que volta dias depois, sem dado.

/** Desenha o relatório, se esta janela hospeda e há um a ler; senão o esconde. */
async function desenharRelatorioDosPerfis() {
  const bloco = $("relatorio-perfis");
  if (!bloco) return;
  let relatorio = null;
  try {
    if (await invoke("estou_hospedando")) relatorio = await invoke("ler_relatorio_da_migracao_de_perfis");
  } catch (falha) {
    // Dito, e não escondido como «não há relatório»: o banco que não respondeu
    // é uma coisa, nenhum relatório é outra.
    console.warn("o relatório da migração dos perfis não foi lido:", falha);
  }
  if (!relatorio) {
    bloco.hidden = true;
    return;
  }
  const f = FRASES_DOS_PERFIS.relatorio;
  const ocorrencias = Array.isArray(relatorio.ocorrencias) ? relatorio.ocorrencias : [];
  $("relatorio-perfis-titulo").textContent = f.titulo;
  $("relatorio-perfis-resumo").textContent =
    `${f.trazidos(Number(relatorio.trazidos) || 0)} ${ocorrencias.length === 0 && !relatorio.incompleta ? f.tudoVeio : ""}`.trim();
  $("relatorio-perfis-incompleta").hidden = !relatorio.incompleta;
  $("relatorio-perfis-incompleta").textContent = relatorio.incompleta ? f.incompleta : "";
  $("relatorio-perfis-detalhes").hidden = ocorrencias.length === 0;
  $("relatorio-perfis-conta").textContent = f.ocorrencias(ocorrencias.length);
  $("relatorio-perfis-ocorrencias").replaceChildren(...ocorrencias.map((o) => elemento(
    "li",
    null,
    o.pessoa === null || o.pessoa === undefined ? o.assunto : `${f.pessoa(o.pessoa)}: ${o.assunto}`,
  )));
  $("relatorio-perfis-antigos").textContent = f.dadosAntigos;
  $("relatorio-perfis-erro").hidden = true;
  bloco.hidden = false;
}

$("relatorio-perfis-entendi").addEventListener("click", async () => {
  try {
    await invoke("dispensar_relatorio");
    $("relatorio-perfis").hidden = true;
  } catch (falha) {
    console.warn("dispensar o relatório da migração dos perfis:", falha);
    $("relatorio-perfis-erro").textContent = FRASES_DOS_PERFIS.relatorio.naoDispensou;
    $("relatorio-perfis-erro").hidden = false;
  }
});
