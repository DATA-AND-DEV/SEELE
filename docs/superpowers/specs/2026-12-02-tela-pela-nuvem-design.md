# A voz e a tela pela nuvem: o SFU da Cloudflare de quem hospeda — desenho

**Data:** 2026-12-02 · **Ramo de integração:** `feat/alcance-e-conta` (ou um ramo próprio a partir dele)

## Por que

O caso do dono: **um grupo de uns 10 amigos, um deles compartilhando a tela de um jogo, todo mundo assistindo.** Hoje quem distribui é o PC de quem hospeda (a sala repassa os quadros a cada espectador, ADR 0067): quem compartilha sobe uma vez, mas quem hospeda sobe uma cópia **por espectador**. A 6 Mbps para 9 pessoas são 54 Mbps de upload de casa, e é aí que a tela pixeliza e trava.

O dono quer o que o Discord dá: **a melhor qualidade sempre, de graça para quem usa, com um limite, sem custo para o dono do projeto**, e com a premissa do SEELE: **a privacidade e o controle na mão do usuário.**

## Decisões do dono (02/12/2026)

1. **Abordagem A: o SFU da Cloudflare (Realtime), na conta de quem hospeda.** Recusadas: (B) o `seeled` numa VPS gratuita de cada grupo, por atrito (conta com cartão, montar máquina), e (C) amigos repassando entre si, porque a qualidade passa a depender do upload de cada um.
2. **Quem paga a nuvem do grátis (3): primeiro cada quem hospeda, com a própria conta Cloudflare; depois, quando houver receita, máquinas do SEELE como o Discord.** Esta entrega é só a primeira parte. A segunda é da frente das máquinas (ver «Depois»).
3. **Não é degrau: é certeiro.** Com a chave configurada, **toda** transmissão de tela e de câmera do servidor sai pela nuvem, desde o primeiro quadro, enquanto houver cota. Sem «só quando precisa» e sem economia de cota.
4. **A página do navegador entra nesta entrega:** ela assiste pela nuvem com a mesma qualidade do app, e o que ela já transmite hoje passa a sair pela nuvem também.
5. **Quem hospeda pode ver a tela (1), como hoje.** O servidor entrega a chave do grupo aos membros pelo canal de controle, e decifra para repassar aos membros antigos. Recusada: a troca de chaves só entre quem assiste (mais privada, mas uma peça nova e delicada, e os membros antigos ficariam sem a tela da nuvem).
6. **A voz também vai pela nuvem** (02/12/2026, ao ler o desenho: «como o custo é baixo, não sei por que não usar»). Vale a mesma regra: com chave e cota, a voz de todos sai pela nuvem.

## Decisões do coordenador (propostas ao dono, a conferir)

- **O segredo da Cloudflare fica só em quem hospeda.** Os membros nunca o recebem: o servidor fala com a API da Cloudflare em nome de cada um (cria as sessões, publica e assina as faixas) e devolve a cada membro só o necessário para a conexão dele.
- **Cifra do grupo, de ponta a ponta.** Cada quadro sai cifrado de quem transmite, com uma chave que o servidor entrega aos membros pelo canal de controle de hoje. A Cloudflare repassa sem poder ver a tela. Quem hospeda continua podendo ver (decisão 5 do dono; o servidor já é de confiança dos membros, TOFU, ADR 0003). `specs/04` e `seele-server/src/tela.rs` já previam a mídia cifrada «como acréscimo, e não reescrita».
- **Quando a cota do mês acaba, ou a Cloudflare falha, a tela volta ao caminho de hoje** (o PC de quem hospeda distribui), sem parar, com um aviso para quem hospeda. A volta à nuvem acontece no mês seguinte, ou quando quem hospeda subir o teto.
- **O uso aparece para quem hospeda**, com teto mensal escolhido por ele, como o relay (`relay_cloudflare::EstadoDoRelay`). A cota grátis de 1.000 GB é **dividida** entre o TURN e o SFU na mesma conta, e o teto conta os dois juntos.

## Objetivos

