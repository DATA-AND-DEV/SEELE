// **Sem o sim deste servidor, o MOD para e a página pergunta** (22/12/2026),
// com a lista que um servidor de verdade manda (`--roteiro aceite`, com
// qualquer MOD). Quem chega aqui já aceitou, e o MOD subiu: a identidade que a
// página calcula da lista é a que o servidor pediu no aperto de mão.
"use strict";

module.exports = async ({ aba, id, confere, esperar, captura }) => {
  const ler = () => aba.evaluate((mid) => ({
    roda: modsCarregados.get(mid)?.estado === ESTADOS_DE_MOD.ativa,
    fase: estadoDosMods.get(mid) ?? null,
    pergunta: !$("mods-aceite").hidden,
  }), id);
  const pedirOCodigo = () => aba.evaluate(async (mid) => {
    const { mods } = await pedirAoServidor("", 0, {});
    const { hash } = mods.find((m) => m.id === mid);
    return invoke("codigo_do_mod", { geracao: geracaoDaSessao, id: mid, hash }).then(() => "entregue", (f) => f?.Recusado?.motivo ?? String(f));
  }, id);

  confere("aceite", (await pedirOCodigo()) === "entregue", "com o sim, o código não foi entregue");
  // Como um servidor que não perguntou na entrada: nenhum sim gravado aqui.
  await aba.evaluate(async () => {
    await invoke("esquecer_aceite_de_mods", { alvo: alvoDaSessao() });
    await carregarMods();
  });
  await esperar(aba, () => ({ pronto: !$("mods-aceite").hidden }));
  let lido = await ler();
  confere("aceite", !lido.roda && lido.pergunta, `sem o sim, o MOD parou e a pergunta apareceu? ${JSON.stringify(lido)}`);
  await captura("aceite-pergunta");
  const codigo = await pedirOCodigo();
  confere("aceite", codigo === "sem-aceite", `o código saiu sem o sim: ${codigo}`);

  // O não vale: nada roda, e a mesma lista não pergunta outra vez.
  await aba.click("#mods-recusar");
  await aba.evaluate(() => carregarMods());
  lido = await ler();
  confere("aceite", !lido.roda && !lido.pergunta, `depois do não: ${JSON.stringify(lido)}`);

  // Na entrada seguinte ela pergunta, e o sim faz o MOD subir ali mesmo.
  await aba.evaluate(() => { modsRecusadosNaSessao = false; return carregarMods(); });
  await esperar(aba, () => ({ pronto: !$("mods-aceite").hidden }));
  await aba.click("#mods-aceitar");
  const subiu = await esperar(aba, (mid) => ({ pronto: modsCarregados.get(mid)?.estado === ESTADOS_DE_MOD.ativa, fase: estadoDosMods.get(mid) ?? null }), id, 20_000);
  confere("aceite", subiu.pronto === true, `com o sim dado na sessão, o MOD não subiu: ${JSON.stringify(subiu)}`);
};
