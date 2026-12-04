// Abrir um servidor que já tem sessão aberta volta para ela (2.0.3, defeito do
// dono de 04/12: cada clique no cartão de um servidor conectado abria mais uma
// conexão a ele, e a trilha ganhava o mesmo servidor uma vez a mais).
//
// Quem decide é o Rust, pela identidade do servidor
// (`varias_sessoes_testes::entrar_de_novo_no_mesmo_servidor_volta_para_a_sessao_aberta`):
// o `connect` não abre outra e responde `ja_aberta` com o `SessaoId` da
// aberta. Aqui, a metade da casca: dois cliques no cartão de «Esquiz0boys»,
// já conectado, levam a vista à sessão dele pelo `ver_sessao`, sem frase de
// recusa e com o CONECTAR de volta.
//
// **Reprova** se a casca não chamar o `ver_sessao` com a sessão aberta, se a
// recusa virar a linha vermelha da entrada, ou se a tela de sessão não abrir.

const ALVO = "216.238.100.11:9000";
const sessao = (n, endereco, nome, na_vista) => ({
  carimbo: { sessao: n, geracao: 1 }, endereco, nome, na_vista, foco_de_voz: n === 1,
  na_sala_de_voz: null, onde: "Outro", ligacao: null, enlace: "online", encerrada: null,
  nao_lidas: 0, mudou: false,
});

SEELE_RESPOSTAS.sessoes = [
  sessao(1, ALVO, "Esquiz0boys", false),
  sessao(2, "216.238.100.11:9001", "Teste", true),
];
SEELE_RESPOSTAS.ver_sessao = { geracao: 1, snapshot: SEELE_QUADRO };
SEELE_RESPOSTAS.connect = {
  __recusa: { error: "AlreadyConnected", trail: [], ja_aberta: 1 },
};
await recarregarSessoes();

const vistas = () => window.__SEELE_HISTORICO.filter(([cmd]) => cmd === "ver_sessao").map(([, a]) => a?.sessao);
for (const clique of [1, 2]) {
  // A entrada na frente, como na captura do dono.
  for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
  document.getElementById("tela-boot").hidden = false;
  const antes = vistas().length;
  irParaOServidor(ALVO, "Alex", null, "Esquiz0boys");
  await ate(() => vistas().length > antes, 2000);
  await espera(200);
  const erro = document.getElementById("boot-erro");
  relatar(`clique ${clique}: ver_sessao ${JSON.stringify(vistas())} · erro ${erro.hidden ? "escondido" : erro.textContent} · sessão ${visivel("tela-sessao")}`);
  exigir(vistas().length === antes + 1 && vistas().at(-1) === 1,
    `o clique ${clique} no cartão de um servidor aberto não voltou para a sessão dele`);
  exigir(erro.hidden, `o clique ${clique} virou a recusa na entrada: ${erro.textContent}`);
  exigir(visivel("tela-sessao") === "VISIVEL", `o clique ${clique} não levou à tela da sessão`);
  exigir(!document.getElementById("botao-conectar").disabled, "o CONECTAR ficou apagado");
}
