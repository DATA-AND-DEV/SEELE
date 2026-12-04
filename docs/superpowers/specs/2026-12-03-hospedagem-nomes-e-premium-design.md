# Hospedagem, nomes e Premium: o desenho

**Data:** 03/12/2026 · **Situação:** aprovado pelo dono na conversa de 03/12
(«C», «A», «B», «pode seguir… confio em você»). Atualiza o
[2026-12-02-negocio-e-premium.md](2026-12-02-negocio-e-premium.md) onde os dois
divergem. Itens marcados **(escolha do coordenador)** são do coordenador e o dono
pode corrigir.

## Por quê

O dono, que criou o SEELE, achou confusa a mistura entre Cloudflare, VPS
própria, VPS do SEELE e Premium. Este desenho separa os quatro jeitos de usar o
SEELE e constrói **de verdade, mas desligado**, tudo o que é Premium e tudo o
que é pago. Isso porque ainda não há meio de pagamento nem preço. Quando o dono
decidir os dois, liga-se a chave e preenchem-se os números. Não se reescreve
nada.

## Os quatro jeitos, separados

| Jeito | Para quem | Onde roda o servidor | Como a conexão fica garantida | Custo |
|---|---|---|---|---|
| **1. PC próprio** | todos | no computador de quem hospeda, com o app aberto | direto; se não abrir, o retransmissor TURN da **conta Cloudflare grátis da própria pessoa** (já existe) ou a ponte de um amigo | grátis |
| **2. VPS própria** | todos | numa VPS que a pessoa aluga (Vultr, Hetzner…), servidor cego | IP público: a conexão é garantida | grátis do lado do SEELE |
| **3. VPS do SEELE (Premium)** | quem tem Premium, ou um servidor bancado por membros | numa VPS da **frota do SEELE**, servidor cego, escolhida pelo controlador | IP público e frota nossa | pago (desligado) |
| **4. Nuvem SFU da Cloudflare** | quem quiser testar | conta Cloudflare do dono do servidor | — | opcional, fora do Premium |

Com uma VPS (jeitos 2 e 3), o servidor cego já faz o papel de SFU: cada pessoa
manda a voz e a tela uma vez, e ele repassa a todos. A SFU da Cloudflare só
ajuda quem hospeda em casa com pouca banda de subida. Por isso fica como ajuda
opcional e não aparece no Premium.

## Decisões do dono (03/12)

1. **O link gerado pelo SEELE é grátis para todos**, inclusive para a VPS
   própria. Ele é o convite curto `seele://CÓDIGO` do ADR 0069.
2. **O nome personalizado** (`seele://serginho`) é **opcional**:
   - quem não é Premium paga por ele à parte;
   - o Premium já inclui nomes, para 1 ou 2 servidores.
3. **O Premium é de quem? Opção C.** A **pessoa** assina e ganha a cota pessoal:
   - servidores na VPS do SEELE;
   - nomes incluídos;
   - chamadas pessoais passando pela VPS do SEELE quando a conexão direta não abre;
   - o **plano família**, um grupo de pessoas que divide uma assinatura.

   Um **servidor** na VPS do SEELE é bancado pela assinatura de um membro **ou**
   pela soma das contribuições de vários (o «junta para pagar» de 02/12). Se
   quem paga sai, o servidor continua enquanto houver contribuição. Se ninguém
   paga, ele dorme depois de uma carência. Como é cego, o grupo pode levá-lo
   para o PC de um membro sem perder nada.
4. **A gestão pelo site vale só para os servidores na VPS do SEELE (opção A).**
   No site, a pessoa personaliza o servidor e instala mods sem abrir o app,
   além de ver a assinatura, a família e os nomes.
5. **Estrutura e motor real, desligados (opção B).** O painel, os planos, a
   família, os nomes, o controlador da frota e o retransmissor Premium existem
   e funcionam por trás de uma chave desligada. O pagamento fica numa «tomada»
   ainda vazia.
6. **A VPS própria ganha um instalador simples e um passo a passo de verdade**
   no site: alugar, entrar, rodar um comando, pegar o convite de dono e entrar
   pelo app. O instalador sai de um endereço curto, sem a pessoa precisar ir
   ao GitHub.

## Decisões do dono (04/12)

1. **A Família tem 1 servidor só** na VPS do SEELE (10 GiB de anexos), por
   R$ 50, com 6 pessoas e 3 nomes.
2. **Uso justo de tráfego** para os servidores na VPS do SEELE: 300 GB por
   mês por servidor em qualidade máxima. Passou disso, a transmissão de tela
   daquele servidor desce para 720p a 30 até virar o mês. Nada é cortado; voz
   e texto seguem normais. O número vem do `planos.toml`, por plano
   (`trafego_por_servidor_bytes`). Ver «O uso justo de tráfego», no pedaço C.
