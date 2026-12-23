// ESTILO 5.x (API 7): a entrada «Aparência do servidor» (quem administra), o
// diálogo largo do MOD com as abas na coluna, a PRÉVIA de um conjunto, a
// publicação e o `tema` aplicado na janela. Tudo é achado pela chave do nó
// (`data-chave-do-mod`), pela aba (`data-aba`) e pelo papel, e não pelo texto:
// o texto é do MOD e muda de versão para versão (a 4.0.0 escrevia «PUBLICAR
// PARA O SERVIDOR»; a 5.0.1, «Publicar para todos»).
"use strict";

/** O acento que o tema em vigor escreveu em `#tela-sessao` (o mesmo que o `test:ui` do ESTILO lê). */
const acento = (aba) => aba.evaluate(() => document.getElementById("tela-sessao").style.getPropertyValue("--seele-laranja-nerv"));
const seloAVista = (aba) => aba.evaluate(() => { const s = document.getElementById("selo-da-previa"); return Boolean(s) && !s.hidden && window.__visivel(s); });

module.exports = async function roteiro(ctx) {
  const { aba, confere, esperar } = ctx;
  const dialogo = aba.locator(".dialogo-de-mod[data-mod=\"seele/estilo\"]").first();
  const chave = (c) => dialogo.locator(`[data-chave-do-mod="${c}"]`).first();

  // 1. A superfície monta: a entrada na navegação, visível para quem administra.
  //    Desde o ramal (18/12), um MOD de ajuste abre pelos Mods do servidor.
  const abrir = `[data-mod-da-acao="seele/estilo"][data-acao-de-mod="abrir-aparencia"]`;
  await aba.evaluate(() => CASCA.modaisDoServidor.mods());
  const entrada = await esperar(aba, (qual) => ({ pronto: [...document.querySelectorAll(qual)].some(window.__visivel) }), abrir, 15_000);
  confere("estilo", entrada.pronto, "o «Configurar» não apareceu nos Mods do servidor");
  await ctx.captura("1-entrada-na-navegacao");
  const antes = await acento(aba);

  // 2. O gesto: abrir. O diálogo largo (980 px) é a tela das Configurações: as
  //    abas do MOD sobem para a coluna de 220 px, e a marca de traços não volta.
  await aba.locator(abrir).locator("visible=true").first().click();
  await dialogo.waitFor({ state: "visible", timeout: 15_000 });
  await chave("gravar").waitFor({ state: "visible", timeout: 15_000 });
  const montado = await aba.evaluate(() => {
    const d = document.querySelector('.dialogo-de-mod[data-mod="seele/estilo"]');
    const r = d.getBoundingClientRect();
    const cabeca = d.querySelector(".dialogo-de-mod-cabecalho");
    const tiras = cabeca?.querySelector(':scope > [role="tablist"]');
    return {
      dentro: r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight,
      apresentacao: d.dataset.apresentacao ?? null,
      navegacao: d.dataset.navegacao ?? null,
      abasNaColuna: tiras ? [...tiras.querySelectorAll('[role="tab"]')].map((t) => t.dataset.aba) : [],
      orientacao: tiras?.getAttribute("aria-orientation") ?? null,
      marca: d.querySelectorAll(".superficie-de-mod-marca").length,
    };
  });
  confere("estilo", montado.dentro, "o diálogo do ESTILO passa da janela");
  confere("estilo", montado.apresentacao === "tela" && montado.navegacao === "abas", `o diálogo largo não ficou na tela com a navegação na coluna: ${JSON.stringify(montado)}`);
  confere("estilo", ["cores", "forma", "presets"].every((a) => montado.abasNaColuna.includes(a)) && montado.orientacao === "vertical", `as abas do ESTILO não estão na coluna: ${JSON.stringify(montado)}`);
  confere("estilo", montado.marca === 0, "a marca de traços da 0.19 voltou ao diálogo");
  await ctx.captura("2-dialogo");

  // 3. Um conjunto pronto, pela aba da coluna: a PRÉVIA aparece (o selo do
  //    SEELE) e a janela já veste o acento do conjunto (papel: #c9a227).
  await dialogo.locator('[role="tab"][data-aba="presets"]').click();
  await chave("preset-papel").waitFor({ state: "visible", timeout: 10_000 });
  await chave("preset-papel").click();
  const previa = await esperar(aba, () => ({
    pronto: document.getElementById("tela-sessao").style.getPropertyValue("--seele-laranja-nerv") === "#c9a227",
  }), null, 10_000);
  confere("estilo", previa.pronto, `a prévia do conjunto papel não pintou a janela (acento ${await acento(aba)}, antes ${antes})`);
  confere("estilo", await seloAVista(aba), "o selo da prévia não apareceu");
  await ctx.captura("3-previa");

  // 4. Publicar: a metade de servidor guarda, o `tema` do servidor fica na
  //    janela, o selo some e o botão diz que já está publicado (desligado).
  await chave("gravar").click();
  const publicado = await esperar(aba, () => {
    const s = document.getElementById("selo-da-previa");
    const g = document.querySelector('.dialogo-de-mod[data-mod="seele/estilo"] [data-chave-do-mod="gravar"]');
    // O tema do servidor chega pelo `TemaMudou`, depois de a prévia sair: entre
    // os dois o acento fica vazio por um instante, e por isso se espera, e não
    // se lê uma vez.
    const acentoAgora = document.getElementById("tela-sessao").style.getPropertyValue("--seele-laranja-nerv");
    return { pronto: (!s || s.hidden) && Boolean(g?.disabled) && acentoAgora === "#c9a227", botao: g?.innerText ?? null, acento: acentoAgora, selo: Boolean(s && !s.hidden) };
  }, null, 15_000);
  confere("estilo", publicado.pronto, `publicar não deixou o tema publicado na janela, sem o selo, com o botão desligado: ${JSON.stringify(publicado)}`);
  await ctx.captura("4-publicado");

  // 5. A saída do produto fecha o diálogo; a janela segue com o tema do servidor.
  await aba.locator(".ramal-mods-voltar").click();
  const fechou = await esperar(aba, () => ({ pronto: ![...document.querySelectorAll(".dialogo-de-mod")].some(window.__visivel) }), null, 5_000);
  confere("estilo", fechou.pronto, "o diálogo não fechou pela saída do produto");
  confere("estilo", (await acento(aba)) === "#c9a227", "o tema do servidor saiu da janela ao fechar o diálogo");
  await ctx.captura("5-janela-com-o-tema");
};
