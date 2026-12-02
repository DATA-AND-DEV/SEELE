// SEELE — «Aceitar entradas por ponte de amigos», na porta do servidor que esta
// janela hospeda (desenho de alcance, decisão 6; ADR 0074).
//
// Quem não alcança o servidor direto pode entrar pelo PC de um amigo dele (a
// ponte). Quem hospeda decide de antemão, aqui, e não a cada entrada: ligada
// (o padrão), a pessoa entra e a lista de pessoas a marca; desligada, o
// servidor recusa quem declara vir pela ponte (`MOTIVOS.PonteRecusada`).
//
// A opção mora no banco do servidor (migração 23), e os dois comandos a leem e
// a gravam: `entradas_pela_ponte` e `aceitar_entradas_pela_ponte`. Sem
// hospedagem, o bloco fica escondido: quem entrou no servidor de outra pessoa
// não tem porta nenhuma para configurar.

"use strict";

/** Escreve o estado da opção no bloco. */
function pintarEntradasPelaPonte(aceitas) {
  const caixa = document.getElementById("porta-ponte-aceitar");
  caixa.checked = aceitas;
  document.getElementById("porta-ponte-estado").textContent = aceitas
    ? FRASES_DA_PONTE_NO_SERVIDOR.ligada
    : FRASES_DA_PONTE_NO_SERVIDOR.desligada;
}

/**
 * Lê a opção do servidor hospedado e desenha o bloco. Sem hospedagem, o bloco
 * some.
 */
async function desenharEntradasPelaPonte() {
  const bloco = document.getElementById("porta-ponte");
  if (!bloco) return;
  document.getElementById("porta-ponte-titulo").textContent = FRASES_DA_PONTE_NO_SERVIDOR.titulo;
  document.getElementById("porta-ponte-explicacao").textContent = FRASES_DA_PONTE_NO_SERVIDOR.explicacao;
  document.getElementById("porta-ponte-rotulo").textContent = FRASES_DA_PONTE_NO_SERVIDOR.rotulo;
  let estado;
  try {
    estado = await invoke("entradas_pela_ponte");
  } catch (falha) {
    console.warn("entradas_pela_ponte:", falha);
    bloco.hidden = false;
    document.getElementById("porta-ponte-estado").textContent = FRASES_DA_PONTE_NO_SERVIDOR.falhou;
    return;
  }
  bloco.hidden = !estado.hospedando;
  if (estado.hospedando) pintarEntradasPelaPonte(estado.aceitas);
}

/** Grava a escolha, e volta a caixa ao que o servidor diz se não gravou. */
async function aceitarEntradasPelaPonte(aceitas) {
  try {
    const estado = await invoke("aceitar_entradas_pela_ponte", { aceitas });
    pintarEntradasPelaPonte(estado.aceitas);
  } catch (falha) {
    console.warn("aceitar_entradas_pela_ponte:", falha);
    document.getElementById("porta-ponte-estado").textContent = FRASES_DA_PONTE_NO_SERVIDOR.falhou;
    await desenharEntradasPelaPonte().catch(() => {});
  }
}

document.getElementById("porta-ponte-aceitar")?.addEventListener("change", (evento) => {
  aceitarEntradasPelaPonte(evento.target.checked);
});
