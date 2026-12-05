// SEELE — a tela de sessão encerrada (`#tela-fim`).
//
// Diz por quê; um app que fecha calado vira suporte. Chega aqui por duas
// portas: um `ended` dentro do snapshot que `tela-sessao.js` projeta, e o
// evento `Ended` que o ouvinte de lá recebe. As duas chamam `mostrarFim`.
//
// ---- duas saídas, e a principal é voltar ----
//
// A tela oferecia só EJETAR, que levava para a entrada com o endereço para
// redigitar. Mas quem acabou de cair de um servidor quase sempre quer aquele
// servidor de volta — a queda não foi uma escolha —, e a entrada é um desvio
// para chegar onde já se estava. Então o botão principal é RECONECTAR, com o
// endereço escrito nele para não prometer um lugar que não é o certo, e SAIR
// fica como saída secundária.
//
// O endereço vem de `alvoDoServer`, que a tela de autenticação guardou ao abrir
// a sessão; o campo de endereço da entrada é a segunda fonte. Sem nenhuma das
// duas não há para onde reconectar, e a tela volta a ter um botão só — um
// RECONECTAR sem destino é o botão que promete o lugar errado.

"use strict";

/** Para onde RECONECTAR volta, ou `null` quando não se sabe. */
let alvoDoFim = null;

/**
 * O SAIR secundário.
 *
 * Nasce aqui e não na marcação porque o botão principal desta tela já existe
 * lá com o id que o `data-foco` aponta; este é o par dele. Criado uma vez e
 * reaproveitado — uma sessão pode acabar muitas vezes na mesma janela.
 */
let botaoSair = null;

function saidaSecundaria() {
  if (botaoSair) return botaoSair;
  botaoSair = elemento("button", "botao-fantasma fim-sair", "Sair");
  botaoSair.type = "button";
  botaoSair.addEventListener("click", sairParaAEntrada);
  return botaoSair;
}

/**
 * Desde quando a sessão está aberta, para a etiqueta do fim («CASA · 00:17»).
 *
 * Nenhum outro lugar guarda esse instante, e ele é de quem observa: marca-se
 * quando a tela da sessão passa a aparecer e esquece-se quando ela some. `null`
 * quando a janela não viu a sessão abrir — e então a etiqueta diz só o servidor,
 * em vez de inventar uma duração.
 */
let sessaoDesde = null;
new MutationObserver(() => {
  const aberta = !$("tela-sessao").hidden;
  if (aberta && sessaoDesde === null) sessaoDesde = Date.now();
  if (!aberta) sessaoDesde = null;
}).observe($("tela-sessao"), { attributes: true, attributeFilter: ["hidden"] });

/** `00:17`, ou `1:02:03` a partir de uma hora. */
function relogioDaDuracao(ms) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const dois = (n) => String(n).padStart(2, "0");
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  return h > 0 ? `${h}:${dois(m)}:${dois(total % 60)}` : `${dois(m)}:${dois(total % 60)}`;
}

