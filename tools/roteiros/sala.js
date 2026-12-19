// O SEU CÓDIGO, a agenda, «receber ligações» e a linha da sala (tarefas 23 e 29
// da F7; spec de 23/09, «"Seu código" e a agenda» e «Erros e frases», «Quem
// recebe»).
//
// 1. **A linha da sala só fala quando há o que dizer.** A sala no ar e achável
//    não escreve nada (a entrada e a sessão continuam como eram); a porta 8385
//    ocupada e o código não achável aparecem com a frase de cada um.
// 2. **Os AMIGOS mostram o SEU CÓDIGO** num campo só de leitura, à vista, com
//    COPIAR, a frase do estado da sala e a chave de receber ligações, que manda
//    `receber_ligacoes`. Desde 0483fd68 o Ramal tira o código, a chave, o
//    firewall e a agenda do PERFIL e os mostra no modal dos AMIGOS
//    (`montarAgenda`, `ramal.js`), no campo `#boot-codigo-valor`; o cartão
//    `#perfil-codigo` fica escondido e vazio. E nenhum campo editável à vista
//    traz o código.
// 3. **A agenda** mostra quem já ligou, com o nome que eu dei, o apelido entre
//    aspas e o código; BLOQUEAR manda `bloquear`, e um nome novo manda
//    `dar_nome_na_agenda`.
// 4. **O firewall do Windows (D-sala-1)**: com o motivo que o Rust leu, o
//    PERFIL diz o que fazer e para que serve a 8385, e oferece ABRIR A PORTA
//    AGORA **só quando o botão resolve** (`abrir_resolve`): sem regra no SEELE
//    instalado, sim; na cópia portátil, no bloqueio do Windows e sem o
//    instalado, não. Depois da regra criada, um reanúncio do estado velho não
//    devolve o botão.
// 5. **A tela de hospedar lê o mesmo motivo** (a parede do convite, em
//    `tela-boot.js`): a frase do Rust, e o botão só quando resolve.
//
// O duble não tem sala: o roteiro emite `seele://sala` e responde os comandos à
// mão.

const sala = (carga) => {
  for (const ouvinte of window.__SEELE_OUVINTES["seele://sala"] ?? []) {
    ouvinte({ payload: carga });
  }
};
const texto = (id) => document.getElementById(id).textContent.trim();
const CODIGO = "K9P2-CSM7-NBFR-AYQ3";

// 1. A linha da sala.
exigir(
  (window.__SEELE_OUVINTES["seele://sala"] ?? []).length > 0,
  "ninguém ouve `seele://sala`: o estado da sala nunca chega à casca",
);
// **Só onde a pessoa cuida das ligações** (decisão do dono de 31/10,
// `desenharEstadoDaSala`): a linha da entrada e a do operador não falam mais —
// ali o aviso parecia erro do servidor em que se está —, e a frase de cada
// estado vai ao PERFIL (`#perfil-sala-estado`). A promessa é a mesma: no ar e
// achável, nada; a porta ocupada e o código não achável, com a frase de cada um.
const naEntrada = () => visivel("boot-sala-estado") !== "escondida" || visivel("sala-estado") !== "escondida";
sala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: null });
await espera(100);
exigir(
  !naEntrada() && texto("perfil-sala-estado") === "",
  "a sala no ar e achável escreveu algo: «" + texto("boot-sala-estado") + texto("perfil-sala-estado") + "»",
);
sala({ estado: "Falhou", motivo: "PortaOcupada" });
await ate(() => texto("perfil-sala-estado") !== "", 1000);
relatar("porta ocupada: " + texto("perfil-sala-estado"));
exigir(
  // A frase curta da limpeza de textos da 0.19 (`SALA_PESSOAL.falhou.PortaOcupada`).
  texto("perfil-sala-estado").startsWith("Ligações pelo código paradas") &&
    texto("perfil-sala-estado").includes("8385") && texto("perfil-sala-estado").includes("em uso") && !naEntrada(),
  "a porta ocupada não foi dita no perfil (ou a entrada falou): «" + texto("perfil-sala-estado") + "»",
);
sala({ estado: "NoAr", registro: { registro: "SemResposta" }, firewall: null });
await ate(() => texto("perfil-sala-estado").startsWith("Quem liga pelo seu código não encontra você agora"), 1000);
relatar("sem resposta: " + texto("perfil-sala-estado"));
exigir(
  texto("perfil-sala-estado").startsWith("Quem liga pelo seu código não encontra você agora") && !naEntrada(),
  "o código não achável não foi dito no perfil: «" + texto("perfil-sala-estado") + "»",
);

