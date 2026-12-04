# A turma beta: papéis, convites e regalias — desenho

**Data:** 04/12/2026 · **Situação:** proposta, **o dono decide**. Só desenho:
nada aqui está implementado. Maquetes em
`/private/tmp/claude-501/-Users-dev-alexandre-SEELE/ab598d75-e4a6-4974-96ca-795950a165ca/scratchpad/beta-testers/`
(HTML e PNG, uma por seção, citadas abaixo).

## O pedido do dono

> «Essa insígnia de beta tester vai seguir com as pessoas que a gente
> convidar. Então a gente vai ter que criar um sistema de convites para as
> pessoas aceitarem e se tornarem beta testers. Essas pessoas vão receber
> algumas regalias. Não chega a ter alguns direitos, porque elas não são
> Premium beta testers, são só beta testers. Pensa num pacotinho legal de
> design […] para dar para essas pessoas que apoiaram a gente. Se quiser,
> também achar uma coisa de servidor legal.»

## A recomendação, em uma tela

- **Dois papéis públicos:** «Beta tester» (entrou por convite, sem Premium) e
  «Premium · Beta tester» (Premium e da turma). A **isenção do uso justo** sai
  do papel e vira uma marca interna, só do administrador.
- **Convites:** link de uso único com prazo (`get.seele.sh/beta/#BETA-…`),
  criado pelo dono na linha de comando e, logo depois, numa seção
  «Administração» protegida do painel. A pessoa aceita no painel, logada, ou
  no app. O serviço guarda só o resumo do código.
- **O pacotinho (4 regalias):**
  1. o selo próprio, um hexágono violeta;
  2. a moldura «Prisma», que só a turma tem;
  3. o canal beta de atualização;
  4. o «carimbo da bancada» nos servidores de quem é da turma, no cartão da
     tela inicial.

  Tudo cosmético ou simbólico, e tudo conferido pelo selo assinado.
- **Na 2.0.3:** papéis, convites pela linha de comando, a página de aceitar e
  as quatro regalias. **Depois:** a administração no painel (se não couber),
  os agradecimentos e a capa animada.

## 1. Os papéis, sem ambiguidade

| Papel (nome na tela) | Como se entra | Premium? | Selo (`TipoDoSelo`) | Serviço (`tipo`) | Regalias da turma | Isento do uso justo |
|---|---|---|---|---|---|---|
| **Premium** | assina | sim | `Premium` (0) | `"premium"` | não | não |
| **Premium · Beta tester** | assina **e** está na turma | sim | `PremiumBeta` (1) | `"premium_beta"` | sim | só com a marca do administrador |
| **Beta tester** | aceita um convite (ou o administrador dá) | **não** | `Beta` (2, **novo**) | `"beta"` | sim | não (não tem servidor na VPS para isentar) |

**A isenção do uso justo** é o que a marca `beta_testers` faz hoje: tira o
teto de 720p30 dos servidores do titular na VPS do SEELE. Ela deixa de ser um
papel e vira uma coluna, dada só pelo administrador. Hoje coincide com
«Premium · Beta tester» para todo mundo, porque todas as marcas existentes
foram dadas à mão. A conta do dono continua isenta.

> **Refinamento do brief (escolha do agente; o dono confirma):** o brief
> pedia «Premium · Beta tester = Premium sem o uso justo». Eu separo as duas
> coisas porque um selo público não deve anunciar uma isenção de tráfego, e
> porque, senão, um convidado que assina o Premium ganharia a isenção sozinho.
> Com a separação, esse convidado vira «Premium · Beta tester» no selo e
> continua com o uso justo normal, a menos que o dono dê a isenção. Se o dono
> preferir o sentido estrito, basta emitir `PremiumBeta` só quando
> `isento_uso_justo = 1`; o resto do desenho não muda.

### Como a marca atual se divide (sem quebrar nada)

