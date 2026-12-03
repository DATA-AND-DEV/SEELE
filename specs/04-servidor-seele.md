# 04 — Servidor (seeled)

> **Estado na 1.0** (conferido contra o código em 10/11/2026). Este documento é o desenho original; a seção de cargos já é a da 0.17.
>
> - **Continua valendo:** o servidor encaminha a voz sem decodificar; cargos e permissões como descritos abaixo (ADR 0064); SQLite com migrações embutidas; toda ação validada no servidor.
> - **Mudou:**
>   - **não existe arquivo TOML.** A seção «Configuração» abaixo nunca foi implementada. O `seeled` recebe o endereço e `--proprietario` pela linha de comando, e o caminho do banco por `SEELE_DB` (padrão `seele.db` na pasta atual). Senha, convite e teto de anexos são subcomandos que escrevem no banco: `seeled senha`, `seeled convite`, `seeled anexos` (`crates/seele-server/src/main.rs`, função `uso`);
>   - **não há endpoint de saúde nem métricas Prometheus.** Nada em `crates/seele-server` os implementa;
>   - **o desligamento gracioso existe, com outro motivo:** em `SIGTERM` e `SIGINT` o `seeled` manda `Disconnecting` com `ServerShuttingDown` (e não `ManutencaoProgramada`) a cada sessão, espera até 3 s e fecha (`main.rs`, `Daemon::encerrar_avisando` em `lib.rs`). No Windows só o Ctrl+C é ouvido;
>   - **há cópia e restauração:** `seeled backup <pasta>` e `seeled restore <pasta>` (`crates/seele-server/src/copia.rs`);
>   - **o transporte é o do `seele-enlace`:** onde o texto diz «datagram», leia-se mensagem do canal `voz` (ADR 0063). O servidor também encaminha a tela (`crates/seele-server/src/tela.rs`) e guarda anexos com teto (ADR 0027);
>   - o teto da sala é contado pela subida, e não só declarado (ADR 0038).
> - **Manda agora:** `crates/seele-server/src/main.rs` para a operação, o ADR 0064 para a autoridade e o `README.md` da raiz, seção «Operar o servidor».

## Identidade

O daemon se chama `seeled`. Uma instância é um **Server Central**. Internamente, três subsistemas nomeados — não é decoração: são fronteiras reais de módulo, e o estado de cada um aparece nas telas de diagnóstico do cliente.

| Subsistema | Responsabilidade |
|---|---|
| **PERMISSIONS** | Identidade, autenticação, sessões, cargos e permissões |
| **MEDIA** | Roteamento de mídia: assinaturas de VoiceRoom, encaminhamento de datagrams, controle de banda |
| **PERSISTENCE** | Estado persistente: VoiceRooms, Linhas, histórico, configuração, migrações |

Quando um subsistema está degradado, o cliente mostra isso explicitamente. "Os três concordam" é o estado nominal.

## Modelo de domínio

```
Server (a instância)
 ├─ VoiceRoom       — canal de voz     (id, nome, limite, senha?, papel mínimo)
 ├─ Linha      — canal de texto   (id, nome, papel mínimo de leitura/escrita)
 ├─ Pessoa     — conta de usuário (id, apelido, chave pública, cargos)
 └─ Cargo      — posição, o que concede e o que restringe
```

VoiceRooms e Linhas são independentes; uma sala de voz pode ter uma Linha associada, mas não é obrigatório.

## Cargos e permissões (desde a 0.17, ADR 0064)

O modelo mental é o do Discord, com as decisões SEELE que o ADR 0064 escreve ao lado de cada uma.

**Permissões**, enumeradas, sem sistema de expressão:
- do produto: ver salas de voz, entrar em sala de voz, falar, transmitir tela, ler canais, escrever em
  canais, enviar arquivos, remover mensagens de outros, mover pessoas, expulsar, banir, gerenciar salas e
  canais, gerenciar cargos, gerenciar servidor e **Administrador** (implica todas);