// 2. Os AMIGOS, com o SEU CÓDIGO.
SEELE_RESPOSTAS.meu_codigo = CODIGO;
SEELE_RESPOSTAS.contatos_da_agenda = [
  { codigo: "AAAA-BBBB-CCCC-DDD0", nome: "Rafa", apelido: "rafa", visto_em: 1760000000,
    direcao: "perdida", bloqueado: false },
];
const firewallSemRegra = { motivo: "SemRegra", frase: "o firewall do Windows não tem uma regra que libere este SEELE.", abrir_resolve: true };
sala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: firewallSemRegra });
// À vista de verdade: o `visivel` da carga só lê o `hidden` do próprio nó, e o
// cartão escondido do PERFIL guardava um campo com `hidden` falso.
const aVista = (no) => no !== null && no.getClientRects().length > 0;
const amigos = document.querySelector("#tela-boot .ramal-inicio-amigos");
exigir(amigos !== null, "a Início não tem o atalho dos AMIGOS");
amigos.click();
await ate(() => document.getElementById("boot-codigo-valor").value !== "", 1500);
const campo = document.getElementById("boot-codigo-valor");
exigir(aVista(campo) && campo.closest("#ramal-agenda")?.open === true,
  "os AMIGOS abriram sem o SEU CÓDIGO à vista");
exigir(campo.value === CODIGO && campo.readOnly, "o SEU CÓDIGO não está num campo só de leitura");
const editaveis = [...document.querySelectorAll("input, textarea, [contenteditable='true']")]
  .filter((no) => aVista(no) && !no.readOnly && (no.value ?? no.textContent).includes(CODIGO));
exigir(editaveis.length === 0,
  "o SEU CÓDIGO está num campo que se edita: " + editaveis.map((no) => "#" + no.id).join(", "));
// A frase de cada estado é dita onde a pessoa cuida das ligações, à vista.
const estadoDoCodigo = document.getElementById("boot-codigo-estado");
sala({ estado: "Falhou", motivo: "PortaOcupada" });
await ate(() => estadoDoCodigo.textContent.startsWith("Ligações pelo código paradas"), 1000);
relatar("nos AMIGOS, porta ocupada: " + estadoDoCodigo.textContent.trim());
exigir(aVista(estadoDoCodigo) && estadoDoCodigo.textContent.startsWith("Ligações pelo código paradas") &&
    estadoDoCodigo.textContent.includes("8385"),
  "os AMIGOS não dizem, à vista, que a porta 8385 está em uso: «" + estadoDoCodigo.textContent.trim() + "»");
sala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: firewallSemRegra });
await espera(100);
const receber = document.getElementById("perfil-receber");
exigir(aVista(receber) && receber.closest("#ramal-agenda") !== null,
  "os AMIGOS não mostram a chave de receber ligações");
exigir(receber.checked, "a sala no ar aparece como «não recebendo»");
receber.click();
await ate(() => window.__SEELE_ARGS.receber_ligacoes !== undefined, 1000);
exigir(
  window.__SEELE_ARGS.receber_ligacoes?.receber === false,
  "desmarcar «receber ligações» não mandou `receber_ligacoes` com falso",
);

// 3. A agenda, que nos AMIGOS vem recolhida e se desenha ao abrir.
const agenda = document.querySelector("#ramal-agenda details.ramal-contatos");
exigir(agenda !== null, "os AMIGOS não têm a agenda");
agenda.querySelector("summary").click();
await ate(() => document.querySelector("#perfil-agenda li") !== null, 1000);
const linha = document.querySelector("#perfil-agenda li");
exigir(aVista(linha), "a agenda aberta não mostra a linha de quem já ligou");
exigir(linha !== null, "a agenda não desenhou quem já ligou");
relatar("agenda: " + linha.textContent.replace(/\s+/g, " ").trim());
exigir(
  linha.textContent.includes("«rafa»") && linha.textContent.includes("AAAA-BBBB-CCCC-DDD0"),
  "a linha da agenda não mostra o apelido entre aspas e o código",
);
// Pelo rótulo: desde a 0.18 a linha tem ADICIONAR AOS AMIGOS antes do BLOQUEAR.
const bloquear = [...linha.querySelectorAll("button")].find((b) => b.textContent.trim() === "Bloquear");
exigir(bloquear !== undefined, "a linha da agenda não tem BLOQUEAR");
bloquear.click();
await ate(() => window.__SEELE_ARGS.bloquear !== undefined, 1000);
exigir(
  window.__SEELE_ARGS.bloquear?.codigo === "AAAA-BBBB-CCCC-DDD0" &&
    window.__SEELE_ARGS.bloquear?.bloqueado === true,
  "BLOQUEAR não mandou `bloquear` do código da linha: " + JSON.stringify(window.__SEELE_ARGS.bloquear),
);
const nome = document.querySelector("#perfil-agenda li input");
nome.value = "Rafael";
nome.dispatchEvent(new Event("change"));
await ate(() => window.__SEELE_ARGS.dar_nome_na_agenda !== undefined, 1000);
exigir(
  window.__SEELE_ARGS.dar_nome_na_agenda?.nome === "Rafael",
  "o nome novo não foi à agenda",
);