- **Banco (`beta_testers`).** A tabela continua sendo «quem está na turma».
  A migração acrescenta colunas com `ALTER TABLE`, no mesmo estilo de «um
  banco de antes ganha a coluna»:
  - `isento_uso_justo INTEGER NOT NULL DEFAULT 1`. O padrão 1 mantém o
    sentido antigo das linhas que já existem; o convite grava 0.
  - `origem TEXT NOT NULL DEFAULT 'administrador'` (`'administrador'` ou
    `'convite'`) e `convite INTEGER NULL`, que diz qual convite foi usado.
  - `numero INTEGER UNIQUE`: o «beta tester nº N». Nas linhas antigas ele é
    preenchido pela ordem de `desde`, então o dono é o nº 1. Um número nunca
    volta a ser usado.
  - `agradecimentos TEXT NULL`: o apelido para a página de agradecimentos.
    `NULL` quer dizer «não quero aparecer».
- **Serviço (`plataforma.rs`):**
  - `e_beta_tester` continua, com o sentido «está na turma».
  - Entra `e_isento_do_uso_justo`.
  - A rota interna da frota mantém o campo **`titular_beta`** (a frota
    implantada lê esse nome), mas ele passa a ser calculado pela isenção. A
    doc do campo diz isso; um `titular_isento` com o nome certo fica para
    quando a frota for reimplantada.
  - `/v1/plano` mantém `beta_tester` e ganha `isento_uso_justo`.
- **Linha de comando:**
  - `conceder --beta` faz o mesmo que hoje: turma **e** isenção.
  - Entra `conceder --beta --sem-isencao`, que dá só a turma.
  - `revogar --beta` tira as duas coisas.
- **Selo (`POST /v1/selo`):**
  - turma e titular Premium em vigor → `premium_beta`;
  - turma sem Premium, incluindo membro de família e carência → `beta`;
  - só Premium → `premium`;
  - nem um nem outro → `403 sem_selo`.
- **`TipoDoSelo::Beta`** entra no fim do enum (ordinal 2), com o nome
  acessível «Beta tester». Um app que não conhece o ordinal falha a leitura,
  e no selo falha de leitura já quer dizer «sem selo, calado». Então um app
  antigo só deixa de mostrar o selo novo. O selo ainda não foi publicado:
  trocar o glifo do `PremiumBeta` sai barato (maquete 1).

**Os glifos** (`1-selos-1440.png`). A roseta quer dizer Premium e o hexágono
quer dizer turma:
- **Premium:** a roseta com o visto, como hoje.
- **Premium · Beta tester:** a roseta com um hexágono vazado e um ponto
  violeta no meio.
- **Beta tester:** o hexágono no contorno, com um ponto no meio.

As formas são diferentes, não só as cores, e o nome vai no `aria-label`. A
cor nova da turma é a **violeta-sinal `#B4A7FF`** (8,4:1 sobre o painel). O
azul fica de fora, porque é a cor da identidade verificada.

## 2. O sistema de convites

**Quem cria:** só administradores. Os beta testers não convidam ninguém (o
pedido diz «as pessoas que a gente convidar»).
- **Linha de comando, na 2.0.3:**
  - `seele-contas convite criar [--usos 1] [--dias 14] [--nota "…"]` imprime
    o link e o código **uma vez só**;
  - `convite listar`;
  - `convite cancelar <nº>`;
  - `revogar --beta --convite <nº>` tira da turma, de uma vez, todo mundo que
    entrou por um convite que vazou.
- **Seção «Administração › Convites beta» no painel** (maquete 4,
  `4-admin-1440.png`):
  - Aparece só para contas da tabela nova `administradores (conta, desde)`.
    Uma conta só vira administradora pela linha de comando
    (`seele-contas admin conceder <e-mail>`).
  - Criar, cancelar e tirar alguém da turma pedem a senha de novo. Essa
    reautenticação **passa pelo desafio do serviço** (o mesmo do «entrar») e
    deixa a sessão elevada por 10 minutos. A conferência que o `.wasm` faz
    hoje em «Senha pedida» não prova nada ao servidor.
  - Cada ação fica numa tabela `registro_admin` (quando, quem, ação, nº do
    alvo), sem e-mails.
  - Uma chave `admin_no_painel` (padrão desligada) permite lançar só a linha
    de comando primeiro.

**A forma do convite:**
- **Código:** 100 bits do gerador seguro, em base32 Crockford, escritos
  `BETA-XXXXX-XXXXX-XXXXX-XXXXX`. Minúsculas e falta de hífens são aceitas.
  O prefixo evita confusão com o código do servidor, que tem o mesmo formato
  em quatro grupos.
