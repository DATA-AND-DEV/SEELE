<img src="docs/imagens/marca-cartela.png" alt="SEELE — dois nós e uma ligação" width="440">

# SEELE

**Voz e texto auto-hospedados. O servidor é seu.**

Você sobe um servidor na sua máquina. Seus amigos conectam nele, e quem hospeda
decide quem entra. Dá para usar sem criar conta. A conta é opcional, e um serviço
nosso só ajuda os computadores a se acharem.

Não é um clone de Discord com tema escuro. É a suposição oposta — e a estética
vem daí: densidade de informação e hierarquia de console, não superfície
amigável.

A marca diz o sistema inteiro: **dois nós e uma ligação.** O cheio é quem
hospeda, o vazio é quem chega, a diagonal é o enlace.

---

## Para quem é

**O SEELE é feito para adultos e grupos privados. Não é recomendado para menores
de 18 anos.**

- **Só entra quem é chamado.** Não existe lista, busca nem recomendação de
  servidores: a pessoa precisa do convite, do nome ou do endereço.
- **Quem hospeda manda no servidor dele:** aprova quem entra, dá e tira
  permissões, apaga mensagens, expulsa e bane. Nós não vemos o que se conversa
  ali e não conseguimos apagar nada de lá.
- **É proibido** usar o SEELE para explorar, aliciar ou expor crianças e
  adolescentes, ameaçar pessoas ou cometer qualquer crime.
- **Viu alguém em perigo?** Ligue 190. Violência contra criança ou adolescente:
  Disque 100.

---

## Como é por dentro

```text
                        SEELE.app (desktop)
                                 │
                   ┌─────────────┘
                   │  seele-core — sessão, protocolo, áudio, estado
                   │  (nenhuma lógica vive na interface)
                   ▼
    ── WebRTC: ICE + DTLS + SCTP, uma porta UDP ──
                   ▼
                 seeled
```

O navegador entra pelo mesmo fio (`crates/seele-web`, em `wasm`), e só entra:
hospedar é dos nativos.

Um **servidor** é uma instância: o banco dele, as contas dele, os canais dele.
Dentro dele há **salas de voz** e **canais de texto**. Quem entra é uma
**pessoa**, e a qualidade da conexão de cada uma aparece como **sinal** — um
número de 0 a 100 sempre visível, que é a diferença de caráter em relação a um
cliente de conversa comum.

**A regra mais importante do projeto** é que toda a lógica mora em
`seele-core`, e as interfaces só traduzem evento em pixel e entrada em comando.
Não é convenção: `cargo xtask check-deps` quebra o build se uma casca tentar
enxergar o protocolo direto.

| | |
|---|---|
| Transporte | WebRTC só com canais de dados (`str0m`, em `crates/seele-enlace`): ICE, DTLS e SCTP num socket **UDP** só, a porta 8383. Sem RTP. Até a 0.16 era QUIC ([ADR 0063](docs/adr/0063-a-linha-2-fala-webrtc.md)) |
| Canais | `ctl`, confiável e ordenado, para o controle; `voz`, sem ordem e sem retransmissão; `u` e `b`, confiáveis, para anexos, tela e imagens |
| Serialização | `postcard`, confinado ao `seele-proto` (ADR 0001) |
| Confiança | TOFU: o cliente fixa a impressão do certificado no primeiro contato, modelo SSH, e a confere no DTLS antes de mandar qualquer coisa |
| Voz | Opus 48 kHz mono, quadros de 20 ms, 16 a 48 kbps adaptativo, DTX, sem FEC (ADR 0010), jitter buffer adaptativo |
| Tela | H.264 num canal confiável e ordenado, encaminhado pelo servidor; o som da tela é Opus a 96 kbps |
| Câmera | pelo caminho da tela e **no lugar dela**: uma imagem por pessoa. H.264 de até 720p a 30, sem som, codificado pela janela (`getUserMedia` e `VideoEncoder`) |
| Identidade | par de chaves Ed25519, guardado em disco |
| Persistência | SQLite com migrações embutidas, no próprio binário |
| Alcance | rede local, IPv6, porta no roteador por UPnP, e furo de NAT pelo ponto de encontro. Sem TURN e sem relay, por decisão (ADR 0063, emenda de 26/10/2026) |

### Plataformas da 1.0