- de MOD: uma ação só é autorizável se o MOD a declarou no `mod.json` (API 7). A chave é `{mod_id, acao}`,
  e o servidor autoriza no despacho. Uma permissão desconhecida nunca concede.

**A regra:**
- **o proprietário** pode tudo;
- **o banido** não pode nada;
- **para o resto**, o efetivo é a soma do que o `@everyone` e os cargos da pessoa concedem, menos o que
  qualquer um deles restringe. A **restrição vence** qualquer concessão, inclusive a do Administrador.

**A hierarquia**, por posição (o `@everyone` é 0):
- gerenciar cargos só alcança cargos e pessoas abaixo do seu cargo mais alto, e só concede o que se tem;
- toda mudança passa pelo **guarda do ganho efetivo**: ninguém dá a ninguém, nem a si, o que não tem
  efetivamente;
- moderar só alcança quem está abaixo, e nunca o proprietário;
- os verbos de cargo levam a **revisão** do conjunto, e uma revisão velha é recusada.

**O proprietário** é a chave **declarada pela máquina que hospeda**:
- o app, ao hospedar;
- a sala pessoal, pela chave dela;
- o `seeled`, por `--proprietario <impressão>` na linha de comando (ele não lê arquivo de configuração;
  o `ServerConfig::proprietario` é o mesmo campo para quem sobe o servidor em processo).

Chegar primeiro, reconectar ou repetir um apelido nunca dá autoridade. Sem declaração, o servidor sobe sem
dono e registra o aviso acionável.

**Cargos semeados** (a migração 18 preserva o efeito exato dos quatro papéis de antes):
- **Comandante** (tudo, com o Administrador);
- **Operador** (moderação);
- **Pessoa** (uso normal, e o cargo de chegada);
- **Observador** (ouvir e ler, restringindo falar, escrever, enviar arquivos e transmitir tela);
- **@everyone**, vazio.

**Sem sobrescritas por canal na 0.17.** Fica o «cargo exigido» de leitura e escrita da Linha: a pessoa
tem de ter aquele cargo, e quem administra passa.

## A sala pessoal (a conversa pessoal, desde a 1.0)

**A conversa pessoal é a sala pessoal** (ADR 0068). Quem recebe uma ligação hospeda, no próprio app, um
`seele-server` em memória: uma sessão comum, com a campainha do ADR 0059 na frente.

- **Quem entra**: outro app, pelo código, e a página do navegador ou do celular, também pelo código, como
  convidada. A página não hospeda.
- **O grupo**: até 6 pessoas, contando quem hospeda (`TETO_DA_LIGACAO`). A terceira pessoa entra **ligando
  para o código de quem hospeda**, que atende com a conversa em curso. Quem liga com a ligação no teto lê
  `ServerFull`.
- **O fim**: quando quem hospeda sai, todos leem `ChamadaEncerrada`. A sala não passa para outra pessoa.
- **O que a sala diz ao ponto de encontro**: além do registro assinado, a impressão do certificado DTLS
  efêmero dela, no `ATENDE` (uma segunda linha do datagrama). É por ela que o navegador fecha o DTLS; quem
  autentica a sala continua sendo a apresentação `0x03` (`08-seguranca.md`).

O protocolo de controle não mudou para isto: o `Tocando` e as razões `ChamadaRecusada`, `NinguemAtendeu`,
`ChamadaEncerrada` e `ServerFull` são os de antes.

**Limites ditos**: a ligação não sobrevive a quem hospeda sair nem à troca de rede dele; quem hospeda não é
avisado de uma ligação recusada sem tocar (a ligação cheia, ou alguém bloqueado).

## Servidor cego (desde a 2.0, ADR 0076)

`seeled --cego` faz o servidor **nascer cego**: o texto, os anexos, a voz e a tela chegam cifrados com a chave do
grupo, que só os apps dos membros têm. O desenho inteiro, o modelo de ameaça e os formatos estão no
[ADR 0076](../docs/adr/0076-o-servidor-cego.md); a cripto está em `seele_proto::cego`, e o servidor só usa as funções
de forma dela. O que é do servidor:

- **Gravado no banco, sem volta.** A `config` ganha `cego`, `cego_grupo` (16 bytes sorteados ao nascer),
  `cego_epoca`, `cego_giro_pendente` e `cego_proximo_remetente`; a migração 24 cria `cego_envelopes (epoca, pessoa,
  selado)`, `cego_materiais (pessoa, material)` e `cego_convites (token, envelope)`. Um banco cego sobe cego sem a
  opção (e diz); `--cego` num banco com mensagens em claro é recusado com uma frase; `--cego --nuvem` também.
- **Do protocolo 16 em diante.** Um par que negociou menos é recusado no aperto de mão com `Incompatible`. O 16
  (a 2.0.0) entra e conversa como sempre; só não recebe a lista de quem tem a chave.
- **A lista de quem tem a chave (fio 17).** A migração 27 cria `cego_registros`. `CegoRegistrar` guarda, para cada
  envelope, o registro assinado por quem o selou, se quem manda é o `por`, as identidades são as guardadas, a
  assinatura e o material conferem e o `resumo` bate com o envelope (o primeiro vale). A lista (envelopes com os
  registros ao lado) vai inteira, em partes, logo depois do `CegoEstado` a cada par 17; as linhas mudadas vão a todos
  quando chegam envelopes ou registros, e quem registrou ouve um `CegoLista { resposta: true }`. O servidor não decide
  nada da lista: quem confere é cada app (ADR 0076, «A lista de quem tem a chave»).
- **O material de chave** do `Hello` (`material_e2ee`) é conferido contra a identidade e guardado; torto ou ausente,
  a pessoa entra sem material e não recebe chave (o registro diz).
- **Logo depois da `Session`**: `CegoEstado`, a `CegoLista` (só ao par 17), as `CegoChaves` da pessoa (em partes), o `CegoEnvelopeDoConvite` de
  quem entrou por um convite com a chave, e os pedidos: o `CegoGire { 1 }` ao dono enquanto não há época, o giro
  pendente a quem tem a época atual, e um `CegoFaltaChave` para cada membro sem alguma época. Quem chega sem chave
  dispara o `CegoFaltaChave` aos conectados que têm a época atual.
- **As épocas.** `CegoNovaEpoca` vale só para a época atual + 1, de quem foi chamado a girar (o dono na primeira),
  numa transação: dois giros ao mesmo tempo, o primeiro vale e o outro ouve `EpocaFora`. A época nova vai a cada
  destinatário em `CegoChaves`, e um `CegoEstado` novo vai a todos (é como quem ficou sem a chave sabe que a época
  subiu). `CegoEntregar` grava só épocas que quem entrega tem (ou as próprias, de quem entrou com a chave no
  convite), para membros, sem sobrescrever. Banir e expulsar marcam o giro e pedem a época seguinte, sem quem saiu; o expulso fica de fora das
  chaves novas enquanto o processo viver (o banido, pelo banco).
- **O que ele recusa.** Um corpo que não é `cego1:` (`MessageRefusal::ServidorCego`, nada gravado; na edição, com a
  chave zero) e um anexo sem o nome e o tipo neutros, sem corpo cego ou cujos primeiros bytes não são `SCA1`
  (`AttachmentRefusal::Malformed`, conferido antes de um byte ir ao disco).
- **O que ele não faz.** Não calcula menção (já era do app), não carrega metade de servidor de MOD que trata
  `MessageReceived`/`MessageEdited` (recusada no registro), e não gera prévia de anexo (nunca gerou: os ícones e as
  imagens de perfil são metadados públicos e continuam).
- **A mídia** passa como sempre: a voz é repassada byte a byte, e a tela também; o detector de quadro-chave do
  caminho RTP lê só o NAL em claro do começo do quadro. Os remetentes de mídia (`CegoPedirRemetente`) saem de um
  contador gravado no banco em blocos de 1024, e nunca se repetem, nem depois de um reinício.