- **Link:** `https://get.seele.sh/beta/#BETA-…`. O código vai depois do `#`,
  então não chega ao servidor nem ao `Referer` até a pessoa clicar em
  «Aceitar».
- **Padrões:** 1 uso e 14 dias. Os limites são de 1 a 25 usos, de 1 a 30 dias
  e no máximo 20 convites em aberto. Um convite de vários usos (para um grupo
  ou um evento) aparece marcado na lista.

**Como a pessoa aceita** (maquete 3, `3-aceitar-1440.png` e `-390.png`):
- **No painel** (`get.seele.sh/beta/`):
  1. A página mostra o convite, o que vem nele e, numa caixa, **o que não vem**
     (nada do Premium).
  2. Sem sessão, a página oferece «Entrar» ou «Criar uma conta SEELE». O
     código fica no `sessionStorage` da aba e a pessoa volta à página depois.
  3. Com sessão, ela clica em «Aceitar e entrar para a turma», que chama
     `POST /v1/beta/aceitar {codigo}` e devolve `{numero, desde}`.
  4. Aparece «Beta tester nº 14», com «Abrir o SEELE».
- **No app:** em Configurações › Conta › Programa beta › «Tenho um convite»,
  a pessoa cola o link ou o código, e o app chama a mesma rota com a sessão do
  app. Um extra barato: o campo «+ › Adicionar um servidor» reconhece o
  prefixo `BETA-` e leva a pessoa para lá.
- **Sem conta:** a pessoa cria a conta pelo fluxo de sempre e precisa
  **confirmar o e-mail** antes de aceitar. Nada fica reservado antes do
  aceite.
- **O aceite é uma transação só:** confere se o resumo existe, se o convite
  não venceu, não foi cancelado e ainda tem usos, e se a turma não está
  cheia. Aí soma o uso e grava a linha com `origem='convite'` e
  `isento_uso_justo=0`.

**Cancelar e sair:**
- Um convite cancelado antes do uso para de valer na hora.
- Tirar alguém da turma corta o selo **na próxima emissão**. Um selo já
  emitido continua valendo até vencer, em no máximo 7 dias (ver Riscos).
- A própria pessoa sai em Painel › Conta › Programa beta › «Sair da turma»
  (`DELETE /v1/beta`). O número dela não volta a ser usado.

**Rotas novas do serviço de contas:**

| Rota | Quem | O que faz |
|---|---|---|
| `POST /v1/beta/aceitar` | sessão | `{codigo}` → `{numero, desde}`. Se a pessoa já é da turma, `409 ja_e_beta` e o convite não é gasto. Turma cheia: `409 turma_cheia`, sem gastar. Convite inválido, vencido ou cancelado: sempre o mesmo `400 convite_invalido`. Excesso de tentativas: `429`. |
| `GET /v1/beta` | sessão | `{turma: bool, numero, desde, agradecimentos}` |
| `PUT /v1/beta/agradecimentos` | sessão | `{apelido \| null}` |
| `DELETE /v1/beta` | sessão | sai da turma |
| `GET /v1/admin/beta` | admin | resumo, convites e turma (e-mails mascarados) |
| `POST /v1/admin/beta/convites` | admin com sessão elevada | `{usos, dias, nota}` → `{numero, codigo, vale_ate}`. O código só aparece nesta resposta. |
| `DELETE /v1/admin/beta/convites/{n}` | admin com sessão elevada | cancela o convite |
| `DELETE /v1/admin/beta/turma/{numero}` | admin com sessão elevada | tira a pessoa da turma (nunca a isenção, que só sai pela linha de comando) |

**O que o serviço guarda (o mínimo, LGPD):**
- `convites_beta (id, resumo BLOB UNIQUE, criado_em, vale_ate, usos_max,
  usos, cancelado_em, nota NULL, criado_por)`.
  - O resumo é `SHA-256("seele/convite-beta/v1" ‖ código normalizado)`.
    **O código em claro nunca é guardado.**
  - A nota é opcional, só o administrador a vê e ela é **apagada 30 dias**
    depois do uso, do vencimento ou do cancelamento.
  - O convite não guarda nome nem e-mail de quem foi convidado. Também não
    há a opção de amarrar o convite a um e-mail: o uso único já resolve, e
    amarrar seria guardar um dado pessoal à toa.