- Num servidor com a nuvem ligada, o upload de quem hospeda deixa de limitar a tela e a voz: cada um sobe uma vez, e a Cloudflare entrega a cada um.
- A Cloudflare **não ouve a voz nem vê a tela e a câmera** (vê endereços, tamanhos e horários, como no relay — tabela do ADR 0074).
- Nenhum membro precisa configurar nada; só quem hospeda.
- Ninguém fica sem imagem: um membro antigo, uma falha da Cloudflare ou a cota acabada caem no caminho de hoje.
- O custo nunca cai no dono do projeto, e quem hospeda nunca é surpreendido por uma conta.

## Fora (não-objetivos)

- As máquinas do SEELE e o nível pago (frente própria).
- A ligação pessoal (sala pessoal, dois amigos): o ganho da nuvem é distribuir para muitos; numa conversa a dois não há o que distribuir. **A conferir com o dono** se a sala pessoal com mais pessoas entra.
- Gravação, transcodificação, qualquer coisa em que a Cloudflare precise abrir o vídeo.
- Ler o uso real da conta pela API de analytics (como no relay, o SEELE conta o que ele mesmo mandou).

## Antiobjetivos (o que faria isto um fracasso mesmo funcionando)

- A Cloudflare conseguir ver a tela.
- O segredo de quem hospeda sair do PC dele.
- Uma conta da Cloudflare cobrada sem o aviso e o teto.
- Um membro que saiu do servidor continuar vendo as transmissões novas.
- A tela piorar para quem tem a nuvem ligada: mais travadas ou mais pixelização que o caminho de hoje, ou uma travada visível na troca de caminho. **Um atraso a mais pequeno é o preço aceito** de «sempre pela nuvem» (decisão 3): a Cloudflare é um salto a mais, perto das duas pontas.

## Os números (para os tetos e os textos)

- Tela de jogo 1080p ≈ 6 Mbps. Para 9 espectadores, a Cloudflare entrega 54 Mbps ≈ **24 GB por hora**. Só a saída da Cloudflare conta; o que sobe para ela é grátis (preço do Realtime, conferido em 02/12/2026).
- A voz: 10 pessoas, cada uma recebendo as outras 9 a ~32 kbps, ≈ **1,3 GB por hora** com todo mundo falando, bem menos com o silêncio (o Opus quase não manda nada calado). Uma noite de conversa sem tela gasta poucos GB.
- 1.000 GB grátis por mês ≈ **40 horas** da tela para 9; em 720p, ≈ 80 horas. Só de voz, centenas de horas. Depois, US$ 0,05 por GB ≈ US$ 1,20 por hora — **só se quem hospeda subir o teto além do grátis.**

## Como funciona

### Quem fala com quem

- **Quem hospeda** (o app com HOSPEDAR AQUI, ou o `seeled`): guarda o App ID e o segredo do SFU; chama a API HTTPS da Cloudflare (`/apps/{appId}/sessions/new`, `.../tracks/new`, `.../renegotiate`, `.../tracks/close`); decide quem publica e quem assina o quê; entrega a chave do grupo; conta o uso.
- **Cada membro** (app ou página): mantém a conexão de hoje com quem hospeda (controle, texto, mods; e a voz quando a nuvem não está ligada) e abre **uma segunda conexão WebRTC, com a Cloudflare**, para a voz, a tela e a câmera. A negociação (as descrições de sessão) passa pelo canal de controle com quem hospeda, que a leva à API.
- **A Cloudflare**: recebe a faixa de quem transmite e a entrega a quem assina. Não sabe quem é quem: os nomes das sessões e das faixas são aleatórios.

### O fio

- **Protocolo novo (15)**, versionado como o 14 (ADR 0058): mensagens no fim das listas, ditas só entre pares 15. Um membro 14 ou mais antigo assiste e transmite pelo caminho de hoje, **no mesmo servidor e ao mesmo tempo** (a sala traduz nas bordas, como já faz entre RTP e canal: quem transmite pela nuvem também precisa chegar ao membro antigo — ver «Por decidir»).
- O que o fio precisa levar (os nomes são do construtor): «este servidor distribui pela nuvem»; a oferta e a resposta da conexão com a Cloudflare, nos dois sentidos; «publique esta transmissão» / «assine esta transmissão nesta faixa»; a chave do grupo e a troca dela; «a nuvem saiu, volte ao caminho de sempre».