| | |
|---|---|
| Cliente publicado | macOS (Apple Silicon, arm64), Windows (x64) e Linux (Debian e Ubuntu, x86_64) |
| Servidor `seeled` | roda em macOS, Windows e Linux. O pacote pronto sai para macOS arm64, Windows x64 e Linux x86_64 |
| Cliente no Linux | tem pacote `.deb` e **não captura tela**. A decisão é de 22/08/2026 e está em `crates/seele-video/src/captura/mod.rs`: o portal XDG pediria `ashpd` e `pipewire`, e o binário deixaria de ser autocontido |
| Navegador | entra em servidores por `seele.sh`, sem hospedar (ADR 0057) |

---

## A interface

Tauri sobre o mesmo núcleo, e é a única casca do produto — o cliente de terminal
saiu no [ADR 0039](docs/adr/0039-o-produto-passa-a-ter-uma-casca-so.md).

**No celular, o SEELE é uma página.** Não há app nativo nem loja: o navegador
carrega a mesma `ui/` do desktop sobre o `crates/seele-web`, entra em servidores
e nunca hospeda
([ADR 0057](docs/adr/0057-o-celular-entra-pelo-navegador.md)). O ADR decide uma
página instalável na Tela de Início; o manifesto que faz isso ainda não existe.

**HOSPEDAR AQUI** sobe um servidor dentro do próprio app e entra nele: quem só
quer clicar nunca precisa abrir um terminal. Ele vive enquanto a janela estiver
aberta, e o link de convite aparece no topo, pronto para copiar. Quem prefere um
servidor que sobrevive à janela instala o `seeled` e o roda como daemon.

O que a tela mostra, e por que:

- **a trilha de servidores**, à esquerda: o histórico de onde você já esteve.
  Apertar um troca de servidor, e a troca pergunta antes — ela derruba a sessão,
  e derruba o servidor junto se for esta máquina que hospeda;
- **as salas e os canais**, ao centro, com quem está em cada sala;
- **a faixa de pessoas**, fixa à direita, agrupada por sala, com o sinal de cada
  uma dentro do cartão;
- **personalização**, para quem administra: nome e ícone do servidor. O ícone é
  PNG, no máximo 8 KiB e 256 px, e o limite está escrito na tela **antes** de
  você escolher o arquivo.

Nenhuma informação é transmitida só por cor. O sinal vem sempre com o número ao
lado, e o mudo tem marcador de texto além da cor — a regra está em
`specs/06-clientes-gui.md` e vale em toda a superfície.

Quando o enlace cai, a interface **não fecha e não mostra um spinner**: ela
esmaece, conta cinco minutos, lista as tentativas de reconexão, e o histórico
continua ali para leitura. Quem entrou num túnel volta para a mesma sala.

> **Capturas:** as que estavam aqui eram retratos do cliente de terminal,
> gerados por um exemplo daquele crate. Saíram com ele. As da interface gráfica
> ainda não existem, e prometer imagem que não há é pior que não ter seção de
> imagem.

## Alcançar de fora

Um servidor em casa está atrás de um roteador, e a internet não o alcança
sozinha. O SEELE sobe uma escada de quatro degraus e põe **todos** os endereços
que encontrar no convite — nunca só o melhor:

| degrau | como |
|---|---|
| 1 | o endereço direto, quando a máquina já tem um IPv4 público |
| 2 | IPv6 nativo, quando as duas pontas o têm |
| 3 | uma porta pedida ao roteador por UPnP |
| 4 | **furo de NAT**, com um ponto de encontro apresentando as duas pontas |

O ponto de encontro não vê nada do que é dito: ele apresenta dois endereços um
ao outro. Desde a 0.17 a conversa com ele é o `SEELE-ENC/3`
(`crates/seele-proto/src/encontro.rs`), e corre assim:

1. o anfitrião registra as marcas dele no **quarto**, pelo mesmo socket em que
   atende (a 8383). As marcas são nomes tirados da impressão digital. O ponto
   guarda em memória onde cada uma disse morar, e cada registro vale 60
   segundos desde o último;
2. quem liga manda um `CHAMA` ao ponto, com a credencial ICE da tentativa e até
   dois endereços próprios. O app manda por UDP; o navegador, por um
   `POST /sinal/1`;
3. o ponto repassa um `CHAMADO` ao anfitrião, que fura o NAT na direção desses
   endereços e responde `ATENDE`. O ponto devolve a quem ligou o endereço
   público do anfitrião, e o ICE entra pelo caminho recém-aberto.