- `beta_testers` com as colunas da seção 1. Apagar a conta apaga a linha
  (`ON DELETE CASCADE`, como hoje).
- **Bases legais:**
  - a execução do serviço, para a marca e o número;
  - o **consentimento**, para os agradecimentos (desligados por padrão,
    revogáveis, retirados no build seguinte do site).
- Os IPs ficam só na janela da tabela `tentativas`, que já existe.

**Anti-abuso:**
- A tabela `tentativas` limita os códigos errados a 5 por conta por hora e
  20 por IP por hora.
- A resposta de erro é sempre a mesma. Com 100 bits, adivinhar não é
  plausível; o limite existe para segurar robôs.
- O e-mail precisa estar confirmado.
- Quem já é da turma não gasta um convite.
- A turma tem teto (`beta.teto_da_turma`, padrão 100) e há limites de usos,
  de prazo e de convites em aberto.
- Para um convite que vazou, há a lista de quem entrou por ele e o
  `--convite <nº>`, que tira todos de uma vez.
- Administração: sessão elevada pelo desafio do serviço, registro de cada
  ação, chave para desligar a seção e o mesmo esquema de sessão e de origem
  das outras rotas do painel.

## 3. O pacotinho de regalias

| # | Regalia | Veredito | Por quê |
|---|---|---|---|
| 1 | **Selo próprio «Beta tester»** (hexágono violeta) | **recomendada** | É a insígnia que «segue com as pessoas»; assinada, ninguém finge. |
| 2 | **Moldura «Prisma»**: um gradiente cônico violeta → fósforo → osso girando em volta da foto | **recomendada** | É bonita, ninguém mais tem, e é parente dos efeitos que já existem (Aurora, Brilho, Pulso). |
| 3 | **Canal beta de atualização** | **recomendada** | É o que um beta tester de verdade quer: chegar antes. O custo é baixo. |
| 4 | **Carimbo da bancada** no cartão do servidor de quem é da turma | **recomendada** | É «a coisa de servidor legal». É parado e não colide com o Premium. |
| 5 | Capa «Sinal»: uma forma de onda desenhada pelo app quando a pessoa não põe capa | fase 2 | Bonita, mas pede uma capa procedural nova no app e na página web. |
| 6 | Nome na página `get.seele.sh/obrigado` (opcional) | fase 2 | Barata, mas depende de um build do site com a lista exportada (`seele-contas agradecimentos --json`). |
| 7 | Sala da turma: um servidor oficial do SEELE onde os beta testers falam com quem faz o SEELE | fase 2 | Hospedada pela casa, com convite VIP. É do SEELE, não é um servidor na VPS da pessoa. |
| 8 | Cor ou gradiente exclusivo do perfil | não | A cor do perfil é um RGB no fio; um gradiente pede fio novo e disputa com a Prisma, que já é a cor da turma. |
| 9 | Tema de servidor exclusivo pelo ESTILO | não | Um mod é conteúdo do servidor: qualquer pessoa copia, e cercar o tema mudaria o modelo dos mods. Em vez disso, um tema «Bancada» público na galeria, com crédito à turma. |

### Como as quatro recomendadas funcionam

- **Selo:** ver a seção 1. Aparece no cartão do perfil, na lista de pessoas e
  em «Seu perfil» (maquete 1, e `2-perfil-1440.png`).
- **Moldura Prisma** (maquete 2):
  - `Efeito::Prisma` entra **no fim** do enum do perfil, no **fio 19**, com
    portão `desde=19`.
  - A pílula «Prisma» só aparece em «Seu perfil» para quem tem o próprio selo
    `Beta` ou `PremiumBeta`.
  - O app só publica Prisma num servidor que fala 19 e enquanto tem esse
    selo. Num servidor que fala 18, ou fora da turma, publica **Aurora**. A
    escolha fica guardada e volta quando der.
  - O servidor 19 repassa Prisma só a pares 19 e manda Aurora aos pares
    antigos, como já faz com o selo.
  - **Quem vê** só desenha Prisma se o selo da pessoa conferir como `Beta` ou
    `PremiumBeta`; senão, desenha Aurora.
  - Com `prefers-reduced-motion`, o anel fica parado. Fora da vista, não
    anima.
  - O custo é um `conic-gradient` com máscara girando por `@property`: GPU,
    sem layout nem JS.