3. **«Beta tester»:** uma conta Premium **sem** esse limite de tráfego. É uma
   marca dada pelo administrador (`seele-contas conceder --email … --beta`,
   `revogar --beta`; `listar` mostra), sem rota pública. A conta do dono é
   beta tester.

## Os pedaços e os contratos

### A. VPS própria: instalador curto e passo a passo

- **O endereço do instalador:** `curl -fsSL https://get.seele.sh/vps | sudo sh`.
  - Ele instala o servidor cego (o mesmo `install.sh --servidor --cego` de
    hoje, com essas opções já postas) e imprime o convite de dono.
  - O site serve o script com `Content-Type: text/plain`.
  - O conteúdo é o `install.sh` do repositório SEELE, copiado para o site por
    um script de sincronia. Uma conferência no build do site falha se a cópia
    divergir da tag publicada **(escolha do coordenador)**.
  - Opções continuam passáveis: `| sudo sh -s -- --porta 8383`.
- **A página `get.seele.sh/vps`** (o site já tem uma página da VPS; ela vira o
  passo a passo):
  1. o que é uma VPS e quanto custa (exemplo: Vultr São Paulo, a partir de
     US$ 5, sem afiliado);
  2. alugar (Ubuntu 24.04 ou Debian 12, 1 GB de RAM basta para um grupo);
  3. entrar por SSH, com comandos para Windows (PowerShell), macOS e Linux;
  4. rodar o comando;
  5. copiar o convite de dono que ele imprime;
  6. no app: **+ › Adicionar um servidor**, colar e entrar como dono;
  7. abrir a porta no painel do provedor, se ele tiver firewall;
  8. atualizar (rodar o mesmo comando de novo) e desinstalar.
  - Cada passo tem o que se espera ver.
  - A página termina com o «nome personalizado (em breve)».
- **A mesma explicação no docs.seele.sh** (`site-docs/`), com mais detalhe
  técnico: portas, systemd, onde ficam os dados, cópia de segurança.

### B. A plataforma no serviço de contas (`crates/seele-contas`)

O serviço de contas já guarda a conta (chave pública da identidade, e-mail,
cofre que ele não abre). Ele ganha a parte de **direitos**, sem nunca guardar
conteúdo de servidor.

**A chave geral.** `Config.premium_ligado: bool`, padrão `false` (flag
`--premium-ligado`). Com ela desligada:

- as rotas de leitura funcionam (o painel mostra a estrutura);
- toda rota que **contrata, compra ou cria** responde `403 premium_em_breve`;
- a única exceção é a **concessão manual pelo administrador**, abaixo.

**Os números configuráveis** ficam em `planos.toml`, lido na subida (caminho em
`--planos`), e não no código. Por plano:

- `id`, `nome`, `preco_centavos` e `moeda`, vazios enquanto não houver preço;
- `servidores_na_vps` (cota);
- `nomes_incluidos`;
- `pessoas_na_familia`, que só vale para o plano família;
- `chamadas_pela_vps: bool`;
- `anexos_por_servidor_bytes`: o teto de anexos de cada servidor na VPS do
  SEELE (ADR 0027), que a frota grava no servidor e conta na admissão por
  disco (pedaço C);
- também os de fora dos planos: `nome_avulso_preco_centavos` e
  `carencia_dias`.

O repositório traz um `planos.exemplo.toml` com **os números do dono (03/12)**:

| Plano | Preço | Servidores na VPS | Nomes | Pessoas | Anexos por servidor |
|---|---|---|---|---|---|
| Premium | R$ 30/mês (`preco_centavos = 3000`, `BRL`) | 2 | 2 | 1 | 5 GiB |
| Família | R$ 50/mês (`preco_centavos = 5000`, `BRL`) | 1 (dono, 04/12) | 3 | 6 | 10 GiB |

- **5 GiB, e não 5 × 10⁹ bytes** (escolha da frente da frota): o dono disse
  «5 GB», e o `seeled anexos 5G` do ADR 0027 conta em binário. O número no
  arquivo é o de bytes do `5G` (5 368 709 120), para o servidor mostrar
  «5 GiB» e não um número quebrado.
- Ter preço no arquivo **não cobra nada**: sem `--premium-ligado`, contratar
  responde `403 premium_em_breve`; ligado sem provedor, `503
  cobranca_indisponivel`. Os preços só aparecem no painel.
- O servidor único da Família (decisão do dono, 04/12; a proposta de 03/12
  era 2, e antes 4) fecha a conta do disco com folga (ver «A conta do disco»,
  no pedaço C): uma assinatura reserva 11,5 GiB, metade dos 23 dos 2
  servidores.