O DTLS vai de cada pessoa até o servidor de quem hospeda, e o ponto de encontro
não está nele. Quem hospeda recebe a voz e o texto em claro, como diz a
specs/08. O endereço que o ponto devolve é só um candidato: quem liga escreve a
impressão digital do convite, ou a que já fixou, como a esperada, e o DTLS
recusa outro certificado antes de qualquer convite, senha ou apelido sair. Um
ponto hostil consegue, no máximo, que a pessoa não entre.

**O que o ponto fica sabendo** é metadado: que endereço chamou que marca, e
quando. Num servidor guardado o registro é livre (`MORA3`: quem escreveu
primeiro fica enquanto o prazo vale, e só registra quem devolve o cookie que o
ponto mandou àquele IP); na sala pessoal ele é assinado pela chave da pessoa
(`MORO3`, as regras do ADR 0062). Quem ocupar a marca de um servidor guardado
recebe o `CHAMADO` de quem tenta chegar, com os endereços dele. O conteúdo, o
convite, a senha e o apelido não saem. `seele-encontro` é o programa, e o
[`docs/ponto-de-encontro.md`](docs/ponto-de-encontro.md) diz o que ele guarda e
o que um ponto hostil consegue.

**Não há relay.** O que o caminho direto não atravessa (dois NATs que não
deixam entrar o que não saiu) fica sem caminho, e o app diz isso em vez de
contornar.

O degrau 4 foi exercitado entre duas máquinas em redes diferentes — uma em casa
atrás de CGNAT, outra numa rede móvel — e o convite passa a carregar o bilhete
que abre o caminho. Essa medida é da linha 1, com QUIC; a travessia entre duas
casas pelo WebRTC da linha 2 não está medida (ADR 0063, «Não está medido»). O
ADR 0022 conta a escada inteira, e por que o degrau 5 (retransmitir pelo
servidor) está fora de escopo por decisão.

---

## Instalar

### Um arquivo, tudo dentro

Na aba **Releases**, um instalador por sistema: `.dmg` no macOS (Apple
Silicon), `.exe` no Windows e `.deb` no Debian e no Ubuntu (64 bits). Cada um traz as duas coisas — o app gráfico e o
`seeled` —, então quem instala não precisa decidir nada antes de entender a
diferença. O Mac Intel ainda não tem pacote: nele se compila do código, como
está mais abaixo.

**No macOS, o app é assinado e notarizado pela Apple** desde a 2.0.7. **No
Windows, o instalador ainda não tem a assinatura que a Microsoft reconhece:** o
SmartScreen avisa, e o caminho é **Mais informações** → **Executar assim
mesmo**.

### Só o servidor, numa linha

**macOS** (Apple Silicon):

```sh
curl -fsSL https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh | sh
```

No Linux o mesmo script instala o `seeled` para x86_64. Noutra arquitetura, ele
diz como compilar.

**Windows**, num PowerShell:

```powershell
irm https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.ps1 | iex
```

O script confere a soma SHA-256 do que baixou contra o `SHA256SUMS` publicado
no release, e recusa instalar se não bater.

Dito isso: **você está prestes a canalizar um script da internet para dentro do
seu shell**, num produto cujo argumento é não depender de terceiros. Se isso
incomoda — e é razoável que incomode —, baixe e leia antes, ou pegue o pacote
direto na aba Releases e confira a soma à mão. As duas alternativas estão no
cabeçalho do próprio script.

Compilando do código-fonte, que é a opção que não exige confiar em ninguém:

```sh
git clone https://github.com/DATA-AND-DEV/SEELE && cd SEELE
cargo build --release --bin seeled
```

No Windows isso pede o Build Tools do Visual Studio — ver `docs/windows.md`.

Depois de instalar pelo `.dmg`, o `seeled` mora dentro do app. Para tê-lo no
`PATH`:

```sh
sudo ln -sf /Applications/SEELE.app/Contents/MacOS/seeled /usr/local/bin/
```

No Windows ele fica na pasta do programa e ainda não entra no `PATH` — ver
`docs/pendencias.md`.

---

## Começar

Numa máquina:

```sh
seeled 0.0.0.0:8383
```

Ele imprime o link para usar na outra máquina, com a impressão digital do
certificado dentro:

```text
na outra máquina, cole no SEELE:
  seele://192.168.0.7:8383?fp=782cc791…   (na mesma rede)
```