### A cifra do grupo

- Uma chave por servidor e **época**: nova quando alguém sai ou é expulso, e periodicamente. Quem entra recebe a da época atual, e não as antigas.
- O quadro (de vídeo ou de áudio) é cifrado **depois de codificado e antes de empacotado**, com um cabeçalho curto que diz a época e um contador (no espírito do SFrame, RFC 9605). AES-GCM, como o resto do produto.
- **No app:** o codificador de hoje (`seele-video`) entrega o quadro; o app cifra e entrega à conexão com a Cloudflare.
- **Na página:** a faixa capturada passa pela transformação de quadros codificados do navegador (`RTCRtpScriptTransform`), que cifra na saída e decifra na chegada.
- **O risco conhecido:** o empacotamento do H.264 olha a estrutura do quadro (as unidades NAL). Um quadro cifrado por inteiro pode não sobreviver ao empacotador nem ao desempacotador. Os produtos que fazem isso deixam um pedaço do cabeçalho em claro, ou usam um empacotamento genérico. **A primeira fase prova isso** (ver «Ordem»).

### A voz

- Cada pessoa publica **uma faixa de áudio Opus** na Cloudflare, e assina a de cada outra pessoa do canal de voz em que está. Trocar de canal é trocar de assinaturas, pedido por quem hospeda.
- **O que foi afinado na voz continua do lado de quem ouve:** o FEC do Opus (ADR 0070), o buffer de chegada e o ritmo de saída, o diagnóstico e o aviso de qualidade (desenho de voz e diagnóstico) passam a ler o que chega da Cloudflare em vez do que chega de quem hospeda. O registro de chamada diz que a voz foi pela nuvem.
- **A moderação continua de quem hospeda:** silenciar por cargo, tirar do canal e expulsar viram «fechar a faixa da pessoa na Cloudflare» (quem hospeda tem o segredo e é quem fecha) e, ao expulsar, trocar a chave do grupo.
- «Quem está falando» deixa de passar pelo servidor: cada um mede o que ouve (a voz chega cifrada à Cloudflare, e ela não sabe).
- O membro antigo ouve e é ouvido pelo caminho de hoje: quem hospeda assina as faixas da nuvem e repassa a ele, e publica na nuvem a voz que ele manda.
- Na troca de caminho (a nuvem caiu, a cota acabou), a voz volta para quem hospeda com **uma lacuna curta, de no máximo 1 s**.

### Quem transmite e quem assiste

- Quem começa a compartilhar (o pedido de hoje) publica a faixa na Cloudflare. Quem hospeda diz aos espectadores que assinem. O pedido de quadro-chave de um espectador novo é atendido pela Cloudflare ou repassado a quem transmite, e **nunca** derruba a imagem de quem já assiste.
- A câmera segue a mesma regra da tela (uma pessoa transmite tela **ou** câmera, ADR 0067).
- O som da tela vai junto, cifrado igual.
- Simulcast (camadas de qualidade por espectador) **fica de fora** desta entrega: a taxa de quem transmite segue a estimativa de hoje. Pode entrar depois.

### O que muda para quem hospeda

- **CONFIGURAÇÕES › REDE**, na mesma área da Cloudflare do relay: os dados do SFU (App ID e segredo, ou um token só que crie o app — escolha do construtor, preferindo **um colar só**), o aceite, o teto mensal e o uso do mês somando TURN e SFU.
- No servidor dele, uma linha discreta: «a tela deste servidor sai pela nuvem», ou «a cota da nuvem acabou: a tela está saindo do seu PC».
- O `seeled` sem janela recebe a mesma configuração por arquivo ou linha de comando (para as máquinas, depois).

### O que muda para os membros

- Nada a configurar. A tela da ligação pode dizer, discreta, «pela nuvem» (no espírito do «pelo seu relay» da onda 4).

## Ordem