- Os dois planos têm `trafego_por_servidor_bytes = 300000000000` (300 GB,
  decimal, como a banda se conta): o uso justo de tráfego (pedaço C).

**A tomada do pagamento.** Trait `Cobranca` em `seele-contas`:

```rust
pub trait Cobranca: Send + Sync {
    fn iniciar_assinatura(&self, conta: &ChaveDaConta, plano: &str) -> Result<UrlDePagamento, ErroDeCobranca>;
    fn iniciar_compra_de_nome(&self, conta: &ChaveDaConta, nome: &str) -> Result<UrlDePagamento, ErroDeCobranca>;
    fn cancelar(&self, assinatura: &IdDaAssinatura) -> Result<(), ErroDeCobranca>;
    /// Uma notificação assinada do provedor (webhook), já com a assinatura conferida.
    fn interpretar_aviso(&self, corpo: &[u8], cabecalhos: &[(String, String)]) -> Result<AvisoDeCobranca, ErroDeCobranca>;
}
```

- A única implementação é `SemCobranca`, que responde
  `ErroDeCobranca::Indisponivel` a tudo.
- Um provedor de verdade (Stripe, Pix…) entra depois como mais uma
  implementação.
- O estado da assinatura muda **só** por `AvisoDeCobranca` ou pela concessão
  do administrador.

**As tabelas novas** (migração do banco do serviço de contas):

- `assinaturas`: conta, plano, estado (`ativa`, `em_carencia`, `encerrada`),
  origem (`cobranca` ou `concessao`), desde e até.
- `familias` e `familia_membros`:
  - quem assina é o titular;
  - o titular convida pelo código de pessoa (`@XXXX-…`) ou pelo e-mail da conta;
  - o membro aceita entrando no painel;
  - o teto é `pessoas_na_familia`.
- `nomes`:
  - `nome`, em minúsculas, com 3 a 32 caracteres `[a-z0-9-]`, sem começar ou
    terminar em hífen;
  - `conta` dona;
  - `codigo_do_servidor` apontado, os 20 símbolos do ADR 0069;
  - `origem` (`incluido`, `avulso` ou `concessao`);
  - `estado` (`ativo`, `guardado` ou `liberado`);
  - `guardado_ate`;
  - há uma lista de nomes reservados (`seele`, `admin`, `suporte`,
    `localhost`, `www`, `api`, `get`, `docs`, `mods`, palavrões óbvios).
- `servidores_na_vps`, preenchida pela frota (pedaço C):
  - `id`, `conta_titular`, `codigo_do_servidor` e `host_da_frota`;
  - `estado` (`criando`, `no_ar`, `dormindo` ou `apagado`);
  - `bancado_por`: a assinatura ou a lista de contribuições;
  - `aparencia_pendente`, para a gestão pelo site (pedaço E).
- `contribuicoes`: servidor, conta, valor, período. É só a estrutura, porque
  ainda não há cobrança.

**As regras dos nomes:**

- um nome aponta para um servidor;
- quem tem a conta dona troca o apontamento;
- se a assinatura ou o avulso acaba, o nome fica `guardado` por
  `carencia_dias` e depois é `liberado`.

**A credencial Premium.** O serviço assina com Ed25519, usando uma chave própria
do serviço que fica num arquivo da VPS e nunca vai ao repositório. A forma e a
conferência moram em `crates/seele-proto/src/credencial_premium.rs`, um lugar
só, usado pelo serviço, pela frota, pelo repasse e pelo app:

```text
CredencialPremium {
    versao: 1,
    conta: [u8; 32],          // chave pública da identidade
    direitos: Direitos { servidores_na_vps: u8, chamadas_pela_vps: bool, nomes: u8 },
    emitida_em: u64, vale_ate: u64,   // segundos UNIX; validade curta: 1 hora
}
// codificação: postcard; assinatura Ed25519 sobre b"seele/credencial-premium/v1" || bytes
// transporte: base64url(bytes) "." base64url(assinatura)
```

A chave pública do serviço é publicada no `planos.toml`, e quem confere a
recebe por configuração. O app embute a do serviço oficial.

**As rotas novas** são todas autenticadas pela sessão da conta que já existe,
salvo onde se diz o contrário:

- `GET /v1/plano`: o plano atual, os direitos, a família e os números do
  `planos.toml` que o painel mostra. Responde `premium_ligado: false` enquanto
  a chave estiver desligada.
- `POST /v1/assinatura`, com `{plano}`: `403 premium_em_breve` se desligada;
  ligada, chama `Cobranca::iniciar_assinatura`.
- `DELETE /v1/assinatura`: cancelar; passa a carência.
- `GET /v1/familia`, `POST /v1/familia/convites`, `POST /v1/familia/aceitar` e
  `DELETE /v1/familia/membros/{conta}`.