Na outra, abra o SEELE, aperte **CONECTAR** e cole o link que o `seeled`
imprimiu. Lá dentro, aperte `?`.

Duas coisas que economizam meia hora:

- **A porta 8383 é UDP**, porque o transporte é WebRTC desde a 0.17 (até a
  0.16, QUIC — também UDP). É o erro de firewall mais comum aqui, porque a
  regra que se escreve de cabeça é sempre TCP.
- **Fones dos dois lados.** Não há cancelamento de eco, e sem fones haverá
  realimentação.

### Fechar o servidor

Por padrão qualquer um que alcance a porta entra — o certo para rede local, e o
`seeled` avisa em voz alta ao subir assim. Para fechar:

```sh
seeled convite rafa        # link de uso único, vale sete dias
seeled senha "a senha"    # ou um segredo para o grupo todo
```

O convite sai como um link pronto para mandar:

```text
seele://192.168.0.7:8383?fp=782cc791…&convite=2QKPAXPP97W5459H3TPA
```

Ele carrega a impressão digital do certificado, então quem recebe **não precisa
conferi-la por outro canal** — o cliente compara sozinho, no aperto de mão
DTLS (até a 0.16, o TLS do QUIC), antes de o convite, a senha ou o apelido
saírem:

- num endereço em que esta máquina ainda não fixou chave nenhuma, **recusa** se
  não bater, e nada é fixado;
- no endereço que a pessoa escolheu (o do link), quando ele é **público** (o
  mesmo em qualquer rede) e esta máquina já fixou uma chave ali, um link que
  discorda avisa que não é daquele servidor e **entra**: a chave fixada ali já
  provou quem é (ADR 0003);
- num endereço de **rede local**, como o `192.168.0.7` do exemplo, ou num
  endereço que a pessoa não escolheu (o que o ponto de encontro devolveu, um
  alternativo do convite), o link que discorda da chave fixada ali é
  **recusado**, no aperto de mão e antes do `Hello`. O `192.168.0.7` de uma casa é
  o de outra, e quem atende ali pode ser outro servidor (o adendo de 2026-09-29
  ao ADR 0003). A frase da recusa diz o remédio: confirmar o link com quem o
  mandou; para um servidor da lista, colar de novo o link dele, ou removê-lo da
  lista.

Do outro lado, a pessoa abre o SEELE, aperta **CONECTAR** e cola o link.

A senha do servidor nunca viaja no link, e isso é decisão registrada: senha vale
para sempre, convite gasto não vale nada.

### O dono do servidor

Desde a 0.17, **quem entra primeiro não vira dono** (ADR 0064). O dono é
declarado pela máquina que hospeda, pela impressão da chave dele — a mesma que
a portaria mostra:

```sh
seeled --proprietario 3cbcfb0212da738f…   # a impressão inteira, 64 hexadecimais
```

Sem a declaração, ninguém tem a autoridade de dono, e o `seeled` diz isso ao
subir. A sala pessoal declara a pessoa dona dela.

### Operar o servidor

O `seeled` não lê arquivo de configuração. O que ele aceita é o que
`seeled --ajuda` lista:

```text
seeled [endereço]                  sobe o servidor (padrão [::]:8383)
seeled --proprietario <impressão>  declara o dono
seeled senha <senha>               exige esta senha para entrar
seeled senha --remover             volta a aceitar qualquer um
seeled convite [para quem]         gera um convite de uso único
seeled anexos                      mostra o teto de disco dos anexos
seeled anexos <tamanho>            escolhe o teto (ex.: 2G, 500M)
seeled backup <pasta>              guarda banco, anexos e perfis numa pasta nova
seeled restore <pasta>             traz uma cópia de volta
seeled --versao                    diz qual build é este
```

- **Onde fica o banco.** Em `$SEELE_DB`; sem a variável, em `seele.db` na pasta
  de onde o `seeled` foi executado. Os anexos e as imagens de perfil moram em
  pastas ao lado dele. Todo subcomando lê a mesma variável.
- **`backup` funciona com o servidor de pé.** O banco sai por `VACUUM INTO`,
  inteiro e sem `-wal`, com `anexos/` e `perfis/` ao lado. A pasta guarda a
  chave do certificado e os convites: trate-a como uma senha.
