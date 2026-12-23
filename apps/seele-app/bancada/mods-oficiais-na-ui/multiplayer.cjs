// MULTIPLAYER 1.x (API 8): a entrada «Multiplayer», o diálogo do seletor,
// criar um servidor de jogo (a metade de servidor de verdade guarda), a
// configuração com as abas e o `arquivo` do modpack, que diz o tipo de
// verdade («modpack», e não «imagem») e o teto do produto.
//
// SIMULADO: o MULTIPLAYER declara `plataformas: ["app"]` e uma metade de
// máquina, que o navegador não roda; a bancada sobe a CÓPIA sem `plataformas`,
// `maquina` e `poderes` (ver `copiarOPacote`), e o que se prova aqui é o
// desenho da metade de janela e a metade de servidor, não a máquina.
"use strict";

const DLG = '.dialogo-de-mod[data-mod="seele/multiplayer"]';

module.exports = async function roteiro(ctx) {
  const { aba, confere, esperar } = ctx;
  const chave = (c) => aba.locator(`${DLG} [data-chave-do-mod="${c}"]`).first();

  // 1. A superfície monta: a entrada na navegação.
  //    Desde o ramal (18/12), um MOD de ajuste abre pelos Mods do servidor.
  const abrir = `[data-mod-da-acao="seele/multiplayer"][data-acao-de-mod="abrir-multiplayer"]`;
  await aba.evaluate(() => CASCA.modaisDoServidor.mods());
  const entrada = await esperar(aba, (qual) => ({ pronto: [...document.querySelectorAll(qual)].some(window.__visivel) }), abrir, 15_000);
  confere("multiplayer", entrada.pronto, "o «Configurar» não apareceu nos Mods do servidor");
  await ctx.captura("1-entrada-na-navegacao");

  // 2. O gesto: abrir. O seletor oferece a receita do Minecraft.
  await aba.locator(abrir).locator("visible=true").first().click();
  await aba.locator(DLG).waitFor({ state: "visible", timeout: 15_000 });
  await chave("criar:minecraft").waitFor({ state: "visible", timeout: 15_000 });
  await ctx.captura("2-seletor");

  // 3. Criar: a metade de servidor guarda, e a configuração abre com as abas.
  await chave("criar:minecraft").click();
  const config = await esperar(aba, (d) => {
    const abas = [...document.querySelectorAll(`${d} [role="tab"]`)].map((n) => n.dataset.aba);
    return { pronto: abas.includes("aba-geral"), abas };
  }, DLG, 15_000);
  confere("multiplayer", config.pronto, `a configuração não abriu com as abas: ${JSON.stringify(config)}`);
  const respiro = await aba.evaluate((d) => {
    const t = document.querySelector(`${d} .regiao-de-mod-tiras`);
    const palco = t?.parentElement.querySelector(":scope > .regiao-de-mod-palco");
    return t && palco ? Math.round(palco.getBoundingClientRect().top - t.getBoundingClientRect().bottom) : null;
  }, DLG);
  confere("multiplayer", respiro === 24, `entre as abas e o painel há ${respiro} px, e não 24`);
  await ctx.captura("3-configuracao");

  // 4. O modpack: a variante com mods traz a aba Mods, e nela o `arquivo` do
  //    .mrpack diz o tipo e o teto.
  if (!config.abas.includes("aba-mods") && (await chave("variante:com-mods").count())) {
    await chave("variante:com-mods").click();
    await esperar(aba, (d) => ({ pronto: Boolean(document.querySelector(`${d} [role="tab"][data-aba="aba-mods"]`)) }), DLG, 10_000);
  }
  await aba.locator(`${DLG} [role="tab"][data-aba="aba-mods"]`).click();
  const pack = await esperar(aba, (d) => {
    const b = document.querySelector(`${d} [data-chave-do-mod="pack:arquivo"]`);
    return { pronto: Boolean(b), exigencia: b?.dataset.exigencia ?? null, depois: b ? getComputedStyle(b, "::after").content : null };
  }, DLG, 10_000);
  confere("multiplayer", pack.pronto, "a aba Mods não trouxe o arquivo do modpack");
  confere("multiplayer", pack.exigencia === "modpack · até 64 MB" && !/imagem/.test(pack.depois ?? ""), `o arquivo do .mrpack não diz o tipo de verdade: ${JSON.stringify(pack)}`);
  await aba.locator(`${DLG} [data-chave-do-mod="pack:arquivo"]`).scrollIntoViewIfNeeded();
  await ctx.captura("4-aba-mods");

  // 5. A saída do produto fecha o diálogo (com a pergunta do produto, se sujo).
  await aba.locator(".ramal-mods-voltar").click();
  // Escolher a variante deixou a configuração por salvar: o produto pergunta
  // antes de fechar («Fechar sem salvar?»), e a bancada descarta.
  const confirmar = aba.locator("#moderar-confirmar");
  if (await confirmar.waitFor({ state: "visible", timeout: 2_000 }).then(() => true, () => false)) await confirmar.click();
  const fechou = await esperar(aba, (d) => ({ pronto: ![...document.querySelectorAll(d)].some(window.__visivel) }), DLG, 8_000);
  confere("multiplayer", fechou.pronto, "o diálogo não fechou pela saída do produto");
};