- `GET /v1/nomes`: os nomes da conta.
- `GET /v1/nomes/disponivel/{nome}`: sem sessão, com limite de taxa.
- `POST /v1/nomes`, com `{nome, codigo}`: reservar; respeita a chave e a cota
  incluída.
- `PUT /v1/nomes/{nome}`, com `{codigo}`: apontar para outro servidor.
- `DELETE /v1/nomes/{nome}`.
- `GET /v1/resolver/{nome}`: **sem sessão** e público, com limite de taxa e
  cache curto. Responde `{nome, codigo, assinatura}`, onde a assinatura é a
  do serviço sobre `b"seele/nome/v1" || nome || codigo`. Responde 404 se o
  nome não está `ativo`.
- `POST /v1/credencial`: emite a `CredencialPremium` da conta. Responde 403
  se a conta não tem direito.
- `POST /v1/aviso-de-cobranca`: o webhook. Com `SemCobranca`, responde 404.
- `GET /v1/servidores-na-vps` e `POST /v1/servidores-na-vps/{id}/aparencia`:
  pedaço E.
- O CORS das rotas novas segue as origens que já existem (`--origem`, que
  inclui `https://get.seele.sh`).

**A concessão manual pelo administrador.** Subcomando local
`seele-contas conceder`, rodado na VPS pelo dono, sem rota HTTP:

- `seele-contas conceder --email X --plano premium --dias 30` dá uma
  assinatura;
- `seele-contas conceder --email X --nome serginho --codigo XXXXX-…` dá um
  nome;
- também `revogar` e `listar`.

Assim o dono testa tudo de verdade, com a chave geral desligada para o público.

**Fechado na implementação (03/12, frente B, com o coordenador, a frota, o
painel e o app).** O contrato completo, rota por rota e com os códigos de erro,
está em `docs/implantar-contas.md` («A plataforma» e «O contrato da
plataforma»). O que ele acrescenta a este desenho:

- **O nome assinado:** `seele/nome/v1` ‖ nome em minúsculas ‖ código em **20
  símbolos maiúsculos, sem hífen** (`nome_do_servidor::mensagem_assinada`). O
  código tem tamanho fixo e vai no fim, então a mensagem se lê de um jeito só.
  Nos JSON, o código sai sempre na forma de exibição
  (`XXXXX-XXXXX-XXXXX-XXXXX`).
- **A forma do nome** é `NomeDoServidor::ler`, no `seele-proto`, ao lado da
  credencial: além das regras acima, recusa o que o convite curto
  `seele://CÓDIGO` leria como código (chama o próprio
  `uri::convite_curto_do_texto`), e lê maiúsculas como minúsculas.
- **A credencial:** vale uma hora; quem confere aceita uma emissão até 2
  minutos no futuro (relógio torto) e recusa uma que diga valer mais de uma
  hora. A pública do serviço vai no `planos.toml` em base64url sem `=` (43
  caracteres). `POST /v1/credencial` → `{credencial, vale_ate}`, 403
  `sem_direito`; é emitida também com a chave geral desligada.
- **Gerir o que existe vale com a chave desligada:** apontar ou largar um nome,
  sair da família, pedir a credencial. Só o que contrata, compra ou cria dá
  `403 premium_em_breve` (`POST /v1/assinatura`, `POST /v1/nomes`,
  `POST /v1/familia/convites` e `/aceitar`).
- **Os direitos de um membro de família** são só as chamadas pela VPS; a cota
  de servidores e de nomes do plano fica com o titular **(escolha do
  coordenador)**. O teto `pessoas_na_familia` conta o titular.
- **Cancelar** (`DELETE /v1/assinatura`) pede ao provedor e responde 202; a
  carência começa quando o aviso dele chega. Assim o estado continua mudando
  só por aviso ou concessão. Uma concessão só o administrador revoga.
- **As tabelas** ganharam `assinaturas.carencia_ate` e `nomes.vale_ate` (o fim
  de um nome avulso ou concedido com prazo). Um nome `liberado` pode ser
  reservado de novo.
- **A chave do serviço** é recusada se outros usuários da máquina a leem; se o
  `planos.toml` publica outra pública, o serviço não sobe. Ela entra no backup
  cifrado com o banco.
- **A rota interna da frota** (aprovada pelo coordenador):
  `PUT /interno/v1/servidores-na-vps/{id}` (32 hex) com `{conta_titular: hex64,
  codigo_do_servidor|null, host_da_frota, estado, bancado_por:
  {assinatura_de: hex64}|{contribuicoes: true}}` → 204, idempotente; e
  `GET /interno/v1/servidores-na-vps` → `{servidores:[{id, conta_titular,
  estado, bancado, sem_bancar_desde, aparencia_pendente?}]}`. Autenticada pelos
  cabeçalhos `Seele-Frota-Carimbo` (±300 s) e `Seele-Frota-Assinatura`
  (Ed25519 da frota, `--chave-da-frota <hex64>`, sobre
  `seele/frota/interno/v1\n` ‖ MÉTODO ‖ `\n` ‖ caminho ‖ `\n` ‖ carimbo ‖
  `\n` ‖ SHA-256 cru do corpo). Sem a chave, 404.