- **`restore` é com o servidor parado.** Ele confere a cópia antes de tocar em
  qualquer coisa, põe de lado o que está no lugar com um sufixo datado, e só
  então traz a cópia. Nada é apagado.
- **Um sinal encerra, e não mata.** Em `SIGTERM` (o que o systemd e o Docker
  mandam) e em `SIGINT` (Ctrl+C), o `seeled` avisa cada sessão que o servidor
  está encerrando, espera até 3 segundos pelas despedidas e fecha. No Windows
  só o Ctrl+C é ouvido.

---

## Compartilhar a tela

Numa sala de voz, **COMPARTILHAR** — no rodapé, ou ao lado do palco vazio — abre
a caixa que escolhe o que sai desta máquina e até onde ele sobe:

- **o que mostrar** — uma JANELA ou um MONITOR, cada um com o tamanho ao lado;
- **RESOLUÇÃO**, 540p, 720p ou 1080p, e **QUADROS**, 30 ou 60 por segundo. A
  caixa nasce em 720p a 60, e as duas trocas valem durante a transmissão, sem
  parar e recomeçar;
- **INCLUIR SOM**, marcado por padrão. A frase embaixo dele diz o que esta
  máquina faz com a conversa: o macOS, do 13 em diante, a deixa fora do que é
  capturado; o Windows captura a saída inteira, o SEELE junto, e quem fala se
  ouve de volta — por isso a frase oferece compartilhar uma janela em vez do
  monitor, ou desmarcar o som.

A resolução e os quadros são **teto, e nunca piso**. Quando o caminho não compra
o que foi pedido, a imagem desce sozinha — a resolução segura, o quadro cede —, e
o palco mostra o que está saindo ao lado do que foi pedido.

**O vídeo é H.264.** Quem transmite codifica pelo codificador do sistema —
VideoToolbox no macOS, Media Foundation no Windows
([ADR 0041](docs/adr/0041-o-codec-por-hardware-e-a-excecao-ao-unsafe.md)) — e
cai para o OpenH264, em software, quando ele recusa. O OpenH264 é o **módulo do
Cisco, baixado no primeiro uso**: sem ele a caixa não compartilha, e pede para
baixá-lo antes de qualquer outra escolha, dizendo tamanho e origem. O arquivo é
conferido por SHA-256 e fica nesta máquina nas atualizações seguintes. Ele não
vem no instalador por licença, e não por tamanho: a cobertura de patente do
H.264 acompanha o binário que o Cisco distribui, e pô-lo dentro do nosso `.dmg`
nos faria distribuidor sem ela. Há módulo publicado para o macOS em Apple
Silicon e para o Windows x86-64; o Linux não compartilha tela, por decisão — o
portal do sistema pediria `pipewire`, e o binário deixaria de ser autocontido.
Tudo isso mora em `crates/seele-video`.

**A câmera** fica ao lado do COMPARTILHAR, e entra **no lugar** da tela: uma
pessoa mostra uma imagem por vez, e ligar a câmera com a tela no ar troca uma
pela outra — o controle diz isso antes, e a frase ao lado dele diz depois. Ela
sai em até 720p a 30 quadros, sem som (a voz já vai pela voz), e quem a liga se
vê por uma prévia tirada da própria câmera. A permissão é a mesma de transmitir
a tela. Quem captura e codifica é a janela, com o codificador H.264 do sistema:
a câmera não usa o módulo do Cisco. Num servidor de antes da 1.0 o controle
fica apagado, com o porquê; no celular ainda não dá para enviar a câmera, só
assistir. O macOS e o navegador perguntam uma vez se o SEELE pode usar a
câmera, e a recusa tem frase com o caminho de volta.

**Quem leva a imagem até quem assiste é o servidor**, como já faz com a voz. A
**MALHA**, em CONFIGURAÇÕES, deixa a tela vir de outra pessoa: quem assiste
recebe direto de um par, e o servidor reassume sozinho quando o par falha ou
sai. São dois consentimentos, porque são duas perguntas — emprestar a sua subida
é quanto da sua internet você gasta pelos outros; aceitar ser servido é aceitar
que o seu endereço seja entregue a quem te serve. Sem escolher nada, você não
participa, e a tela vem do servidor.

**Entre duas máquinas Windows a tela não aparece.** É regressão, e está aberta
como pendência 33 em `docs/pendencias.md`: os quatro suspeitos foram eliminados
por medida, e o que sobra exige sessão gráfica para investigar.