- **Canal beta** (maquete 2, Configurações › Conta › Programa beta):
  - A preferência «Receber as versões beta» só aparece com o próprio selo da
    turma.
  - Ligada, o atualizador usa outro endereço (no Tauri 2,
    `updater_builder().endpoints(…)` em tempo de execução), por exemplo um
    `latest-beta.json` numa release fixa do SEELE-RELEASES. A escolha do
    caminho é de quem implementar.
  - A assinatura do pacote é a mesma, então a integridade é igual à do canal
    estável.
  - **É um portão de conveniência, não de segurança:** os binários beta são
    públicos.
  - Para sair, a pessoa desliga e espera a próxima versão estável maior,
    porque o atualizador não volta versão.
  - No celular, o canal beta segue a loja e fica fora deste desenho.
- **Carimbo da bancada** (maquete 5, `5-servidor-1440.png`):
  - No cartão «Onde você está» do servidor cujo **dono** é da turma vão:
    - uma pastilha «bancada beta» com o hexágono, no **canto inferior
      direito do banner**;
    - uma faixa de 3 px com as **barras de teste** (do cartão de teste da TV,
      nas cores da casca), **dentro** do cartão, no fim do conteúdo.
  - É **estático**: custo zero de CPU e GPU.
  - Foi combinado com o t17p (servidores-na-inicial), cujas propostas
    Premium são:
    - (A) um anel animado em volta do cartão inteiro;
    - (B) um brilho diagonal no banner;
    - (C) partículas na metade de cima do banner.

    O carimbo e a faixa ficam fora dessas zonas. Por isso a faixa **não** é a
    borda: a borda é da (A).
  - Para um dono «Premium · Beta tester», o efeito Premium e o carimbo
    aparecem juntos.

## 4. O que não é regalia

O programa beta **não dá nenhum direito do Premium**:
- nenhum servidor na VPS do SEELE;
- nenhum nome `seele://`;
- nenhuma chamada pessoal pela VPS;
- nenhum tráfego ou isenção do uso justo;
- nenhuma vaga de família;
- nenhum desconto automático.

A página de aceitar e o bloco «Programa beta» dizem isso com essas palavras.
Os efeitos animados do cartão do servidor também são do Premium; a turma
ganha o carimbo parado.

## 5. Como o app confere tudo sem confiar no servidor

- **Uma fonte só:** o `SeloDoPerfil`, assinado pela chave do serviço, que
  mora na VPS e nunca sai dela.
  - O servidor só repassa o selo e o amarra à identidade da sessão (aceita o
    selo só de quem tem a chave daquela identidade).
  - Quem vê confere a assinatura, a validade e, quando conhece a chave, a
    identidade. Qualquer falha vira «sem selo», em silêncio.
- **Cada regalia lê o selo conferido, nunca um campo que o servidor diz:**
  - A **Prisma** só é desenhada com o selo da turma conferido. Um app
    adulterado que publique Prisma sem selo aparece como Aurora para os
    outros.
  - O **carimbo** usa o selo do dono, conferido pela mesma via que o t17p
    escolher para o Premium (o `SeloDoMembro` do dono; o nome da função vem
    no relatório dele). Um servidor que mente sobre quem é o dono não ganha
    carimbo.
  - O **canal beta** e a pílula Prisma em «Seu perfil» usam o próprio selo do
    app (`meu_selo`), que vem por HTTPS da sessão. É conveniência: os
    binários são públicos.
- **O painel** lê `GET /v1/beta` na própria sessão e não precisa conferir a
  assinatura (é o próprio serviço respondendo).

## 6. Fases

- **Fase 0, ainda na 2.0.2 (opcional, um commit pequeno, se o coordenador
  quiser):**
  - o glifo novo do `PremiumBeta`;
  - `TipoDoSelo::Beta` com o nome e o glifo, mais o vetor do teste.

  Assim os apps da 2.0.2 já desenham o selo «Beta tester» no dia em que o
  serviço começar a emiti-lo. Sem isso nada quebra: a 2.0.2 só não mostra o
  selo novo.