- **O aviso de que um servidor dormiu:** ao receber `estado = dormindo`, o
  serviço manda ao titular o 6º e-mail («Seu servidor no SEELE está
  dormindo»), com a data em que ele vira apagado (agora + `carencia_dias`).
- **Os JSON que o painel lê** são os do contrato em `docs/implantar-contas.md`;
  `GET /v1/plano` traz `premium_ligado` no topo e, em `atual`, também
  `carencia_ate`, `origem` e `pela_familia`.

### C. A frota do SEELE (crate novo `crates/seele-frota`)

Um processo controlador, que roda na VPS do SEELE ao lado do serviço de contas.

- **Hosts:**
  - cada host é uma VPS da Vultr, que roda **vários servidores cegos**
    (`seeled --cego`), cada um com sua porta e sua pasta de dados;
  - um agente pequeno no host (`seele-frota-agente`, o mesmo crate com outro
    binário) recebe ordens do controlador por HTTPS com autenticação mútua por
    chave Ed25519;
  - as ordens são: criar servidor, parar, dormir, acordar, apagar, aplicar
    aparência e instalar mod;
  - o agente informa a carga: servidores, banda do mês, CPU.
- **Onde cada servidor nasce:** a escolha é por menor carga entre os hosts com
  folga, com teto de servidores por host e de banda por mês, configurável,
  e **pelo disco**: o agente informa o disco do host (total, livre e o que as
  pastas dos servidores ocupam) e o controlador só põe um servidor num host
  se couber o **pior caso** dele (ver «A conta do disco», abaixo).
- **O teto de anexos de cada servidor** vem do plano
  (`anexos_por_servidor_bytes` no `planos.toml`, que o controlador lê com
  `--planos`): o agente o grava com `seeled anexos <bytes>` antes da primeira
  subida, o mesmo subcomando de quem hospeda numa VPS própria. A credencial
  não diz o plano; o controlador o acha pelos direitos, que as contas montam
  exatamente com os números do plano, e não sobe se dois planos com servidor
  tiverem os mesmos direitos e tetos diferentes.
  - Sem folga, o controlador **pede um host novo** à API da Vultr:
    `POST /v2/instances`, região `sao` por padrão, plano configurável
    (padrão `vhp-1c-2gb`: High Performance, 1 vCPU, 2 GB, 50 GB NVMe), com
    cloud-init que instala o agente. No máximo de hosts, o servidor espera na
    fila. Um servidor que não cabe nem num host vazio não faz pedir host.
  - Um host vazio por mais de N dias é devolvido.
- **O token da Vultr** vem de um arquivo de ambiente da VPS (`chmod 600`) e
  **nunca** vai ao repositório, a registro ou a saída.
  - Os testes usam um servidor falso da API da Vultr.
  - Nada no CI chama a API de verdade.
- **A chave geral.** `--frota-ligada`, padrão desligada. Desligada, o
  controlador sobe, responde ao estado e recusa criar.
  - Ligada, cria servidores só para quem tem `CredencialPremium` válida com
    cota, ou para um servidor com contribuições ativas.
  - Ele grava em `servidores_na_vps` pelo serviço de contas, com uma rota
    interna autenticada por chave.
- **O dono do servidor** criado na VPS é a identidade de quem pediu, com o
  mesmo convite de dono de hoje. O controlador entrega esse convite **só** a
  quem pediu, pela resposta autenticada. O SEELE não guarda a chave do grupo:
  o servidor é cego.
#### A conta do disco (03/12, frente da frota)

**O pior caso de um servidor** é o teto de anexos do plano mais uma reserva de
**1,5 GiB** para o banco, os perfis e os mods (`--reserva-por-servidor`):

| | Anexos | Reserva | Pior caso por servidor | Por assinatura |
|---|---|---|---|---|
| Premium (2 servidores) | 5 GiB | 1,5 GiB | 6,5 GiB | 13 GiB |
| Família (1 servidor, 04/12) | 10 GiB | 1,5 GiB | 11,5 GiB | 11,5 GiB |

- **Os anexos não passam do teto, por construção.** O servidor cego usa o
  mesmo caminho do ADR 0027 (`Store::reserve` em
  `crates/seele-server/src/transfer.rs`): o mais velho sai antes de o novo
  entrar, um arquivo sozinho não passa de 1/16 do teto, e o fluxo não grava
  além do tamanho declarado.