function mostrarFim(motivo) {
  const duracao = sessaoDesde === null ? null : relogioDaDuracao(Date.now() - sessaoDesde);
  sessaoDesde = null;
  $("tela-sessao").hidden = true;
  $("tela-boot").hidden = true;
  // A autenticação também: uma sessão pode acabar com a conexão ainda por
  // fazer, e quem ficasse nela veria o servidor acabar por trás de um botão que
  // promete entrar nele.
  $("tela-auth").hidden = true;
  // E a configuração, que abre por cima da sessão. Toda `.tela` tem a altura da
  // janela, então duas visíveis não se sobrepõem: empilham, e a segunda fica
  // abaixo da dobra onde ninguém a encontra.
  abandonarServer();
  // A chamada pela mesma razão, e ela é a mais provável das duas: um operador
  // que derruba alguém derruba quem está numa sala de voz, que é exatamente
  // quem está olhando esta tela.
  abandonarChamada();
  // E a moderação, que é camada e não tela: escondida junto com a sessão ela
  // não empilha, mas continuaria aberta — e reapareceria sobre a **próxima**
  // sessão, armada com um ato sobre alguém de um servidor que já ficou para
  // trás.
  abandonarModeracao();
  // E a caixa de compartilhar, pela mesma razão e com um agravante: ela guarda
  // qual fonte desta máquina estava armada, e reaparecer sobre a próxima sessão
  // ofereceria um identificador de janela de uma sessão que já acabou.
  abandonarCompartilhar();
  $("tela-fim").hidden = false;

  // Lido antes de qualquer coisa desta tela mexer no estado da anterior: é o
  // endereço da sessão que acabou, e é ele que dá destino ao RECONECTAR.
  alvoDoFim = (typeof alvoDoServer === "string" && alvoDoServer) ||
    ultimoAlvo || null;
  desenharSaidas();
  const etiqueta = $("fim-etiqueta");
  const partes = [alvoDoFim, duracao].filter(Boolean);
  etiqueta.textContent = partes.join(" · ");
  etiqueta.hidden = partes.length === 0;

  const frase = MOTIVOS[motivo] ?? null;
  $("fim-motivo").textContent = frase ?? "Conexão encerrada";
  // **O enlace que caiu e não voltou tem um caminho além de RECONECTAR**
  // (lacuna 8 da análise para a 1.0): o TESTAR A CONEXÃO, só para os motivos
  // que são da rede (`falhaDeRede`). Uma expulsão, um banimento ou uma
  // manutenção esvaziam a caixa: não há rede a medir ali.
  oferecerOTesteDeConexao($("fim-teste-de-conexao"), motivo);
  // A única troca de tela que ninguém pediu, e a única cujo anúncio carrega o
  // motivo: quem não vê a tela precisa do porquê junto, ou fica com um botão
  // RECONECTAR focado e nenhuma explicação de por que ele apareceu. Sem motivo
  // nomeado, o `data-anuncio` da tela já diz o que há para dizer — repeti-lo
  // aqui seria anunciar «conexão encerrada» duas vezes na mesma frase.
  abrirTela("tela-fim", frase ? `Conexão encerrada. ${frase}` : undefined);
  if (motivo === "ModsMudaram" && alvoDoFim !== null) {
    voltarSozinhoSeOConjuntoEMeu(alvoDoFim).catch((falha) => {
      console.warn("a volta depois de salvar o conjunto falhou:", falha);
    });
  }
}

/** O que a tela diz enquanto volta sozinha ao servidor cujo conjunto quem hospeda acabou de salvar. */
const FRASE_DA_VOLTA_DO_CONJUNTO =
  "Os mods que você salvou já estão valendo.\n" +
  "Você já aceitou esta lista ao salvar: voltando ao servidor…";

/**
 * **Quem hospeda não cai do próprio servidor ao salvar o conjunto** (e2e de
 * 31/10, passo 1).
 *
 * Quem está dentro cai com `ModsMudaram` quando o conjunto muda — inclusive
 * quem hospeda, que acabou de ler «Salvar também registra o seu sim» e então
 * lia «entre de novo para ler a lista nova». A queda é do servidor, e é de
 * propósito: a sessão volta para carregar os MODs novos. O que estava errado
 * era pedir a quem já disse sim que voltasse à mão.
 *
 * Volta sozinha quando a sessão que acabou era a do servidor desta janela
 * (`meu_servidor`) e o sim guardado para esse endereço é o conjunto que ele
 * exige agora: é o sim que o SALVAR gravou
 * (`aplicar_conjunto_de_mods`, antes de soltar o banco). Qualquer outro caso —
 * um membro, um conjunto que mudou de novo, uma janela que não hospeda —
 * fica na tela de sempre, com RECONECTAR.
 *
 * @returns {Promise<boolean>} se voltou.
 */
