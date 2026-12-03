# 0071 — O convite que entra direto, de vários usos, por pessoa

Status: **aceito** · decidido pelo dono em 01/12/2026 (desenho
`docs/superpowers/specs/2026-12-01-entrar-e-convite-vip-design.md`, seção
«Convite VIP»)
Data: 2026-12-01
**Emenda** o [0030](0030-quem-bate-a-porta.md) no item «um convite conferido
não aprova ninguém»: aprova, quando quem o criou disse que pode. **E emenda** o
[0021](0021-admissao-em-um-dogma.md) no «convite de uso único»: o convite passa
a ter um número de usos, contado por pessoa, e um prazo que pode não existir.

## Contexto

Entrar num servidor com a portaria ligada sempre passava pelo porteiro, mesmo
quando quem hospeda já tinha convidado a pessoa: gerar o link, mandar, e depois
ainda aprovar a batida. O dono pediu, como no Discord, os dois: o **link geral**,
que passa pelo porteiro como hoje, e o **convite** com limite de usos que entra
sem porteiro — um «VIP access».

O 0030 recusou de propósito que um convite aprovasse alguém, com dois
argumentos: um link se encaminha, e aprovar pelo convite faria da camada mais
forte a mais fraca. Os dois continuam verdadeiros. O que muda é **quem decide**:
o convite não aprova por ser um convite; aprova porque quem hospeda, ao criá-lo,
disse «quem trouxer este entra». A decisão continua sendo de quem hospeda — só
foi tomada antes da batida, e para um número limitado de pessoas.

## Decisão

### Cada convite tem usos, prazo e tipo

- **Usos máximos**: 1, 3, 5, 10 ou outro número ≥ 1.
- **Prazo**: 1 dia, 7 dias, 30 dias ou sem prazo. O padrão é 7 dias.
- **Tipo**: «entra direto» (o VIP) ou «passa pelo porteiro». **O padrão da tela
  é entrar direto.** Quem cria escolhe convite por convite.

Moram em colunas novas de `convites` (migração 22): `usos_maximos`,
`usos_gastos`, `entra_direto`, `tem_prazo` e `revogado_em`. «Sem prazo» é
`tem_prazo = 0`, e não um `expira_em` nulo: a coluna da migração 2 é `NOT NULL`
e não sai sem `DROP TABLE`, que as migrações não têm.

### O uso é por pessoa

Um uso é uma **pessoa** (a impressão da chave), não uma conexão. A tabela
`convite_usos (token, impressao, apelido, usado_em)`, com a chave primária
`(token, impressao)`, guarda quem entrou com cada convite; quem já tem linha e
volta com o mesmo link não gasta outro uso. É o que deixa a pessoa recusar os
MODs, cair no meio do aperto ou voltar amanhã com o link de sempre sem gastar o
uso de um amigo.

A linha só é gravada com a chave **provada**: o gasto (`admissao::gastar`) roda
depois da assinatura. A conferência, antes da assinatura, recebe a impressão que
o `Hello` **diz** só para reconhecer quem já entrou; quem afirma uma chave
alheia passa dali e cai na assinatura.

**A corrida pelo último uso** continua decidida por um `UPDATE` condicionado,
como a do uso único era pelo `usado_em IS NULL`: `usos_gastos = usos_gastos + 1
WHERE usos_gastos < usos_maximos AND revogado_em IS NULL AND (prazo vale)`. Duas
pessoas no último uso passam as duas pela conferência; só uma vê linha alterada.

**Quem já é membro não gasta uso nenhum** (decisão do dono, 01/12/2026). Um link
VIP circula no grupo, e o membro que clica nele entra pela porta que já tinha,
sem comer o uso que era para gente nova. Membro é quem a portaria já admitiu,
quando ela está ligada, ou quem já tem conta, quando ela está desligada: com a
portaria ligada, uma conta de antes dela que nunca foi admitida continua usando
(e gastando) o convite como qualquer pessoa nova. O passe do membro é largado
depois da assinatura e antes da portaria (`session::ja_e_membro`); sem passe,
nada se gasta na portaria nem no fim do aperto. Guarda:
`tests/convite_vip.rs::quem_ja_e_membro_entra_sem_gastar_o_uso_de_outro_convite`.

### Entra direto