- **Os mods não têm teto total.** O ADR 0048 decidiu assim: só há teto por
  envio (100 MiB por imagem, 64 MiB por `.mrpack`) e 4 MiB por arquivo no
  caminho antigo. A reserva de 1,5 GiB é estimativa, não limite. A admissão
  usa o disco medido, então um servidor que passa da reserva aperta a conta
  do host dele. Mesmo assim, nada impede esse servidor de crescer. Dar teto
  aos mods é decisão do dono e não foi inventada aqui.

**Quanto cabe num host `vhp-1c-2gb` (50 GB NVMe)**, contando por baixo
(50 × 10⁹ bytes = 46,6 GiB):

| | GiB |
|---|---|
| Disco | 46,6 |
| − metadados do ext4 (~1,5%) e os 5% guardados para o root | ≈ 43,5 utilizáveis pelo usuário `seele` |
| − sistema: Debian 12, pacotes, `seeled`, agente (~2 GiB) e o registro do systemd, limitado a 500 MiB pelo cloud-init (sem o limite, até 4 GiB) | ≈ 41 livres num host vazio |
| − folga (`--folga-do-disco`): atualizações, registro, uma cópia de segurança em andamento | 8 |
| **= o que se pode prometer a servidores** | **≈ 33** |

- **Só Premium:** 5 servidores (5 × 6,5 = 32,5 GiB), ou seja, 2 assinaturas
  inteiras e um servidor de uma terceira (2,5 assinaturas por host).
- **Só Família:** 2 servidores (23 GiB): 2 assinaturas, e sobram 10 GiB,
  onde cabe 1 servidor Premium. (Com 2 servidores por Família, como se
  propôs em 03/12, era 1 assinatura por host.)
- **O número provisório de 20 servidores por host não fica de pé:** 20 ×
  6,5 = 130 GiB, quatro vezes o disco. O teto de 20 continua no código como
  teto de portas e CPU, mas num host de 50 GB o disco limita antes, em cerca
  de 5. O controlador já admite pelo disco, então nada sobrevende. O que
  muda é o custo por servidor.

**O custo por assinatura no pior caso**, com o host a ~US$ 12/mês (preço de
terceiros para o `vhp-1c-2gb`; confira em vultr.com/pricing, e São Paulo pode
ser diferente) e, como hipótese, **R$ 5,50 por dólar** (o dono troca pelo
câmbio do dia):

| | Pelo disco que usa (host bem dividido) | Host sem misturar planos | Receita | Sobra no pior caso, antes de taxa de pagamento e imposto |
|---|---|---|---|---|
| Premium | 13/33 × US$ 12 = **US$ 4,73** (≈ R$ 26) | US$ 12 ÷ 2 = US$ 6,00 (≈ R$ 33) | R$ 30 (≈ US$ 5,45) | ≈ R$ 4 bem dividido; **negativa** sem misturar |
| Família (1 servidor, 04/12) | 11,5/33 × US$ 12 = **US$ 4,18** (≈ R$ 23) | US$ 12 ÷ 2 = US$ 6,00 (≈ R$ 33) | R$ 50 (≈ US$ 9,09) | ≈ R$ 27 bem dividido; ≈ R$ 17 sem misturar |

**No pior caso, a conta do Premium fecha por pouco, e só com os hosts bem
divididos; a da Família, com 1 servidor (04/12), fecha com folga.**
Fica fora dela o controlador, a banda além da franquia, o retransmissor das
chamadas e a taxa do meio de pagamento, que sozinha pode comer o que sobra. O
pior caso é raro (um grupo precisa encher 5 ou 10 GiB de anexos), mas a
admissão o reserva inteiro, então o custo de hosts é o da tabela. **Propostas,
com custo, para o dono decidir** (nenhuma foi feita):

1. **Ficar como está** (menos servidores por host, o que o código já faz): cerca
   de 5 Premium por host, ~US$ 2,40 por servidor Premium e ~US$ 4,18 por
   servidor Família (proporcional). Não custa código. A margem é a da tabela.
2. **Um plano com disco maior:** por exemplo o `vhp-2c-4gb` (100 GB, ~US$ 24,
   não conferido). Ele dá ≈ 87 GiB utilizáveis, ≈ 76 depois do sistema e da
   folga, e 11 servidores Premium: ~US$ 2,18 por servidor. Na Vultr o disco
   sobe quase junto com o preço, então ganha-se pouco: só o sistema e a
   folga pesam menos. Muda uma opção (`--plano`), sem código.
