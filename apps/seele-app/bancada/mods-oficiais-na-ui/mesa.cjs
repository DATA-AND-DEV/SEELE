// MESA 5.x (API 7): a entrada «Mesa», a página (sem mesa → criar → abas), um
// gesto que vai ao servidor e volta (rolar os dados, que o servidor decide, e o
// Registro que ele guarda), a ficha numa folha ao lado da página (e as fichas
// empilhando pela consulta de largura), o cabeçalho do canal
// (`canal.cabecalho`) e o palco da chamada (`chamada.palco`). Os controles são
// achados pela chave do nó (`data-chave-do-mod`) e pela aba (`data-aba`), e
// não pelo texto, que é do MOD.
"use strict";

const PAG = '.pagina-de-mod[data-mod="seele/mesa"]';
const DLG = '.dialogo-de-mod[data-mod="seele/mesa"]';
const FOLHA = '.folha-de-mod[data-mod="seele/mesa"]';

module.exports = async function roteiro(ctx) {
  const { aba, confere, esperar } = ctx;
  const na = (onde, c) => aba.locator(`${onde} [data-chave-do-mod="${c}"]`).first();
  /** Preenche o formulário de um diálogo do MOD e manda pelo botão principal do produto. */
  const enviar = async (campos) => {
    await aba.locator(DLG).waitFor({ state: "visible", timeout: 15_000 });
    for (const [c, valor] of Object.entries(campos)) {
      const campo = aba.locator(`${DLG} [data-chave-do-mod="${c}"] :is(input, textarea)`).first();
      await campo.click();
      await campo.fill(valor);
    }
    await aba.locator(`${DLG} button[type="submit"]`).first().click();
    await aba.locator(DLG).waitFor({ state: "detached", timeout: 15_000 }).catch(() => {});
  };

  // 1. A superfície monta: a entrada na navegação.
  const entrada = await esperar(aba, () => {
    const item = [...document.querySelectorAll("#lista-mods-navegacao > *")].find((n) => /Mesa/.test(n.textContent));
    return { pronto: Boolean(item) && window.__visivel(item) };
  }, null, 15_000);
  confere("mesa", entrada.pronto, "a entrada «Mesa» não montou na navegação");
  await ctx.captura("1-entrada-na-navegacao");

  // 2. O gesto: abrir. Sem mesa neste canal, a página convida a criar.
  await aba.locator("#lista-mods-navegacao").getByText("Mesa").first().click();
  await aba.locator(PAG).waitFor({ state: "visible", timeout: 15_000 });
  await na(PAG, "abrir-criar").waitFor({ state: "visible", timeout: 15_000 });
  await ctx.captura("2-sem-mesa");

  // 3. Criar a mesa: o formulário do MOD, e o servidor guarda a campanha.
  await na(PAG, "abrir-criar").click();
  await ctx.captura("3-criar-a-mesa");
  await enviar({ name: "Mesa de Teste" });
  const criada = await esperar(aba, (p) => {
    const t = [...document.querySelectorAll(p)].map((n) => n.innerText).join(" ");
    const abas = [...document.querySelectorAll(`${p} [role="tab"]`)].map((n) => n.dataset.aba);
    return { pronto: /Mesa de Teste/.test(t) && abas.includes("aba-tabuleiro") && abas.includes("aba-registro"), abas, texto: t.slice(0, 200) };
  }, PAG, 20_000);
  confere("mesa", criada.pronto, `a mesa criada não voltou do servidor com as abas: ${JSON.stringify(criada)}`);
  // Vinte e quatro entre a fileira de abas e o painel (as Configurações da 2.0).
  const respiro = await aba.evaluate((p) => {
    const t = document.querySelector(`${p} .regiao-de-mod-tiras`);
    const palco = t?.parentElement.querySelector(":scope > .regiao-de-mod-palco");
    return t && palco ? Math.round(palco.getBoundingClientRect().top - t.getBoundingClientRect().bottom) : null;
  }, PAG);
  confere("mesa", respiro === 24, `entre as abas e o painel há ${respiro} px, e não 24`);
  await ctx.captura("4-mesa-criada");

  // 4. Rolar os dados: o servidor rola, e o Registro (outra aba) guarda e mostra.
  await na(PAG, "rolar").click();
  await aba.waitForTimeout(1500);
  await aba.locator(`${PAG} [role="tab"][data-aba="aba-registro"]`).click();
  const registro = await esperar(aba, (p) => {
    const painel = document.querySelector(`${p} [role="tabpanel"]`);
    return { pronto: /1d20/i.test(painel?.innerText ?? ""), texto: (painel?.innerText ?? "").slice(0, 200) };
  }, PAG, 15_000);
  confere("mesa", registro.pronto, `o Registro não mostra a rolagem que o servidor decidiu: ${JSON.stringify(registro.texto)}`);
  await ctx.captura("5-registro-com-a-rolagem");

  // 5. Uma ficha: abre numa folha ao lado da página, que aperta. A fileira das
  //    fichas (`classe: 'fichas'`, `direcao: 'linha'` no nó) empilha pela
  //    consulta de 560 px da classe, que vence o estilo do nó.
  await aba.locator(`${PAG} [role="tab"][data-aba="aba-fichas"]`).click();
  await na(PAG, "nova-ficha").click();
  await enviar({ name: "Iria" });
  await aba.locator(FOLHA).waitFor({ state: "visible", timeout: 15_000 });
  const fichas = () => aba.evaluate((p) => {
    const n = document.querySelector(`${p} .mod-fichas`);
    return n ? { direcao: getComputedStyle(n).flexDirection, largura: Math.round(n.closest(".superficie-de-mod").getBoundingClientRect().width) } : null;
  }, PAG);
  const apertada = await fichas();
  confere("mesa", apertada && (apertada.largura > 560 || apertada.direcao === "column"), `com a folha aberta a página tem ${apertada?.largura} px e as fichas não empilharam: ${JSON.stringify(apertada)}`);
  await ctx.captura("6-ficha-na-folha");
  await aba.locator(`${FOLHA} .superficie-de-mod-sair`).click();
  await aba.locator(FOLHA).waitFor({ state: "hidden", timeout: 10_000 }).catch(() => {});
  const larga = await fichas();
  confere("mesa", larga && (larga.largura <= 560 || larga.direcao === "row"), `sem a folha a página tem ${larga?.largura} px e as fichas continuaram empilhadas: ${JSON.stringify(larga)}`);

  // 6. Amarrar a mesa à SALA 1 (o palco da chamada é da sala da mesa).
  await aba.locator(`${PAG} [role="tab"][data-aba="aba-tabuleiro"]`).click();
  await na(PAG, "configurar").click();
  await aba.locator(DLG).waitFor({ state: "visible", timeout: 15_000 });
  const sala = aba.locator(`${DLG} [data-chave-do-mod="sala"] select`).first();
  const opcao = await sala.locator("option", { hasText: /SALA 1/i }).first().getAttribute("value");
  await sala.selectOption(opcao);
  await aba.locator(`${DLG} button[type="submit"]`).first().click();
  await aba.locator(DLG).waitFor({ state: "detached", timeout: 15_000 }).catch(() => {});

  // 7. O cabeçalho do canal (`canal.cabecalho`): fechada a página, o canal
  //    mostra a mesa e o gesto de abrir de novo.
  await aba.locator(`${PAG} .superficie-de-mod-sair`).click();
  const cabecalho = await esperar(aba, () => {
    const barra = document.querySelector(".canal-cabecalho-mods");
    return { pronto: Boolean(barra) && window.__visivel(barra) && /Mesa de Teste/.test(barra.innerText), texto: barra?.innerText ?? null };
  }, null, 15_000);
  confere("mesa", cabecalho.pronto, `o cabeçalho do canal não traz a mesa: ${JSON.stringify(cabecalho.texto)}`);
  await ctx.captura("7-cabecalho-do-canal");

  // 8. O palco da chamada: entrar na SALA 1 e pôr o palco do MOD à frente. O
  //    conteúdo tem o recuo do sistema (24 px, o da grade) e para antes da barra.
  await aba.locator("text=/^SALA 1$/i").first().click();
  const botaoDoPalco = aba.locator("#palco-de-mods-ver-o-palco");
  await botaoDoPalco.waitFor({ state: "visible", timeout: 20_000 }).catch(() => {});
  if (await botaoDoPalco.isVisible()) await botaoDoPalco.click();
  const palco = await esperar(aba, () => {
    const miolo = document.getElementById("palco-de-mods-miolo");
    const barra = document.getElementById("chamada-controles");
    const filhos = miolo ? [...miolo.querySelectorAll("*")].filter((n) => n.getClientRects().length) : [];
    if (!window.__visivel(miolo) || !filhos.length) return { pronto: false };
    const m = miolo.getBoundingClientRect();
    const esq = Math.min(...filhos.map((n) => n.getBoundingClientRect().left));
    return { pronto: true, recuo: Math.round(esq - m.left), fundo: Math.round(m.bottom), barra: barra && window.__visivel(barra) ? Math.round(barra.getBoundingClientRect().top) : null, rola: getComputedStyle(miolo).overflowY };
  }, null, 20_000);
  confere("mesa", palco.pronto, `o palco da MESA não apareceu na chamada: ${JSON.stringify(palco)}`);
  if (palco.pronto) {
    confere("mesa", palco.recuo >= 24, `o palco cola na borda: recuo de ${palco.recuo} px`);
    confere("mesa", palco.barra === null || palco.fundo <= palco.barra, `o palco passa por trás da barra da chamada: ${JSON.stringify(palco)}`);
    confere("mesa", /auto|scroll/.test(palco.rola), `o palco não rola por dentro: ${palco.rola}`);
  }
  await ctx.captura("8-palco-da-chamada");
};