- **Convites.** `CegoCriarConvite` (exige `AdministerServer`) guarda o envelope do convite junto ao token.
  `seeled convite --dono [obs]` cria o convite do dono (uso único, entra direto, não vence): gasto num servidor sem
  dono, declara dono quem o gastou (o `--proprietario` continua acima). `--endereco <host[:porta]>` escolhe o
  endereço que vai no link.

## Concorrência

- Uma task `tokio` por conexão, tratando o stream de controle.
- Uma task por **VoiceRoom**, dona do estado daquele VoiceRoom. Entrada e saída por `mpsc`. Isso elimina lock global e torna o roteamento de mídia trivialmente paralelo.
- Datagrams de mídia entram na task da sala de voz, que replica para os assinantes. Zero cópia sempre que possível (`Bytes`).

## Encaminhamento de mídia (MEDIA)

1. Recebe datagram de um `ssrc` conhecido.
2. Valida que o remetente está na sala de voz e tem permissão de falar. **Validar sempre** — não confiar no cliente.
3. Encaminha o payload íntegro a todos os outros assinantes da sala de voz.
4. Nunca decodifica o Opus.

Controle de fluxo: limite por remetente de quadros por segundo (um cliente honesto envia 50/s). Acima disso, descarta e registra. Protege contra cliente malicioso saturando a sala de voz.

**[EM ABERTO]** Política acima de 20 falantes simultâneos: encaminhar apenas os N mais ativos, medidos por energia reportada? Requer que o cliente reporte energia, o que é confiável apenas parcialmente.

## Persistência (PERSISTENCE)

SQLite, arquivo único, WAL ligado. Tabelas: `pessoas`, `papeis` (os cargos, com `position`), `pessoas_papeis`, `voice_rooms`, `linhas`, `mensagens`, `banimentos`, `config` (o `proprietario` declarado e, num servidor cego, o estado cego), `mod_permissoes`, `cego_envelopes`, `cego_materiais`, `cego_convites`, `revisao_dos_cargos`, `schema_version`.

- Migrações embutidas no binário, aplicadas no boot, versionadas e irreversíveis.
- Histórico de mensagens com retenção configurável (padrão: ilimitado).
- Índice em `(linha_id, criado_em)` para paginação por cursor.
- Escritas de mensagem em lote com `flush` por tempo (~200 ms) para não fazer fsync por mensagem.

## Configuração

Arquivo TOML único, mais variáveis de ambiente para segredos. Exemplo de forma esperada:

```toml
[server]
nome = "Casa"
descricao = "..."
max_pessoas = 50

[rede]
escuta = "0.0.0.0:8383"
certificado = "auto"          # auto | caminho para PEM

[audio]
bitrate_maximo = 48000
quadros_por_segundo_max = 60

[persistencia]
caminho = "/var/lib/seeled/seele.db"
retencao_dias = 0             # 0 = ilimitado
```

Recarga a quente de configuração: **[EM ABERTO]**. Provavelmente não em v1 — reiniciar é aceitável.

## Operação

- Log estruturado com `tracing`, saída JSON opcional.
- Endpoint de saúde: **[EM ABERTO]** — HTTP separado ou comando no protocolo de controle? Um HTTP mínimo facilita monitoramento externo.
- Métricas em formato Prometheus: pessoas conectados, voice_rooms ativos, datagrams/s, taxa de descarte, uso de banda.
- Desligamento gracioso: avisar clientes com motivo `ManutencaoProgramada`, dar 3 s, encerrar.

## Critérios de aceite

- Suporta 50 sessões e 5 VoiceRooms ativos em 1 vCPU / 512 MB.
- Reinício não perde mensagem confirmada ao cliente.
- Cliente malicioso não consegue: falar em VoiceRoom sem permissão, ler Linha sem permissão, saturar CPU com datagrams, ou forjar `ssrc` de outro pessoa.