async function voltarSozinhoSeOConjuntoEMeu(alvo) {
  let aceito;
  let exigido;
  let meu;
  try {
    [aceito, exigido, meu] = await Promise.all([
      invoke("aceite_de_mods", { alvo }),
      invoke("conjunto_exigido_agora"),
      invoke("meu_servidor"),
    ]);
  } catch {
    return false;
  }
  // **O conjunto exigido é o do servidor desta janela**, e só vale comparar com
  // o sim de quem saiu dele (revisão da 0.19, M5): a sessão que acabou podia
  // ser de outro servidor, cujo sim guardado só por acaso é a mesma lista.
  if (!meu || meu.alvo !== alvo) return false;
  if (typeof aceito !== "string" || !aceito || aceito !== exigido) return false;
  // A pessoa pode ter saído por conta própria enquanto se perguntava.
  if ($("tela-fim").hidden || alvoDoFim !== alvo) return false;
  $("fim-motivo").textContent = FRASE_DA_VOLTA_DO_CONJUNTO;
  await reconectar();
  return true;
}

/**
 * Escreve os dois botões, ou o único que faz sentido.
 *
 * Com endereço, o principal diz para onde vai: um RECONECTAR sozinho não se
 * distingue de voltar para a entrada, e a diferença é justamente o destino.
 */
function desenharSaidas() {
  const principal = $("botao-voltar");
  const sair = saidaSecundaria();
  principal.disabled = false;

  if (alvoDoFim === null) {
    // Sem para onde voltar, o botão principal **é** a saída, e a secundária
    // sairia duas vezes pela mesma porta.
    // No celular, sair daqui é voltar ao início, e o botão diz isso
    // (design-celular, D8: «Sair» ao lado de «pode entrar de novo» enganava).
    principal.textContent = globalThis.CELULAR ? FRASES_DO_CELULAR.fim.voltarAoInicio : "Sair";
    sair.remove();
    return;
  }

  // No celular, sem o endereço técnico no botão: «Entrar de novo».
  principal.textContent = globalThis.CELULAR ? FRASES_DO_CELULAR.fim.entrarDeNovo : `Conectar de novo a ${alvoDoFim}`;
  principal.after(sair);
}

/**
 * Volta para o mesmo servidor.
 *
 * O `disconnect` primeiro: a sessão acabou do lado de lá, mas o estado dela
 * continua montado deste, e um `connect` por cima dele responde
 * `AlreadyConnected`. Depois é o caminho de sempre — o `conectar` da tela de
 * entrada, com o endereço no campo —, e é ele quem decide para onde isto vai:
 * a autenticação, se der certo; a própria entrada, com a linha de erro, se não.
 *
 * **Sem credencial nenhuma, e de propósito** (lote R da F5). Este comentário
 * dizia que o convite colado seguia junto, e não seguia desde a 0.9.0: o token
 * viaja como argumento de `conectar`, e só fica guardado em dois lugares, os
 * dois antes de uma entrada — a pergunta dos MODs o guarda para a volta que
 * aceita (lote R), e uma recusa por apelido tomado o deixa para a tentativa
 * seguinte ao mesmo alvo (`recusaDoApelido`, em `tela-boot.js`, lote W). Nenhum
 * dos dois chega aqui: esta tela só existe depois de uma sessão que **entrou**,
 * e entrar gastou o convite e esqueceu os dois. Reenviá-lo seria gastar de novo
 * o que já foi gasto. Quem volta a um servidor fechado por convite sem portaria
 * precisa de convite novo; com portaria, a decisão de quem hospeda é a
 * credencial que dura (`portaria::ja_admitido`, no servidor).
 */