Com a portaria ligada, um convite que entra direto, válido e com uso sobrando,
**gasta o uso na portaria e grava a decisão `admitido` em nome do convite**
(`portaria::entrar_pelo_convite`), com o segredo `convite-direto` e a
observação dele. A pessoa entra sem esperar, e a decisão vale para as próximas
entradas, como qualquer admissão.

Gastar na portaria, e não só no fim do aperto (onde o convite comum é gasto,
depois dos MODs), é o que impede quem perde a corrida pelo último uso de sair
com uma admissão durável e sem uso nenhum. Quem cai depois disso volta sem
gastar outro: o uso é por pessoa.

Três coisas o VIP **não** faz:

- **não passa por cima do banimento**: a conta banida é recusada com `Banned`
  antes de o convite gastar um uso ou gravar uma admissão em nome dela;
- **não desfaz uma recusa**: quem hospeda já disse «não» a esta chave, e um
  link VIP encaminhado não muda isso. Para perguntar de novo há o revogar da
  portaria;
- **não muda nada com a portaria desligada**: aí qualquer segredo válido já
  entrava, e o convite é gasto no fim do aperto, como sempre.

Um convite «passa pelo porteiro» se comporta exatamente como o de antes.

### Quem hospeda vê e revoga

A tela da portaria lista, por convite: a observação, o tipo, os usos (gastos de
máximo), o prazo, **quem entrou com ele** (apelido e impressão curta) e o estado
(`valendo`, `revogado`, `vencido`, `esgotado`), com COPIAR LINK e **REVOGAR** no
que ainda vale. Revogar fecha o convite para todo mundo, inclusive para quem já
entrou e volta com o link; **não tira ninguém de dentro** e não desfaz admissão
nenhuma — para isso há expulsar, banir e o revogar da portaria. Revogar passa
pela caixa de confirmação, ao contrário de gerar: fecha a porta, mas não volta
atrás.

### O que não muda

- **O fio.** O token é o mesmo campo do link (`seele_proto::uri`, `convite`) e
  do `Hello`. Versões antigas do cliente entram com um convite VIP normalmente.
- **A recusa uniforme** para quem está de fora: convite gasto, vencido,
  revogado ou desconhecido são todos `CredentialRejected`. O motivo
  (`Recusa::ConviteRevogado` é novo) vai só para o log de quem hospeda.
- **Os convites que já existiam** migram como se comportavam: 1 uso, passa pelo
  porteiro, prazo original. Um já usado fica com o uso gasto, sem nome em
  `convite_usos` (não se sabe quem o gastou, e a migração não inventa).
- **`admissao::criar_convite`** continua criando o convite de antes (1 uso, 7
  dias, porteiro): é o do `seeled` e dos testes que já existiam. A tela cria
  por `criar_convite_com` e `TermosDoConvite`.

## O preço

**Um link VIP encaminhado deixa entrar quem o tiver, até acabarem os usos.** É
o argumento do 0030, e ele não deixou de valer: a diferença é que agora quem
hospeda escolhe pagá-lo, convite por convite, e tem como limitar e ver o
estrago. Por isso os usos, o prazo, a lista de quem entrou e o REVOGAR — e por
isso a nota do tipo, na tela, diz isso com estas palavras antes de o link sair.

O custo de reverter é baixo: desligar o tipo na tela deixa todo convite novo
passar pelo porteiro, e as colunas continuam servindo ao convite de vários usos.

## Onde está

- `crates/seele-server/src/persistence/schema.rs` — migração 22.
- `crates/seele-server/src/admissao.rs` — `TermosDoConvite`, `criar_convite_com`,
  `gastar` por pessoa, `listar_convites`, `revogar_convite`.
- `crates/seele-server/src/portaria.rs` — `Segredo::ConviteDireto`,
  `entrar_pelo_convite`.
- `crates/seele-server/src/session.rs` — `consultar_portaria` (o VIP e o
  banimento antes dele) e o gasto por pessoa no fim do aperto.
- `apps/seele-app/src/main.rs` — `criar_convite_do_server` (com `termos`),
  `convites_do_server`, `revogar_convite_do_server`.
- `apps/seele-app/ui/camada-portaria.js` e `FRASES_DO_CONVITE` em
  `apps/seele-app/ui/frases.js` — a tela.
- Provas: os testes de `admissao.rs` e `portaria.rs`,
  `crates/seele-server/tests/convite_vip.rs` (pelo aperto de mão real),
  `apps/seele-app/src/testes/o_convite_vip_na_tela.rs` e
  `apps/seele-app/bancada/convite-vip.cjs`.