3. **Block storage para os anexos:** um volume por host, com os dados dos
   servidores nele. NVMe a US$ 0,10/GB/mês; HDD entre US$ 0,025 e 0,04/GB/mês
   (fontes divergem, e é preciso conferir se São Paulo tem). Para 20
   servidores Premium (130 GiB, ≈ 140 GB): NVMe US$ 14 + host US$ 12 = US$ 26,
   **~US$ 1,30 por servidor (US$ 2,60 por assinatura)**; HDD ≈ US$ 3,50–5,60 +
   US$ 12, **~US$ 0,80 por servidor**. É o que mais barateia. Custa código: o
   controlador criaria e prenderia o volume pela API, e o cloud-init o
   formataria e montaria. Também é preciso medir se 1 vCPU e 2 GB aguentam 20
   servidores cegos.
4. **Sobrevender** (admitir pelo uso real e não pelo pior caso). É o mais
   barato e o mais arriscado: um mês em que vários grupos enchem os anexos
   enche o host. Não recomendado, e contra o pedido de admitir pelo pior
   caso.

#### O uso justo de tráfego (04/12, decisão do dono)

**A regra.** Cada servidor na VPS do SEELE tem uma franquia de tráfego por mês
(UTC), por plano (`trafego_por_servidor_bytes`, 300 GB nos dois), entrada e
saída somadas, como a banda do host. Passou dela, a **transmissão de tela**
daquele servidor desce para **720p a 30** (`degraus::TETO_DO_USO_JUSTO`) até o
mês virar. Nada é cortado: voz, texto, anexos e câmera seguem iguais. O
titular **beta tester** (marca do administrador, no serviço de contas) nunca
tem o teto.

**Quem mede.** O agente do host, por servidor, pela contabilidade de IP do
systemd: a unidade-modelo `seele-cego@.service` tem `IPAccounting=yes`, e o
agente lê `IPIngressBytes` e `IPEgressBytes` de cada unidade
(`systemctl show`). É o kernel contando (BPF no cgroup da unidade), sem regra
de firewall por porta e sem confiar no próprio `seeled`. O contador volta a
zero quando a unidade reinicia; o agente guarda o acumulado do mês por
servidor (o mesmo `ContadorDoMes` da banda do host) e o informa em
`GET /v1/servidores` (`trafego_do_mes`).

**Quem decide.** O controlador, a cada passo: para cada servidor no ar, a
franquia do plano do titular (achado pelos direitos, como o teto de anexos),
o tráfego do mês que o agente informou e a marca beta do titular, que a rota
interna das contas devolve (`titular_beta` em
`GET /interno/v1/servidores-na-vps`). Passou da franquia e o titular não é
beta: ordem `TetoDaTela` com 720p30. Senão, e o servidor estava com teto
(virou o mês, o titular virou beta, a franquia subiu): ordem `TetoDaTela`
livre. Sem resposta das contas, o controlador não mexe em nada naquele passo.
**A credencial v1 não muda**: a marca beta não vai nela (apps publicados a
conferem), e a frota não precisa dela para isso.

**Quem aplica.** O agente roda `seeled tela-teto 720p30` (ou `livre`) no banco
do servidor, com o servidor no ar: o mesmo caminho do `seeled anexos`, numa
chave nova da `configuracao` (`tela_teto`, com o fim do teto: o 1º dia do mês
seguinte, 00:00 UTC). O servidor relê a chave a cada 30 s e, passado o fim,
trata o teto como livre sozinho, sem esperar a frota.

**Como o app fica sabendo** (protocolo 18, de carona no número ainda não
publicado): `ServerMessage::TetoDaTela { altura, quadros, ate }` (ordinal 89),
na entrada da sessão quando há teto e a todos quando ele muda; altura 0 é
livre. Quem transmite limita a escolha a 720p e 30 quadros e lê «Este servidor
usou a franquia de tela do mês: a transmissão vai em 720p 30 até dia 1». O
servidor cego vê a altura no cabeçalho da abertura e corta a que passa do teto
com `AlertReason::ScreenShareOverHostUplink`, que um app 17 também entende. A
cadência ele não vê: o quadro é cego, e quem a respeita é o app.

- **A carência:**
  - sem pagamento, `dormindo` depois de `carencia_dias`;
  - o grupo pode baixar a cópia cifrada (`seeled` exporta o banco) para
    hospedar em casa;
  - `apagado` só depois de outra carência, com aviso por e-mail.

### D. O retransmissor Premium das chamadas pessoais

O `crates/seele-repasse` (TURN mínimo, ADR 0072) ganha um modo de **serviço**:

- ele roda na frota e só emite a credencial TURN de uma ligação a quem
  apresenta uma `CredencialPremium` válida com `chamadas_pela_vps`;
- continua só para o par de endereços da ligação, sem virar relay aberto;
- tem cota de banda por conta.

No app, a escada das chamadas pessoais ganha um degrau, nesta ordem:

1. direto;
2. **retransmissor do SEELE (Premium)**;
3. TURN Cloudflare da própria pessoa (se configurado);
4. ponte de amigo.

**Correção do dono (03/12):** «na chamada pessoal, o Cloudflare é disponível
até para quem não é Premium. O que muda é que quando a pessoa é Premium vai ser
usada a VPS do SEELE para facilitar a conexão, só nas chamadas pessoais». Por
isso o retransmissor do SEELE vem **antes** da Cloudflare: quem paga tem a
conexão garantida pela VPS do SEELE e não gasta a cota da própria Cloudflare.
A Cloudflare continua para todo mundo, como degrau seguinte.

O retransmissor do SEELE só entra se a pessoa tem a credencial e a chave geral
está ligada. Desligado, o degrau não aparece e a escada é a de antes.

### E. A área de gestão no site (`get.seele.sh/painel`, repositório SEELE-SITE)

- **Entrar** com e-mail e senha da conta. O cofre abre **no navegador** pelo
  mesmo `.wasm` da conta que o `/conta/` já usa (ação `entrar`). A senha e a
  identidade nunca vão ao servidor.
- **Quatro partes:**
  1. **Assinatura:** o plano atual («Grátis») e os planos com os números do
     `GET /v1/plano`. Enquanto `premium_ligado` for falso, mostra «O Premium
     chega em breve. Aqui você vai cuidar da sua assinatura.» e os botões de
     contratar ficam desabilitados.
  2. **Meus servidores no SEELE:** a lista de `servidores-na-vps`, vazia com a
     explicação. Para cada servidor, quando houver:
     - **aparência**: nome, imagem, banner e descrição, gravados em
       `aparencia_pendente` e aplicados pela frota com a chave de dono, que só
       o navegador do dono tem, assinando a ordem;
     - **mods**: a lista do mods.seele.sh e instalar.
  3. **Família:** membros, convidar e sair, desabilitado com «em breve».
  4. **Nomes:**
     - os nomes da conta;
     - um campo «Ver se um nome está livre» que **funciona** (é público);
     - reservar desabilitado com «em breve».
- **Também no painel:** sair; aparelhos conectados, que já existe na API;
  apagar a conta, com a mesma confirmação do app.
- O visual segue o redesign Frequência do site.

### F. O app

- **Hospedar** ganha a opção **«Na VPS do SEELE»**:
  - desabilitada, com o selo «Premium · em breve», enquanto a credencial não
    disser o contrário ou a chave geral estiver desligada;
  - com direito e chave ligada, pede o servidor à frota e entra como dono.
- **Abrir `seele://nome`:**
  - o app chama `GET /v1/resolver/{nome}`;
  - confere a assinatura do serviço;
  - segue com o código pelo caminho do convite curto, que confere a impressão
    do servidor (ADR 0069);
  - a tela de entrada mostra «serginho → XXXXX-XXXXX-…» para quem quiser
    conferir.
- **A regra de leitura**, emenda do ADR 0069 **(escolha do coordenador)**: é
  nome quando a autoridade não tem `.`, `[`, `]`, `%` nem porta, não é
  `localhost`, não é um código válido, não começa com `@`, casa com
  `[a-z0-9-]{3,32}` e não há `fp=`, `alt=` nem `enc=`. Sem o serviço de nomes
  à mão, a frase diz que não deu para achar o nome agora.
- **A credencial** é pedida com a sessão da conta (`POST /v1/credencial`) e
  guardada só na memória.

## O que não se faz agora

- Escolher o meio de pagamento, cobrar de verdade, emitir nota ou recibo.
- Ligar qualquer chave geral em produção. Ligar é decisão do dono, com preços.
- Gerir pelo site os servidores da VPS própria ou do PC. Fica para depois, se o
  dono quiser.
- Moderar conteúdo no servidor cego. Ele não lê.

## Anti-objetivos

- O SEELE ler ou guardar conteúdo de um servidor da frota.
- Qualquer chave ou token (Vultr, chave do serviço, Cloudflare) em
  repositório, registro, saída de teste ou commit.
- Um relay aberto.
- Um botão que parece funcionar e não faz nada sem dizer «em breve».

## As frentes e a ordem

| Frente | Repositório | Depende de |
|---|---|---|
| A. VPS própria | SEELE-SITE (+ `site-docs/` e `install.sh` do SEELE) | — |
| B. Plataforma nas contas + `credencial_premium.rs` | SEELE | — |
| C+D. Frota e retransmissor Premium | SEELE | B (a credencial); começa pelo cliente da Vultr e pelo agente |
| E. Painel | SEELE-SITE | o contrato de B (construir contra ele, testar contra o serviço local) |
| F. App: «Na VPS do SEELE» e `seele://nome` | SEELE | o contrato de B |

Nada é publicado nem implantado sem o dono autorizar.