1. **A prova (antes de qualquer outra coisa):** do `str0m` e do Chromium/WebKit, publicar uma tela H.264 e uma voz Opus **cifradas** num app da Cloudflare de teste e assistir e ouvir dos dois lados, com perda simulada, medindo atraso e travadas contra o caminho de hoje. Sai uma medida em `docs/medidas/`. **O desenho volta ao dono antes de seguir se** a cifra não passar pelo SFU (a tela pela nuvem sem cifra fere um antiobjetivo), **ou** se o atraso mediano a mais, contra o caminho de hoje na mesma rede, passar de **100 ms na tela ou de 50 ms na voz**, **ou** se as travadas sob 3% de perda forem piores que as de hoje (decisão do coordenador: o critério de parada da prova).
2. O lado de quem hospeda: a configuração, a API da Cloudflare, o teto e o uso.
3. O fio 15 e o app (publicar, assinar, cifrar, a troca de caminho).
4. A página.
5. A volta ao caminho de hoje (cota, falha) e as bancadas.

## Testes

- Unidade: a cifra (época, troca, quem saiu não decifra), o teto, a escolha do caminho.
- Ponta a ponta sem a Cloudflare real: um **SFU de teste** local (um `str0m` que repassa faixas, com a mesma API HTTPS mínima), como o TURN de teste da onda 1. Prova: transmitir e assistir pelo SFU de teste; um membro antigo assiste pelo caminho de hoje ao mesmo tempo; o SFU de teste cai e a tela volta sem parar; o teto acaba e a tela volta; quem saiu não decifra a época nova; o SFU de teste nunca vê um quadro decifrável.
- Bancadas Playwright da página e da tela de configuração.
- Contra a Cloudflare real: só com a chave do dono, num roteiro em `docs/medidas/`, como a do relay.

## Depois (registrado, fora desta entrega)

- **As máquinas do SEELE (caminho 2 do dono):** quando a frente das máquinas tiver receita, máquinas do SEELE (com tráfego incluído — ex.: 20 TB/mês por alguns euros na Hetzner da Europa, contra US$ 0,05/GB da Cloudflare) distribuem para todo mundo sem configurar nada, com limite de qualidade no grátis, como o Discord (720p30 grátis, 1080p60 no Nitro). O mesmo fio 15 e a mesma cifra servem: a máquina faz o papel da Cloudflare.
- Simulcast; a sala pessoal em grupo.

## Decisões do coordenador depois da revisão (a conferir pelo dono na leitura)

- **Como se conta o uso do SFU.** Quem hospeda não vê os bytes que a Cloudflare entrega. O teto conta o **maior** entre a estimativa (a taxa medida de cada faixa × o tempo de cada assinatura, que quem hospeda conhece porque é ele quem assina) e a soma do que cada membro diz ter recebido (uma mensagem periódica no fio 15). A cópia que quem hospeda assina para repassar aos membros antigos conta também. **A nuvem desliga ao chegar a 90% do teto**, para a margem de erro nunca virar conta.
- **Navegadores.** A página usa a nuvem onde há `RTCRtpScriptTransform` (Chromium, Safari — também o do iPhone — e Firefox, conferido pela bancada em cada um). Onde não há, ela assiste e transmite pelo caminho de hoje, sem aviso de erro. As bancadas cobrem Chromium e WebKit, como as de hoje.
- **A sala pessoal fica de fora** desta entrega (o caso do dono é o servidor com o grupo de amigos). Entra depois, se o dono pedir.
- **Com a cota acabada, a tela volta ao PC de quem hospeda** (em vez de parar ou de baixar a qualidade): é o «dá para usar, com limite» do dono.

## Por decidir (do construtor, salvo onde marcado)

- Como a sala traduz entre quem transmite pela nuvem e o membro antigo (assinar a faixa na Cloudflare do lado de quem hospeda e repassar pelo caminho de hoje, ou quem transmite mandar as duas coisas). Preferência: quem hospeda assina e repassa, para quem transmite subir uma vez só.
- O formato exato do cabeçalho da cifra e o que fica em claro no H.264 (sai da prova).
- A troca de caminho no meio da transmissão sem travada visível (quadro-chave pedido na hora da troca).
- Os textos (frases em `frases.js`, em bloco próprio).