- **Fase 1, na 2.0.3:**
  - **Contas:**
    - a migração da `beta_testers`, a isenção separada e `titular_beta`
      calculado pela isenção;
    - `convites_beta`, a linha de comando `convite …`, as rotas `/v1/beta/*`
      e o selo `beta`.
  - **Site:** a página `get.seele.sh/beta/` e o bloco «Programa beta» em
    Painel › Conta (número, sair, agradecimentos desligados).
  - **App:**
    - o bloco «Programa beta», «Tenho um convite» e o canal beta;
    - a moldura Prisma (fio 19);
    - o carimbo da bancada, junto com o efeito Premium do t17p.
- **Fase 1b, na 2.0.3 se couber, senão na 2.0.4:** a seção Administração no
  painel, com `administradores`, a sessão elevada e o `registro_admin`. Até
  lá, o dono usa a linha de comando.
- **Fase 2:** a página de agradecimentos, a capa «Sinal» e a sala da turma.
- **Fora:** o tema ESTILO exclusivo e convites distribuídos pelos beta
  testers. Os dois podem voltar a ser discutidos.

## 7. Riscos e perguntas ao dono

**Riscos:**
- **Revogar não é instantâneo:** um selo emitido vale até 7 dias. Encurtar a
  validade só para o tipo `Beta` é possível (o campo `valido_ate` já existe),
  ao custo de mais renovações.
- **Link encaminhado:** o padrão de uso único resolve. Nos convites de vários
  usos, o prazo é curto e há o «tirar todos do convite nº N».
- **Canal beta:** defeitos chegam primeiro a quem apoia o SEELE. A frase da
  preferência avisa, e não há volta de versão.
- **Fio 19:** a Prisma depende dele. Num servidor 18 ela vira Aurora, sem
  quebrar nada.
- **A administração na web é superfície de ataque.** Por isso: sessão
  elevada pelo desafio do serviço, conta admin dada só pela linha de comando,
  registro de cada ação e uma chave para desligar. A isenção nunca sai por
  ali.
- **Mudar o sentido de `titular_beta`** na rota interna: nas linhas antigas o
  valor é o mesmo (a isenção nasce em 1), então a frota implantada não sente.

**Para o dono decidir:**
1. Um convidado que assina o Premium vira «Premium · Beta tester» **sem** a
   isenção do uso justo (recomendado) ou ganha a isenção?
2. A administração no painel entra na 2.0.3 ou começa só pela linha de
   comando (recomendado: linha de comando primeiro, painel logo depois)?
3. O teto da turma: 100 está bom?
4. As quatro regalias recomendadas estão boas, ou alguma da fase 2 sobe?

## Maquetes

Todas em
`/private/tmp/claude-501/-Users-dev-alexandre-SEELE/ab598d75-e4a6-4974-96ca-795950a165ca/scratchpad/beta-testers/`:

| Arquivo | O que mostra |
|---|---|
| `1-selos.html` / `1-selos-1440.png` | os três selos lado a lado, a regra roseta + hexágono e o glifo que sai |
| `2-perfil.html` / `2-perfil-1440.png` | o cartão do perfil com o selo e a Prisma, a pílula Prisma em «Seu perfil» e o bloco Programa beta |
| `3-aceitar.html` / `3-aceitar-1440.png`, `3-aceitar-390.png` | a página do convite no painel, logada, e os estados sem sessão, aceito e inválido |
| `4-admin.html` / `4-admin-1440.png` | Administração › Convites beta: criar, o código mostrado uma vez, a lista de convites e a turma |
| `5-servidor.html` / `5-servidor-1440.png` | o carimbo da bancada no cartão do servidor, ao lado do lugar dos efeitos Premium |

## Decisões do dono (04/12)

1. Convidado que assina o Premium **não** ganha a isenção do uso justo (só o
   administrador dá `isento_uso_justo`).
2. A Administração de convites no painel entra **já na 2.0.3** (além da linha
   de comando).
3. Teto da turma menor: **padrão 30**, configurável pelo administrador
   (planos/config das contas), sem recompilar.
4. As 4 regalias aprovadas: selo próprio (`TipoDoSelo::Beta`, hexágono
   violeta), moldura Prisma, canal beta de atualização, carimbo da bancada no
   cartão do servidor (parado).

Tudo entra na próxima publicação (2.0.3): o fio 18 ainda não foi publicado,
então o que o desenho punha no fio 19 (`Efeito::Prisma`) pode entrar no 18,
só acrescentado.
