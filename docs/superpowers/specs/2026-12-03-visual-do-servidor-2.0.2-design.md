# O visual do servidor na 2.0.2: título, recorte e banner

**Data:** 03/12/2026 · **Situação:** aprovado pelo dono («pode seguir»).

## O pedido do dono

> «o recorte da imagem do servidor e também banner para o servidor […] o nome do
> servidor aparece em cima do título e deixa um negócio meio desproporcional do
> título do canal de texto […] Tem que tirar isso daí. Dá uma repaginada visual
> e dá uma visualizada.»

A captura de antes está em `tools/capturas-interface-2.cjs`, cena
`desktop-conversa`. No alto da conversa aparece «Clube do Vale», pequeno, em
cima de «# geral» em letra grande. O nome repete o que a lista de canais já
mostra e empurra o título do canal para baixo.

## 1. O alto da conversa e a repassada visual

- **Tirar o nome do servidor de cima do título do canal.** O alto da conversa
  mostra, numa linha só:
  - o ícone do canal (`#`, voz…);
  - o nome do canal;
  - a descrição ou o tópico do canal, se houver, em texto de apoio na mesma
    linha, cortado com reticências;
  - à direita, as ações (busca etc.).
- **A mesma altura nos três topos**: a lista de canais, a conversa e os
  membros. As linhas de baixo dos três ficam alinhadas.
- **A repassada nesta tela:**
  - espaçamentos coerentes;
  - o ícone de busca, hoje minúsculo, com o tamanho dos outros ícones e uma
    área de clique decente;
  - o quadrado solto no canto do topo da lista de membros, que se explica ou
    sai;
  - o mesmo cuidado no celular e no navegador, que usam a mesma `ui/`.
- **O que não muda:** o fluxo, os textos que não são esses, as cores do tema.

## 2. O recorte da imagem do servidor

- Trocar a imagem do servidor passa pela mesma camada de recorte do perfil
  (`camada-recorte.js`, `#recorte`):
  - moldura **quadrada**;
  - arrastar e aproximar;
  - Confirmar direto pega o centro.
- Quem recorta é o Rust, como no perfil, sobre os bytes de origem. Depois, a
  redução de sempre até o teto do ícone (`MAX_SERVER_ICON_LEN`, 256 px).
- Vale no app e no navegador (`ponte-web.js`).

## 3. O banner do servidor

- **Onde aparece:**
  - no **alto da lista de canais**, atrás do nome e da imagem do servidor, como
    no Discord;
  - também na prévia do convite.
  - Sem banner, tudo continua como hoje.
- **O formato:**
  - largo, **3:1** **(escolha do coordenador)**, por exemplo 960 × 320;
  - redução no Rust até um teto de bytes que o agente fixa olhando o teto da
    capa do perfil e o tamanho máximo de um quadro de controle;
  - um GIF animado é aceito se o perfil já aceita para a capa; senão, só
    estático.
- **Quem troca:** quem tem `AdministerServer`, como na imagem do servidor. Fica
  em **Configurações do servidor**, ao lado da imagem, com o mesmo recorte e a
  moldura 3:1, e com «Remover banner».
- **O protocolo 18:**
  - `ClientMessage::SetServerBanner { banner: Option<Vec<u8>> }` e
    `ServerMessage::ServerBannerChanged { banner: Option<Vec<u8>> }`, com os
    próximos ordinais livres depois dos que a 2.0.1 usa;
  - os ordinais 74 a 77 e 86 continuam reservados;
  - o servidor manda `ServerBannerChanged` logo depois do aperto de mão, como
    o ícone, e só a quem negociou o 18;
  - o servidor guarda o banner no banco, numa migração nova;
  - o **servidor cego** também guarda e repassa o banner, que é aparência
    pública do servidor, como o ícone;
  - num servidor que só fala até o 17, o app não oferece trocar o banner e não
    mostra nada;
  - um app 2.0.1 num servidor 2.0.2 continua funcionando;
  - a faixa passa a ser do 10 ao 18.
- **Conformidade:** a conformidade do protocolo e os vetores (`xtask
  check-vetores`, se houver vetor por mensagem) recebem as duas mensagens
  novas.

## Verificação

- Testes do protocolo para as mensagens novas: ida e volta, teto, recusa acima
  do teto, recusa sem permissão.
- Teste do servidor: grava, anuncia, sobrevive a reiniciar, cego incluído.
- Bancadas de navegador em `apps/seele-app/bancada/`: o alto da conversa sem o
  nome do servidor, o recorte da imagem do servidor e o banner na lista de
  canais.
- Capturas de antes e depois com `tools/capturas-interface-2.cjs`, nas cenas
  `desktop-conversa`, `desktop-chamada`, `desktop-menu-do-servidor`,
  `celular-canais` e `web-desktop-conversa`, mais uma cena nova com banner.