### A prova que veio antes do código

O desenho está em
`docs/superpowers/specs/2026-08-22-compartilhamento-de-tela-design.md`, e a
prova em `spikes/tela-no-transporte/`. A pergunta que ela respondeu é a que mais
importa: **quando alguém compartilha a tela e a subida da casa não dá conta, o
que sobra da voz?** A medida é da linha 1, quando o transporte era QUIC: um par
QUIC inteiro num processo, com um cano de 2000 kbps no meio, carga com forma de
vídeo e sem codec:

```text
cenário                        perda   p50 ms   p95 ms   vídeo kbps
voz sozinha                    0.00%     21.7     22.9            0
vídeo em fluxo, sem teto       0.10%    225.7    258.3         2030
vídeo em datagrama             16.10%   2161.4   2203.1         1981
teto em 60% do caminho         0.00%     23.1     78.9         1280
  + quadro-chave espalhado     0.00%     22.2     35.8         1200
```

Três conclusões, e nenhuma delas era óbvia antes de medir:

- **datagrama é o pior desenho.** Voz e vídeo caem na mesma fila e a voz perde
  de 16% a 98% dos quadros. É o caminho que parecia natural, porque a voz já vai
  por lá;
- **uma segunda conexão não ajuda** — 221 ms de p50, igual a não fazer nada;
- **o que protege a voz não é o transporte, é o teto de bitrate.** Com o vídeo
  limitado a 60% do caminho medido, a voz volta a 23 ms — praticamente o que ela
  custa sozinha.

A regra de aceite da v1 é uma frase: **a voz nunca cede à tela.** Quem baixa
resolução e quem para é o vídeo.

No WebRTC da linha 2 a regra é a mesma e o mecanismo mudou de nome: a tela vai
num canal confiável (`u`), a voz no canal `voz`, e o escalonador do
`seele-enlace` só deixa os canais de volume escreverem enquanto a associação
tem menos de 64 KiB esperando (`crates/seele-enlace/src/ponta.rs`). A medida
dessa regra com o limitador real está aberta como R4 na `specs/08-seguranca.md`.

O que ficava de fora da primeira versão está enumerado com motivo na spec —
doze itens, entre eles câmera, gravação e controle remoto. Três entraram
depois: os 60 quadros, por medida
([ADR 0040](docs/adr/0040-sessenta-quadros-entram-por-medida.md)), o codificador
do sistema (ADR 0041) e o som da tela.

---

## Em que pé está

**2.703 testes automáticos passando** (`cargo test --workspace`, medidos em
07/10/2026). O que eles cobrem:

- dois clientes conversando por texto e voz sintética através do servidor
- pipeline de áudio sob 5% de perda induzida, e soak de dez minutos em tempo
  simulado
- reinício do servidor sem expulsar quem já estava conectado
- senha e convite fechando a porta; convite servindo a uma pessoa só
- limitação de taxa nas duas pontas: quem bate à porta em laço é recusado com
  motivo, e quem inunda de mensagens é avisado antes de ser derrubado
- a interface: que a ajuda não prometa uma tecla que não existe, que o
  vocabulário aposentado não volte à tela, e que a marca não use o vermelho de
  alerta

Verificado **entre duas máquinas de verdade**, em redes diferentes: o furo de
NAT abrindo caminho de uma casa atrás de CGNAT para uma rede móvel, com o ponto
de encontro apresentando as duas pontas. A medida é de agosto de 2026, na
linha 1 (QUIC); a travessia pelo WebRTC da linha 2 não foi medida entre duas
casas (ADR 0063).

Ainda **não** verificado: voz por microfone real entre duas máquinas, com as
duas pessoas se ouvindo. É a última validação que falta, e
`docs/teste-duas-maquinas.md` é o roteiro dela.

O que está frouxo está em `docs/pendencias.md`, com nome e motivo.

---

## O repositório