// 4. O firewall.
exigir(visivel("perfil-sala-firewall") === "VISIVEL", "o PERFIL não diz que o firewall barra a 8385");
relatar("firewall: " + texto("perfil-sala-firewall"));
exigir(texto("perfil-sala-firewall").includes("8385"), "o aviso do firewall não diz para que serve a 8385");
const botao = () => visivel("perfil-sala-firewall-abrir");
exigir(botao() === "VISIVEL", "sem regra no SEELE instalado, o PERFIL não oferece o botão que resolve");
for (const [motivo, frase] of [
  ["OutraCopia", "o firewall do Windows libera o SEELE de C:\\Program Files\\SEELE\\SEELE.exe, e este é outra cópia. Para receber ligações e hospedar, abra o SEELE instalado."],
  ["Bloqueada", "o firewall do Windows tem uma regra que bloqueia este SEELE («SEELE»). Ela sai em Regras de Entrada."],
  ["SoNoPerfil", "o firewall do Windows libera este SEELE só em rede pública. Quem libera o SEELE no firewall é o instalador."],
]) {
  sala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: { motivo, frase, abrir_resolve: false } });
  await espera(100);
  exigir(visivel("perfil-sala-firewall") === "VISIVEL", `com ${motivo}, o PERFIL não diz que o firewall barra`);
  exigir(texto("perfil-sala-firewall").includes(frase.slice(0, 40)), `com ${motivo}, o PERFIL não diz o que fazer: «${texto("perfil-sala-firewall")}»`);
  exigir(botao() === "escondida", `com ${motivo}, o PERFIL oferece um botão que não resolve nada`);
}
sala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: null });
await espera(100);
exigir(visivel("perfil-sala-firewall") === "escondida", "com o firewall liberado, o PERFIL ainda fala dele");

// A regra criada pelo botão: um reanúncio do estado velho não devolve o botão.
const semRegra = { motivo: "SemRegra", frase: "o firewall do Windows não tem uma regra que libere este SEELE.", abrir_resolve: true };
sala({ estado: "NoAr", registro: { registro: "Registrado" }, firewall: semRegra });
await ate(() => botao() === "VISIVEL", 1000);
document.getElementById("perfil-sala-firewall-abrir").click();
await ate(() => texto("perfil-sala-firewall").includes("Pronto. Agora quem está fora da sua rede consegue ligar"), 1000);
exigir(window.__SEELE_HISTORICO.some(([cmd]) => cmd === "abrir_a_porta_no_firewall"), "o botão não pediu a regra");
sala({ estado: "NoAr", registro: { registro: "Esperando" }, firewall: semRegra });
await espera(100);
exigir(
  botao() === "escondida" && texto("perfil-sala-firewall").includes("Pronto. Agora quem está fora da sua rede consegue ligar"),
  "a regra foi criada, e o reanúncio do estado da sala devolveu o botão e a frase de antes",
);

// 5. A tela de hospedar.
const parede = () => document.querySelector("#convite-alcance .convite-alcance-parede");
const conserto = () => document.querySelector("#convite-alcance .convite-alcance-conserto");
mostrarAlcance(
  "SoRedeLocal",
  null,
  null,
  { motivo: "OutraCopia", frase: "o firewall do Windows libera o SEELE de C:\\Program Files\\SEELE\\SEELE.exe, e este é outra cópia.", abrir_resolve: false },
  null,
);
relatar("parede, cópia portátil: " + parede()?.textContent);
exigir(
  parede()?.textContent.includes("outra cópia"),
  "a tela de hospedar não mostra a frase do motivo: «" + parede()?.textContent + "»",
);
exigir(conserto() === null, "a tela de hospedar oferece, na cópia portátil, um botão que não resolve nada");
// O caminho de verdade: o HOSPEDAR AQUI, com a resposta do Rust.
SEELE_RESPOSTAS.hospedar = { ...SEELE_RESPOSTAS.hospedar, firewall: semRegra };
await entrarNaSessao();
exigir(
  parede()?.textContent === semRegra.frase,
  "o HOSPEDAR AQUI não mostrou a frase do firewall que o Rust mandou: «" + parede()?.textContent + "»",
);
exigir(conserto() !== null, "sem regra no SEELE instalado, a tela de hospedar não oferece o botão que resolve");