async function reconectar() {
  const botao = $("botao-voltar");
  botao.disabled = true;
  // **A hospedagem fica de pé**, como em toda saída desde a tarefa 19 da F7: este
  // botão promete voltar, e derrubar o próprio servidor no caminho — com quem
  // estava dentro junto — seria o contrário do que ele diz.
  await limparSessaoEncerrada();
  $("tela-fim").hidden = true;
  $("tela-boot").hidden = false;
  esvaziarBarraDoServidor();
  // O alvo volta pela memória do `conectar`, e não por um campo: a tela de
  // entrada da 0.9.0 não tem mais nenhum. Ver `ultimoAlvo` em `tela-boot.js`.
  ultimoAlvo = alvoDoFim;
  await conectar();
  // Só se a conexão não levou ninguém a lugar nenhum: deu errado, o erro está
  // escrito na entrada, e o teclado precisa chegar até ele.
  if (!$("tela-boot").hidden) abrirTela("tela-boot");
}

/** Fecha o assunto: entrada limpa, sem tentar de novo. */
async function sairParaAEntrada() {
  await limparSessaoEncerrada();
  $("tela-fim").hidden = true;
  $("tela-boot").hidden = false;
  esvaziarBarraDoServidor();
  // **Nada a limpar.** O token do convite não sobrevive a lugar nenhum desde a
  // 0.9.0: ele viaja como argumento de `conectar`, dentro da mesma chamada em
  // que é lido, e não há campo nem variável que o guarde entre uma conexão e a
  // seguinte. Havia um `limparConvite()` aqui, e ele não existia mais.
  abrirTela("tela-boot");
}

/**
 * O que as duas saídas fazem igual: desmontar a sessão que acabou.
 *
 * A troca de tela em si fica com quem chama, e não aqui: o guarda de foco lê
 * cada trecho de topo inteiro, e um `hidden = false` sem o `abrirTela` do mesmo
 * trecho é exatamente a transição que deixa o teclado no `<body>`.
 */
async function limparSessaoEncerrada() {
  // **As duas saídas desmontam só a sessão** (tarefa 19 da F7). Uma delas, o
  // SAIR, fechava o servidor hospedado junto; o RECONECTAR já não fechava desde
  // o A03 da auditoria de 17/09 (ele tirava do ar o endereço em que ia entrar em
  // seguida). Agora sair não derruba nada, e as duas são a mesma: quem derruba é
  // o PARAR DE HOSPEDAR, e com ele vão o link da porta e a dispensa de conferir
  // a própria chave (`camada-hospedagem.js`).
  await invoke("disconnect");
  mostrarVeredito(null);
  // Tudo o que a tela de sessão guardou daquela sessão — o snapshot desenhado,
  // a Linha aberta, a conversa e a revisão dela, os rascunhos, o arquivo
  // escolhido, as prévias, os retratos, os volumes lidos, o relógio e o
  // endereço: as chaves são números que o servidor dá, e a sessão seguinte —
  // inclusive a do RECONECTAR — os reusa. Nada é zerado aqui por fora: ver
  // `esquecerOEstadoDaSessao` e o guarda dela.
  esquecerOEstadoDaSessao();
  await encerrarBusca();
  // **Nada a apagar.** Os três blocos do boot eram do formulário da entrada
  // antiga, que os acendia conforme a conexão subia; a entrada da 0.9.0 tem uma
  // leitura fixa, que é o que o produto é e não o que ele está fazendo. Havia um
  // `subsistemas("", "·")` aqui, e ele não existia mais.
  // **Nada a redesenhar.** A lista de visitados virou o diálogo `ONDE VOCÊ JÁ
  // ESTEVE`, que a desenha quando abre — então ela já nasce em dia, e não há
  // como ficar velha enquanto está fechada. Havia um `desenharVisitados()`
  // aqui, e ele não existia mais.
}

// ------------------------------------------------------------------- ligação

$("botao-voltar").addEventListener("click", async () => {
  if (alvoDoFim === null) await sairParaAEntrada();
  else await reconectar();
});