| onde | o quê |
|---|---|
| `specs/` | o desenho original, escrito antes do código. Onde o código divergiu, vale o código e o ADR; `specs/README.md` lista as divergências |
| `api/` | as versões congeladas da API de MODs, e o que muda em cada uma |
| `crates/seele-proto` | tipos do protocolo, serialização, versionamento |
| `crates/seele-enlace` | o transporte: WebRTC (ICE, DTLS, canais de dados) sobre um socket UDP só |
| `crates/seele-voz` | o caminho da voz sem E/S: portão, jitter buffer, mixer, simulador de rede |
| `crates/seele-audio` | dispositivos, codec, supressão de ruído, ganho, deriva de clock |
| `crates/seele-sessao` | a sessão como o servidor a conta, sem E/S, para o desktop e o navegador |
| `crates/seele-video` | o compartilhamento de tela: captura e codec H.264 |
| `crates/seele-core` | o núcleo: sessão, estado, voz. Tudo que pensa |
| `crates/seele-server` | `seeled`, o servidor |
| `crates/seele-encontro` | o ponto de encontro do furo de NAT |
| `crates/seele-web` | o cliente do navegador, a parte que roda em `wasm` (ADR 0057) |
| `crates/seele-motor`, `crates/seele-motor-web` | o motor de MODs do cliente, no desktop e no navegador |
| `crates/seele-ffi` | a superfície que as cascas gráficas falam |
| `crates/seele-lancador` | as versões lado a lado: resolver, instalar e iniciar outra versão (ADR 0046) |
| `crates/seele-conformance` | os testes que sobem cliente e servidor de verdade, os únicos que veem os dois lados |
| `apps/seele-app` | o cliente desktop, Tauri |
| `apps/seele-instalador` | o instalador do Windows (ADR 0043) |
| `xtask` | os guardas do repositório, como `cargo xtask check-deps` e `check-api` |
| `empacotar/` | o que monta e publica uma versão, e as notas de cada uma |
| `fuzz/` | os alvos de fuzz do protocolo, com as sementes |
| `tools/` | a casca carregada num navegador, e os roteiros que a exercitam |
| `design/chama/` | a marca (a Chama, ADR 0078), e o gerador de todos os tamanhos dela |
| `docs/adr/` | por que cada decisão difícil foi tomada assim |
| `docs/pendencias.md` | o que está quebrado e ainda não foi consertado |
| `docs/superpowers/` | os planos e as especificações em andamento, a caminho da 1.0 |
| `spikes/` | provas de conceito, com a pergunta e o número que a respondeu |

As ADRs são o melhor lugar para entender o projeto de verdade: cada uma diz o
que foi decidido, o que foi descartado, e o que custa voltar atrás. O código as
cita mais de mil vezes, e não por formalidade — quando um comentário
explica por que uma linha é daquele jeito, a razão inteira está numa delas.

**O que saiu do repositório na 1.0.** Comentários do código e alguns ADRs citam
`docs/evidencias/`, `docs/superpowers/` e `spikes/`: os registros de validações
concluídas, os planos de trabalho e os experimentos que embasaram decisões.
Eles saíram da árvore para ela ficar só com o que vale hoje, e continuam no
histórico: `git log --all -- <caminho>` mostra o commit, e
`git show <commit>:<caminho>` mostra o arquivo.

---

## Apoie

O SEELE é feito por uma pessoa e não tem anúncio, cadastro nem serviço no meio.
Se ele é útil para você e você quiser pagar um café:

- **GitHub Sponsors:** <https://github.com/sponsors/DATA-AND-DEV>, uma vez ou
  todo mês.
- **Pix:** chave aleatória `a0edea74-322f-4001-8a65-00701a9dc621`. O QR code e o
  «copia e cola» estão em <https://get.seele.sh/#apoie>.

Não dá nada em troca, e o produto não muda para quem não apoia.

---

## Licença

AGPL-3.0, e só ela (`AGPL-3.0-only`); o texto fica em [LICENSE](LICENSE).

Para quem não pode usar a AGPL — uma empresa que quer instalar o SEELE na
própria rede sob outros termos — há licença comercial do mesmo código. Por
enquanto o projeto não aceita contribuições de código, justamente para que isso
continue possível: [CONTRIBUTING.md](CONTRIBUTING.md) diz o que é bem-vindo.

O que segurava a decisão era a interface carregar vocabulário e citações de uma
obra de terceiro. Isso saiu: os nomes passaram a ser o que as coisas são, e a
marca passou a ser dois nós e uma ligação. O que saiu, de onde, e por quê está
nos ADRs
[0033](docs/adr/0033-o-vocabulario-sai-da-interface-a-estetica-fica.md),
[0034](docs/adr/0034-a-marca-abandona-as-duas-citacoes-do-anime.md) e
[0035](docs/adr/0035-o-codigo-deixa-de-falar-evangelion.md).
