# 0081 — A página com a conta aberta deriva a chave de envelope do servidor cego da semente da conta

Status: **aceito** · 19/12/2026, depois do relato do dono na página publicada da
2.0.7 (no Chrome, com a conta do dono, num servidor cego da VPS: as mensagens do
servidor não aparecem, e a tela, a câmera e o microfone não funcionam)
Data: 2026-12-19
**Emenda** o [0076](0076-o-servidor-cego.md) na chave de envelope que a página
publica no `Hello`. Sobre o [0073](0073-a-identidade-acompanha-a-pessoa-pela-conta.md)
(a identidade acompanha a pessoa pela conta).

## Contexto

Num servidor cego, a chave do grupo chega a cada membro num envelope selado para
a chave X25519 de envelope dele. O `Hello` leva essa chave no `material_e2ee`
(`0x01 ‖ X25519 pub ‖ assinatura Ed25519`), e o servidor guarda **um material
por pessoa** (`cego_materiais`, com `pessoa` como chave primária: o último
`Hello` vence).

- O app deriva a X25519 da semente Ed25519 da identidade
  (`ChaveDeEnvelope::da_semente`, `seele_core::cego::material_do_hello`).
- A página publicada na 2.0.7 sorteia uma X25519 por servidor
  (`nascerOEnvelopeWeb`). Ela faz isso mesmo com a conta aberta, quando entra
  com a identidade da conta e o servidor a vê como a mesma pessoa do app.

O efeito, no caso do dono:

1. a página troca o material da pessoa pelo dela;
2. o servidor entrega o envelope que já existe, selado para a chave do app, e a
   página não o abre;
3. como a pessoa «já tem» a época (`epocas_que_faltam` olha se o envelope
   existe, não se ele abre), ninguém recebe `CegoFaltaChave`;
4. a página fica sem a chave: as mensagens ficam trancadas, o envio é recusado,
   a voz é codificada e jogada fora, e a tela e a câmera não abrem.

## Decisão

**Com a conta aberta, a página deriva a chave de envelope da semente da conta,
como o app** (`Pedido::ChaveDaSemente` do `seele_web_cego.wasm`, sobre o
`ChaveDeEnvelope::da_semente` que já existia; `envelopeDaSementeWeb` em
`cego-web.js`). **Sem conta aberta, nada muda**: a página segue com a chave
sorteada por servidor.

A troca é imediata e não migra nada. O registro do servidor no IndexedDB
continua guardando a sorteada, que só deixa de ser usada enquanto a conta está
aberta.

## O que não muda

`api/`, `seele-proto`, o formato do fio, o servidor e o serviço de contas.

## O que muda para a segurança

**A semente da conta no navegador passa a abrir o histórico cego** de todo
servidor em que a pessoa é membro. Antes, ela já assinava como a pessoa em
todos os servidores e abria as listas; agora abre também as épocas da chave do
grupo. É o mesmo poder que o `identity.key` tem no app.

**Nenhum segredo novo entra na página.** Os 32 bytes da semente já estavam lá
desde a conta na página, porque as listas precisam deles.

Onde a semente e a derivada ficam (`conta-web.js`, `cego-web.js`):

- **Conta aberta:** a semente fica na memória da aba (`aberta.identidade`).
- **«Lembrar neste navegador»:** a semente fica também no IndexedDB
  `seele-conta-web`, cifrada com AES-GCM numa chave do WebCrypto não
  exportável. Sair da conta apaga a lembrança.
- **A derivada:** sai do `.wasm` uma vez por abertura da conta e é embrulhada
  na hora numa AES-GCM não exportável. Fica só na memória (`aberta.envelope`) e
  nunca vai ao IndexedDB. A cópia da semente usada para derivar é zerada.

**Quem alcança a semente:** qualquer código que rode na origem da página. Isso
inclui um XSS, uma extensão com acesso ao site e quem tem o perfil do navegador
destravado, se a conta foi lembrada. A barreira continua sendo a CSP da página
(`script-src 'self' 'wasm-unsafe-eval'`), que não muda.

## O que esta decisão não resolve (ressalvas abertas)

1. **Mídia antes do `CegoEstado` na primeira visita.** Num servidor cego que a
   página ainda não conhece, se a voz, a câmera ou a tela abrirem antes de o
   servidor se anunciar cego, um quadro pode sair em claro: o gancho de cifra só
   entra depois do `CegoEstado`. A janela é a mesma com esta decisão e sem ela.
   Pelo código, o app tem a mesma janela na primeira visita.
2. **Um material por pessoa, não por aparelho** (`cego_materiais`,
   `ON CONFLICT(pessoa)`).
   - Com a mesma semente, o app e a página publicam o mesmo material e não
     brigam.
   - Dois aparelhos da mesma pessoa com chaves diferentes ainda se atropelam: o
     que entrou por último guarda o seu material, e as épocas seladas nessa
     janela vão para ele. São os casos da página sem conta com o app, e do app
     reinstalado com outra identidade.
3. **Época já selada para a chave sorteada.** Uma época pode ter nascido
   enquanto o material guardado era o da página publicada. Isso acontece num
   giro por banimento ou expulsão feito por outro membro. O envelope do dono
   dessa época está selado para a sorteada: a derivada não o abre, e o servidor
   não pede de novo, porque o envelope existe. Só um giro novo resolve.
4. **A identidade do app tem de ser a da conta.** A decisão só ajuda se o app
   do desktop usa a identidade da conta: o «Seu código» do app deve ser igual
   ao da aba CONTA da página.
5. **A sorteada antiga fica no IndexedDB** daquele servidor. Ela não é usada
   enquanto a conta está aberta e volta a ser ao sair.

## Alternativas

- **Material por aparelho no servidor** (`cego_materiais` por
  `(pessoa, aparelho)`, com um envelope por aparelho). Resolveria as ressalvas
  2 e 4, mas muda o `Hello`, o fio, a persistência e o servidor. Pede
  `seele-proto` e um ADR de protocolo.
- **A conta guardar o convite com a chave** (o envelope ou o segredo do convite
  cego nas listas da conta). Descartada porque:
  - põe material da chave do grupo no serviço de contas, que hoje não vê nada
    dos servidores cegos;
  - muda o formato das listas;
  - só cobre as épocas do convite;
  - não conserta o material trocado no servidor.
- **A página pedir o envelope de novo quando ele não abre** (`CegoFaltaChave`
  quando o envelope não abre). Exige mudar o servidor e o protocolo.

## Prova

- **`apps/seele-app/bancada/cego-pela-conta.cjs`**, nos dois motores, a 1440.
  O cenário:
  - o app do dono, com a semente da conta, cria a chave do grupo e escreve;
  - o app grava o servidor na conta como a sincronia grava;
  - a página entra na conta e clica no cartão da Início, nas duas formas do
    endereço (`#CÓDIGO` e `IP:porta`).

  O que passa:
  - a página tem a chave;
  - a mensagem antiga aparece aberta;
  - a nova chega aberta ao vivo;
  - a página escreve;
  - no Chromium, a voz, a câmera e a tela saem cifradas.

  Com o JavaScript da página da 2.0.7, a mesma bancada reprova.
- **`cargo test -p seele-web-cifra --features cego
  a_chave_da_semente_e_a_do_app_nativo`**: a chave da página é a do app para a
  mesma semente.

## Custo de reverter

Baixo. Basta voltar o `Hello` da página a publicar a sorteada também com a
conta aberta. Nada foi gravado em formato novo, e o servidor não mudou. O
defeito do relato volta.
