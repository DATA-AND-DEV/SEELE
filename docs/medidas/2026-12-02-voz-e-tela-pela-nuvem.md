# A voz e a tela pela nuvem: a prova (N1)

**Data:** 2026-12-02 · **Ramo:** `feat/nv-prova` (a partir de `feat/alcance-e-conta`, com a N2 e a N3 já integradas) · **Plano:** `docs/superpowers/plans/2026-12-02-voz-e-tela-pela-nuvem.md`, parte N1 · **Desenho:** `docs/superpowers/specs/2026-12-02-tela-pela-nuvem-design.md`

**O que responde:** se uma voz Opus e uma tela H.264 **cifradas quadro a quadro** passam por um SFU com a API do Cloudflare Realtime e são decifradas e tocadas do outro lado, a partir do `str0m` e do navegador (Chromium e WebKit); que bytes do H.264 precisam ficar em claro; e quanto atraso e quantas travadas a nuvem soma, com 0% e 3% de perda, contra o caminho de hoje.

**Estado:** completa. A Cloudflare real foi medida em 02/12/2026, com a credencial do dono lida só do ambiente, nunca impressa nem gravada. **O critério de parada (c) disparou:** a 3% de perda, as travadas pela Cloudflare são piores que as do caminho de hoje. A cifra não tem culpa, porque a forma clara trava igual, e a causa medida está em «Por que trava mais». (a) e (b) passam.

**Rodada 2 (N1b, no fim deste documento):** nenhuma das quatro correções do plano passa. Passa o pedido de chave pelo canal de controle junto com um ritmo de saída em quem transmite, e é isso que a N6 deve implementar. A causa das travadas é a janela de NACK do `str0m` (100 números de sequência), menor que a rajada de uma chave sem ritmo.

**Onda 3 — com o produto (no fim deste documento):**
- **(1)** A página no WebKit decodifica a tela do app em OpenH264 com CABAC (`avc1.640c1f`), sem trocar o perfil.
- **(3)** O `not_found_track_error` não prende a sessão, se a oferta da recusa for respondida antes de qualquer outra chamada.
- **(4)** A pausa da voz do WebKit ao assinar uma tela vai até 1063 ms.
- **(2)** Com o produto, a 3% aleatória a nuvem empata com o caminho de hoje (1 travada de 0,2 s contra 0), e em rajadas não passa (11 travadas contra 3). A nuvem manda 2,6× menos banda.
- **Defeitos achados:**
  - a tela do VideoToolbox não se decifra na página (N12);
  - a abertura de uma tela que começa cedo demais se perde;
  - a colisão de ofertas da página falha na Cloudflare (N11).

## Conclusão

1. **A cifra passa pela Cloudflare** depois de um ajuste no `bytes_em_claro` da N3 (abaixo, «Para a N3»). Passa no `str0m` (0 quadro indecifrável) e no Chromium e no WebKit (~28–29 quadros/s, 0 falha de decifração, 0 travada sem perda). A voz Opus, cifrada inteira, passa em todos os casos.
2. **O quadro inteiro cifrado não passa em lugar nenhum.** Com só o cabeçalho da unidade NAL em claro (a regra antiga da N3), passa no `str0m` mas não nos navegadores. O desempacotador deles lê o começo do cabeçalho da fatia antes da transformação que decifra. Com esse começo em claro (1 ou 2 bytes, até o `pic_parameter_set_id`), passa tudo. O ajuste está no commit `9e0ee4d8`, feito com o aval do coordenador.
3. **O atraso a mais fica bem abaixo do teto.** No `str0m`, pela forma N3, o quadro custa +21 ms a 0% e +58 ms a 3%, e a voz +20 ms. Nos navegadores, +22 ms no quadro e +15 ms na voz. O teto é 100 ms na tela e 50 ms na voz.
4. **A 3% de perda, o caminho pela Cloudflare trava mais que o de hoje:** na forma N3, 3 travadas e 9,3 s parados em 60 s, contra 1 travada e 5,4 s; na clara, 2 e 16,1 s, contra 0. Cinco das seis rodadas pela Cloudflare travaram, contra uma de seis hoje. A causa medida: pela Cloudflare, só **24%** dos pedidos de quadro-chave (PLI) de quem assiste chegam a quem transmite (31 de 130), contra 100% hoje (35 de 35). Com o teto de retransmissão do `str0m`, uma chave perdida fica sem reposição por segundos. **É o critério (c).**
5. **Sete achados da API e do `str0m` com a Cloudflare**, que o SFU de teste não mostra, viram trabalho do produto. O maior: o `str0m` 0.24.1 não lê os candidatos ICE da Cloudflare (ver «Achados da Cloudflare»).
6. **O SFU de teste nunca leu nada.** Nem a marca dentro de cada quadro nem o enchimento da voz aparecem nas cargas que ele viu. Na forma clara, aparecem.

## O critério de parada do desenho

O desenho volta ao dono se (a) a cifra não passar pelo SFU, (b) o atraso mediano a mais, contra o caminho de hoje na mesma rede, passar de **100 ms na tela ou 50 ms na voz**, ou (c) as travadas a 3% de perda forem piores que as de hoje.

- **(a) A cifra passa pelo SFU: passa**, na Cloudflare e no SFU de teste, no `str0m` e nos dois navegadores, com o `bytes_em_claro` ajustado.
- **(b) O atraso mediano a mais: dentro do teto.** No `str0m`, pela forma N3: tela +21,1 ms a 0% (12,4 → 33,5) e +58,4 ms a 3% (35,6 → 94,0); voz +19,7 ms (0,4 → 20,1) e +20,1 ms. Nos navegadores, só a 0%: tela +22 ms, voz +15 a +16 ms.
- **(c) As travadas a 3%: piores que as de hoje. DISPAROU.** Pelo `str0m`, em 3 rodadas de 20 s: na forma N3, 3 travadas e 9,3 s parados, contra 1 e 5,4 s hoje; na clara, 2 e 16,1 s, contra 0. A causa e o que a mudaria estão em «Por que trava mais». Ela vale para qualquer SFU que não repasse cada PLI, e não para a cifra.

## Para a N3

- **Na Cloudflare:** a forma exata da N3 **com** o ajuste abaixo passa no `str0m` (1797/1800 quadros, 0 indecifrável, sem perda) e nos dois navegadores (~28–29 quadros/s, 0 falha). **Sem** o ajuste (a regra de antes, `n3-antiga`), passa no `str0m` e não nos navegadores: menos de 1 quadro/s.
- **O que fica em claro no H.264** (o `bytes_em_claro` de `seele_proto::cifra_de_midia`, ajustado nesta parte com o aval do coordenador, commit `9e0ee4d8`): tudo até o cabeçalho da primeira unidade NAL de fatia (tipos 1 a 5), inclusive — os códigos de início, o SPS, o PPS e o SEI de antes dela —, **e o começo do cabeçalho da fatia até o `pic_parameter_set_id`** (`first_mb_in_slice`, `slice_type`, `pic_parameter_set_id`, em Exp-Golomb, 7.3.3 do H.264, pulando o `03` da prevenção de emulação), estendido até um byte que não é zero. Na prática, 1 ou 2 bytes depois do cabeçalho da unidade: `0x9a` numa fatia P do OpenH264, `0x88 0x84` numa IDR com `slice_type` 7.
- **Por quê:** o desempacotador H.264 do Chromium (151) e do WebKit (26.5) lê o começo do cabeçalho da fatia **antes** da `RTCRtpScriptTransform` de quem assiste. Com só o byte do cabeçalho da unidade em claro (a regra de antes), cerca de metade dos quadros não chega à transformação e quase nada decodifica (1 a 9 quadros apresentados em 5 s, contra ~140), no caminho direto e pelo SFU; com o cabeçalho da unidade e mais 1 byte, ou mais, passa tudo (tabela abaixo). O `str0m` não olha dentro da fatia, e passa com qualquer uma das formas NAL.
- **O que esses bytes dizem:** que a primeira fatia começa no macrobloco 0, se é I ou P, e o número do PPS (quase sempre 0). Nada da imagem. O SPS e o PPS (resolução, perfil) já estavam em claro.
- **Por que «até um byte que não é zero»:** a prevenção de emulação da parte cifrada começa contando do zero; um claro terminado em `00` seguido de uma cifra que começa em `00 01` formaria um código de início.
- **A regra só lê bytes que ficam em claro**, então quem recebe acha o mesmo número no quadro cifrado. A única exceção é um cabeçalho de fatia cortado pelo fim do quadro (H.264 inválido): quem recebe lê cifra onde quem mandou não tinha nada, e o quadro não decifra. O proptest pula esse caso; nos outros, o mesmo número dos dois lados e nenhum código de início depois do claro continuam provados.
- **O cabeçalho que funcionou:** os 9 bytes no fim (época u8, contador u64), depois da etiqueta de 16, como a N3 já fazia. Nenhum SFU, nenhum empacotador e nenhum navegador reclamou do tamanho nem da posição.
- **O AAD não mudou nesta prova:** o SPS e o PPS dentro dele passaram nos dois navegadores e no `str0m`, porque o OpenH264 manda o SPS com VUI. **Depois (N12, ADR 0075):** o SPS do VideoToolbox vem sem VUI, o libwebrtc o reescreve na chegada, e o SPS saiu do AAD. (A prova chegou a tirá-los na sua cifra descartável por precaução — um empacotador que reescrevesse o VUI do SPS derrubaria todo quadro-chave —, e não foi preciso.)
- **O quadro inteiro cifrado não passa em lugar nenhum:** no `str0m`, o empacotador corta pelo primeiro byte (que vira um tipo de NAL sorteado: SPS, PPS, AUD e enchimento são guardados ou jogados fora, STAP-A e FU-A viram lixo, e o bit F se perde no FU-A); nos navegadores, nenhum quadro chega à transformação de quem assiste.
- **A prevenção de emulação é obrigatória** (a N3 já fazia): sem ela, o contador do rodapé em 1 (`… 00 00 00 01`) já é um código de início, e o empacotador corta o quadro (teste `o_que_foi_cifrado_nunca_forma_um_comeco_de_nal` do exemplo).
- **Um remetente por faixa** (o contrato da N3) foi o que a prova usou com a cifra de verdade: vídeo e voz de quem transmite com remetentes diferentes, cada um com o seu contador. A cifra descartável da prova usava um remetente só com **um** contador para as duas faixas, o que também é seguro; dois contadores sob o mesmo remetente é que repetiriam o nonce.

## Como rodar

```text
# o str0m: o caminho de hoje (quem transmite → anfitrião → quem assiste) e o SFU de teste da N2
cargo run -p seele-enlace --example prova_da_nuvem -- --caminhos hoje,teste \
    [--formas claro,inteiro,nal2,n3] [--perdas 0,0.03] [--rodadas 3] [--segundos 20]

# com a Cloudflare (a credencial só do ambiente; nunca impressa nem gravada)
set -a; . ~/.seele-prova-nuvem.env; set +a
cargo run -p seele-enlace --example prova_da_nuvem -- --caminhos hoje,nuvem
cargo run -p seele-enlace --example prova_da_nuvem -- --conferir-api

# o navegador (Chromium e WebKit)
PLAYWRIGHT=…/node_modules/playwright node apps/seele-app/bancada/prova-da-nuvem.cjs --sfu-de-teste
PLAYWRIGHT=… SEELE_CF_SFU_APP_ID=… SEELE_CF_SFU_SEGREDO=… node apps/seele-app/bancada/prova-da-nuvem.cjs
```

**O que a prova faz por causa da Cloudflare** (ver «Achados da Cloudflare»):
- reescreve as extensões dos candidatos para o `str0m`;
- escolhe o IP local por IPv4;
- liga quem transmite e começa a mandar antes de quem assiste assinar, tentando de novo, numa sessão nova, enquanto a resposta for `not_found_track_error` ou `empty_track_error`;
- espera até 20 s por resposta.

**Sem `--release`:** a feature `turn-de-teste`, que a dev-dependency do próprio `seele-enlace` liga, tem um `compile_error!` contra build otimizado. O perfil de desenvolvimento do workspace já compila o `str0m`, o AES-GCM e o DTLS com `opt-level = 3`. (O mesmo vale hoje para `rtp_sob_perda` e `tela_sob_perda`, que os comentários deles ainda mandam rodar com `--release`.)

## O banco

### No `str0m` (`crates/seele-enlace/examples/prova_da_nuvem.rs`)

- **O caminho de hoje:** quem transmite → o anfitrião → quem assiste, quatro `Rtc` do `str0m` em 127.0.0.1. O anfitrião recebe o quadro inteiro e o reescreve a quem assiste (o repasse quadro a quadro do ADR 0067); os pedidos de quadro-chave de quem assiste vão a quem transmite. Com cifra, ele repassa a cifra.
- **A nuvem:** quem transmite abre uma sessão no SFU e publica as duas faixas (`sessions/new`, `tracks/new` com a oferta do `str0m`); quem assiste abre outra e assina (`tracks/new` com `location: remote`, a oferta do SFU, a resposta do `str0m` em `renegotiate`). Os nomes das faixas são aleatórios. O SFU é o de teste da N2 (`SfuDeTeste`, repasse de RTP pacote a pacote) ou a Cloudflare.
- **A perda:** nos dois enlaces de fora (o de quem transmite e o de quem assiste), nos dois sentidos, só nos datagramas RTP e RTCP (ICE e DTLS passam sempre). É a mesma nos dois caminhos: o enlace de casa de cada um.
- **A carga:** H.264 de mentira, 30 quadros/s, deltas de 20 KiB e chave de 120 KiB (≈ 4,9 Mbps, a tela de jogo do desenho), com o número do quadro e o instante da captura dentro; a voz, 50 pacotes/s de 120 bytes. Sem estimativa de banda (taxa fixa, igual nos dois caminhos). Espera pela retransmissão de 500 ms, a do produto.
- **O decodificador de mentira** é o de `rtp_sob_perda.rs`: um delta só é exibível se a cadeia desde a última chave chegou inteira; quebrada, pede chave (PLI) e repete a cada 300 ms. **Travada** = intervalo de mais de 200 ms sem quadro exibível (as bordas da janela contam).
- **Atraso** = da captura até o quadro sair do `str0m` de quem assiste decifrado e exibível, no relógio do processo, sem buffer de reprodução.

### No navegador (`apps/seele-app/bancada/prova-da-nuvem.cjs`)

- Duas páginas no mesmo navegador: quem transmite (um `<canvas>` 1280×720 animado em `captureStream(30)`, H.264 preferido, teto de 4 Mbps; um oscilador do WebAudio como voz) e quem assiste (um `<video>`). O codificador é o do navegador: o OpenH264 no Chromium, o da Apple no WebKit.
- A cifra roda num worker da `RTCRtpScriptTransform`, em WebCrypto, com o **mesmo formato** da cifra em Rust (a forma `n3` copia `seele_proto::cifra_de_midia` byte a byte: AAD, rodapé, prevenção de emulação, `0x80`, um remetente por faixa).
- **Atraso** = do quadro codificado sair da transformação de quem transmite até entrar decifrado na de quem assiste (o instante vai dentro da cifra). **Travada** = mais de 200 ms entre quadros apresentados (`requestVideoFrameCallback`).
- Sem perda simulada: o navegador não deixa pôr perda no caminho dele sem uma rede de mentira, e a comparação sob perda é a do `str0m`.

## A cifra passa? (o que cada forma faz)

### No `str0m`

Sem perda, uma rodada de 10 s (`--formas inteiro,nal1`). «NAL» aqui é `nal1`, só o cabeçalho da unidade em claro: o `str0m` não olha dentro da fatia, e passa.

| caminho | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | inteiro | 0,0% | 0/301 | 262 | — | — | 1 | 10000,6 | 0,0% | 0,7 | 10,6 |
| SFU de teste (N2) | inteiro | 0,0% | 0/300 | 266 | — | — | 1 | 10002,2 | 0,0% | 1,9 | 10,4 |
| hoje (anfitrião) | NAL | 0,0% | 300/301 | 0 | 10,8 | 13,0 | 0 | 0,0 | 0,0% | 0,5 | 8,0 |
| SFU de teste (N2) | NAL | 0,0% | 300/300 | 0 | 12,8 | 15,6 | 0 | 0,0 | 0,0% | 1,7 | 9,0 |

«Indecifráveis» na forma inteira: o `str0m` entrega um quadro, mas não o que saiu (o empacotador cortou pelo primeiro byte cifrado), e a etiqueta recusa. A voz vai inteira cifrada nas duas formas e passa.

A forma exata da N3 (`n3`, com a cifra de verdade, `seele_proto::cifra_de_midia`, e o `bytes_em_claro` ajustado) passa nos dois caminhos com 0 indecifrável; ver a tabela de «Atraso e travadas».

### No navegador

Janela de 15 s depois de 3 s, uma rodada por célula. «SFU de teste» é o da N2. `nalN`: a cifra descartável da prova com N bytes da fatia em claro (o cabeçalho da unidade conta como 1); `n3-antiga`: a forma da N3 com o `bytes_em_claro` de antes; `n3`: a forma da N3 com o ajuste. «Decifrados/saídos»: quadros que a transformação de quem assiste decifrou, sobre os que a de quem transmite cifrou (a diferença de poucos quadros nas formas que passam é a borda da janela). «Imagem»: a resolução que chegou (o codificador escolhe). O atraso do WebKit tem resolução de 1 ms (o relógio dele).

| motor | caminho | forma | apresentados | decifrados/saídos | falhas | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | freezeCount | PLI | voz decifrada | falhas da voz | voz mediana (ms) | voz p95 (ms) | imagem | kbps |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| chromium | direto | claro | 427 (28,5/s) | 514/506 | 0 | 9,8 | 16,9 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 0,3 | 0,6 | 960×540 | 1510 |
| chromium | SFU de teste | claro | 422 (28,1/s) | 506/509 | 0 | 12,7 | 20,9 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 1,6 | 2,7 | 1280×720 | 2003 |
| chromium | direto | inteiro | 0 (0,0/s) | 0/505 | 0 | — | — | 1 | 15009,6 | 0 | 39 | 50,0/s | 0 | 0,4 | 0,5 | — | 0 |
| chromium | SFU de teste | inteiro | 0 (0,0/s) | 0/509 | 0 | — | — | 1 | 15001,7 | 0 | 40 | 50,0/s | 0 | 2,2 | 10,3 | — | 0 |
| chromium | direto | nal1 | 18 (1,2/s) | 282/504 | 0 | 10,1 | 18,2 | 9 | 14619,5 | 1 | 4 | 50,0/s | 0 | 0,2 | 0,4 | 1280×720 | 1994 |
| chromium | SFU de teste | nal1 | 16 (1,1/s) | 271/512 | 0 | 13,1 | 21,1 | 8 | 14694,6 | 4 | 7 | 50,0/s | 0 | 1,7 | 3,4 | 1280×720 | 2021 |
| chromium | direto | nal2 | 430 (28,7/s) | 508/505 | 0 | 10,5 | 18,5 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 0,2 | 0,6 | 1280×720 | 2008 |
| chromium | SFU de teste | nal2 | 422 (28,1/s) | 500/504 | 0 | 13,2 | 21,1 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 1,6 | 3,2 | 1280×720 | 1984 |
| chromium | direto | n3-antiga | 13 (0,9/s) | 254/502 | 0 | 11,0 | 17,8 | 7 | 14608,8 | 0 | 5 | 50,0/s | 0 | 0,2 | 0,6 | 1280×720 | 1978 |
| chromium | SFU de teste | n3-antiga | 12 (0,8/s) | 246/512 | 0 | 13,2 | 20,5 | 6 | 14737,6 | 0 | 7 | 50,0/s | 0 | 1,6 | 3,8 | 1280×720 | 2021 |
| chromium | direto | n3 | 428 (28,5/s) | 509/506 | 0 | 10,3 | 18,1 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 0,3 | 0,6 | 1280×720 | 1923 |
| chromium | SFU de teste | n3 | 424 (28,3/s) | 505/508 | 0 | 13,2 | 21,5 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 1,6 | 3,3 | 1280×720 | 1935 |
| webkit | direto | claro | 415 (27,7/s) | 491/494 | 0 | 1,0 | 1,0 | 0 | 0,0 | 0 | 0 | 49,5/s | 0 | 0,0 | 1,0 | 1280×720 | 1145 |
| webkit | SFU de teste | claro | 415 (27,7/s) | 494/496 | 0 | 6,0 | 11,0 | 0 | 0,0 | 0 | 0 | 49,5/s | 0 | 3,0 | 6,0 | 1280×720 | 1710 |
| webkit | direto | inteiro | 0 (0,0/s) | 0/495 | 0 | — | — | 1 | 15003,0 | 0 | 41 | 50,5/s | 0 | 1,0 | 1,0 | — | 0 |
| webkit | SFU de teste | inteiro | 0 (0,0/s) | 0/489 | 0 | — | — | 1 | 15004,0 | 0 | 41 | 49,7/s | 0 | 2,0 | 3,0 | — | 0 |
| webkit | direto | nal1 | 6 (0,4/s) | 174/495 | 0 | 2,0 | 3,0 | 5 | 14937,0 | 0 | 6 | 50,5/s | 0 | 1,0 | 1,0 | 1280×720 | 1149 |
| webkit | SFU de teste | nal1 | 14 (0,9/s) | 206/496 | 0 | 8,0 | 12,0 | 6 | 14704,0 | 0 | 5 | 49,6/s | 0 | 3,0 | 6,0 | 1280×720 | 1709 |
| webkit | direto | nal2 | 415 (27,7/s) | 492/494 | 0 | 1,0 | 2,0 | 0 | 0,0 | 0 | 0 | 49,6/s | 0 | 1,0 | 1,0 | 1280×720 | 1152 |
| webkit | SFU de teste | nal2 | 415 (27,7/s) | 493/495 | 0 | 6,0 | 10,0 | 0 | 0,0 | 0 | 0 | 49,6/s | 0 | 2,0 | 5,0 | 1280×720 | 1976 |
| webkit | direto | n3-antiga | 11 (0,7/s) | 264/496 | 0 | 1,0 | 3,0 | 7 | 14836,0 | 0 | 4 | 50,5/s | 0 | 1,0 | 2,0 | 1280×720 | 1149 |
| webkit | SFU de teste | n3-antiga | 6 (0,4/s) | 231/496 | 0 | 6,0 | 11,0 | 6 | 14971,0 | 0 | 5 | 49,6/s | 0 | 2,0 | 4,0 | 1280×720 | 1703 |
| webkit | direto | n3 | 416 (27,7/s) | 491/495 | 0 | 1,0 | 2,0 | 0 | 0,0 | 0 | 0 | 49,5/s | 0 | 0,0 | 1,0 | 1280×720 | 1148 |
| webkit | SFU de teste | n3 | 414 (27,6/s) | 493/496 | 0 | 7,0 | 11,0 | 0 | 0,0 | 0 | 0 | 49,5/s | 0 | 3,0 | 5,0 | 1280×720 | 1711 |

Nas formas que não passam, a decifração nunca falha (0 «falhas»): os quadros que não passam **não chegam** à transformação de quem assiste. Por isso a causa é o desempacotador, antes dela, e não a cifra.

## Atraso e travadas

### Local, no `str0m`: o caminho de hoje × o SFU de teste

3 rodadas de 20 s depois de 3 s, as latências das três juntas; travadas e congelado somados nas três (60 s por linha).

| caminho | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SFU de teste (N2) | N3 | 0,0% | 1799/1799 | 0 | 12,5 | 17,1 | 0 | 0,0 | 0,0% | 1,8 | 9,5 |
| SFU de teste (N2) | N3 | 3,0% | 1798/1800 | 0 | 42,7 | 76,4 | 0 | 0,0 | 6,2% | 1,6 | 8,1 |
| SFU de teste (N2) | claro | 0,0% | 1800/1803 | 0 | 9,8 | 14,6 | 0 | 0,0 | 0,0% | 1,7 | 10,5 |
| SFU de teste (N2) | claro | 3,0% | 1799/1802 | 0 | 43,2 | 77,9 | 1 | 525,9 | 6,7% | 1,8 | 10,3 |
| hoje (anfitrião) | N3 | 0,0% | 1800/1800 | 0 | 11,2 | 14,7 | 0 | 0,0 | 0,0% | 0,3 | 8,2 |
| hoje (anfitrião) | N3 | 3,0% | 1645/1798 | 0 | 33,5 | 83,3 | 1 | 5492,7 | 6,8% | 0,3 | 7,8 |
| hoje (anfitrião) | claro | 0,0% | 1800/1800 | 0 | 8,2 | 14,2 | 0 | 0,0 | 0,0% | 0,4 | 9,2 |
| hoje (anfitrião) | claro | 3,0% | 1732/1802 | 0 | 31,0 | 85,5 | 3 | 3554,9 | 5,5% | 0,4 | 8,4 |

- **Sem perda**, pela forma da N3: o quadro 11,2 → 12,5 ms de mediana (+1,3), a voz 0,3 → 1,8 ms.
- **A 3%**, pela forma da N3: o quadro 33,5 → 42,7 ms (+9,2; o p95 cai de 83 para 76), a voz 0,3 → 1,6 ms. Travadas: **1 (5,5 s congelados) no caminho de hoje, 0 pelo SFU**. Na forma clara: 3 (3,6 s) × 1 (0,5 s).
- As travadas do caminho de hoje são as chaves de 120 KiB que não se completam (o teto de retransmissão do `str0m`, ver «O que ficou de fora»). O anfitrião de hoje desempacota e reempacota o quadro, com o mesmo teto no reenvio; o SFU de teste repassa pacote a pacote, e quem assiste pede a retransmissão a ele.
- **Isto não é a Cloudflare:** o SFU de teste está na mesma máquina. Mede o custo do salto e da cifra, não o da distância até a borda da Cloudflare.

### Local, no navegador: o caminho direto × o SFU de teste

Da tabela acima, forma `n3`: no Chromium, o quadro 10,3 → 13,2 ms e a voz 0,3 → 1,6 ms; no WebKit, 1 → 7 ms e 0 → 3 ms. Nenhuma travada em nenhum dos dois caminhos. (O «direto» do navegador é página com página, sem anfitrião: é o piso, e não o caminho de hoje do produto, que passa por quem hospeda.)

### Na Cloudflare, no `str0m`: o caminho de hoje × a Cloudflare

São 3 rodadas de 20 s, depois de 3 s de aquecimento. As latências juntam as três rodadas; as travadas e o tempo parado são a soma delas (60 s por linha). As duas pontas estão na mesma máquina, com casa e Wi-Fi de verdade até a borda da Cloudflare. Como os dois lados usam o mesmo enlace, o «a mais» inclui a ida e a volta até a borda.

| caminho | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | N3 | 0,0% | 1800/1800 | 0 | 12,4 | 14,9 | 0 | 0,0 | 0,0% | 0,4 | 9,0 |
| hoje (anfitrião) | N3 | 3,0% | 1654/1797 | 0 | 35,6 | 87,7 | 1 | 5394,7 | 6,2% | 0,5 | 9,1 |
| hoje (anfitrião) | claro | 0,0% | 1800/1803 | 0 | 11,7 | 16,5 | 0 | 0,0 | 0,0% | 0,5 | 10,6 |
| hoje (anfitrião) | claro | 3,0% | 1800/1803 | 0 | 33,2 | 84,1 | 0 | 0,0 | 6,1% | 0,5 | 9,9 |
| nuvem (Cloudflare) | N3 | 0,0% | 1797/1800 | 0 | 33,5 | 37,8 | 0 | 0,0 | 0,0% | 20,1 | 30,7 |
| nuvem (Cloudflare) | N3 | 3,0% | 1521/1798 | 0 | 94,0 | 137,9 | 3 | 9329,7 | 6,3% | 20,6 | 32,2 |
| nuvem (Cloudflare) | claro | 0,0% | 1782/1800 | 0 | 30,8 | 33,8 | 1 | 653,9 | 0,1% | 19,1 | 30,8 |
| nuvem (Cloudflare) | claro | 3,0% | 1344/1800 | 0 | 85,4 | 136,9 | 2 | 16076,0 | 6,2% | 19,7 | 30,6 |

As formas que não passam, numa rodada de 10 s sem perda:

| caminho | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| nuvem (Cloudflare) | inteiro | 0,0% | 0/300 | 246 | — | — | 1 | 10001,0 | 0,0% | 19,2 | 31,0 |
| nuvem (Cloudflare) | NAL | 0,0% | 300/301 | 0 | 34,0 | 42,0 | 0 | 0,0 | 0,0% | 21,7 | 32,1 |

### Por que trava mais

Cada rodada imprime, depois da tabela, quantas vezes a cadeia de quadros quebrou e quantos pedidos de quadro-chave (PLI) quem assiste fez e quantos chegaram a quem transmite. A 3% de perda:

| caminho | forma | rodadas com travada | PLI feitos → chegaram |
|---|---|---|---|
| hoje | claro | 0 de 3 | 4 → 4 |
| hoje | N3 | 1 de 3 | 31 → 31 |
| Cloudflare | claro | 2 de 3 | 73 → 17 |
| Cloudflare | N3 | 3 de 3 | 57 → 14 |

- **A Cloudflare não repassa cada PLI:** só um em cada quatro chega a quem transmite. O anfitrião de hoje repassa todos. Quem assiste repete o pedido a cada 300 ms, e o pedido só se cumpre quando um deles passa (e só se passaram 300 ms desde a última chave). Ao que parece, a Cloudflare junta ou limita os PLI de quem assiste. A documentação não diz.
- **O que quebra a cadeia é a chave de 120 KiB.** A 3% de perda nos dois enlaces, uma chave de ~90 pacotes quase sempre perde algum. O `str0m` limita a retransmissão a 15% do que mandou no último segundo (`DEFAULT_RTX_RATIO_CAP`), e a chave fica incompleta (ver «O que ficou de fora»). Hoje, o pedido de chave seguinte chega logo; pela Cloudflare, demora segundos.
- **Sem perda, a Cloudflare não trava:** 0 travadas na forma N3. A forma clara teve 1 travada de 0,65 s, em 60 s.
- **O que poderia mudar o resultado**, a medir pela N5 e pela N6, e não por esta parte:
  - quem transmite manda uma chave periódica (a cada 2–3 s), sem depender do PLI;
  - chaves menores, ou fatiadas;
  - um teto de retransmissão maior no `str0m` para o vídeo;
  - o FIR, ou o canal de dados da sessão, para pedir a chave fora do caminho que a Cloudflare filtra.

  O critério é do desenho, e quem decide é o dono.

### Na Cloudflare, no navegador: o caminho direto × a Cloudflare

Sem perda simulada, 15 s depois de 3 s de aquecimento, uma rodada por célula. Nas formas que passam, a diferença entre «decifrados» e «saídos» na Cloudflare são os quadros que quem transmite mandou antes de quem assiste conseguir assinar (ver o achado 3).

| motor | caminho | forma | apresentados | decifrados/saídos | falhas | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | freezeCount | PLI | voz decifrada | falhas da voz | voz mediana (ms) | voz p95 (ms) | imagem | kbps |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| chromium | direto | claro | 439 (29,3/s) | 529/521 | 0 | 9,8 | 17,1 | 0 | 0,0 | 0 | 0 | 50,0/s | 0 | 0,4 | 0,7 | 1280×720 | 2049 |
| chromium | Cloudflare | claro | 441 (29,4/s) | 516/562 | 0 | 31,5 | 40,5 | 0 | 0,0 | 0 | 2 | 50,0/s | 0 | 15,8 | 21,4 | 1280×720 | 2656 |
| chromium | direto | inteiro | 0 (0,0/s) | 0/520 | 0 | — | — | 1 | 15001,2 | 0 | 40 | 50,0/s | 0 | 0,2 | 0,4 | — | 0 |
| chromium | Cloudflare | inteiro | 0 (0,0/s) | 0/645 | 0 | — | — | 1 | 15001,4 | 0 | 35 | 50,0/s | 0 | 14,9 | 19,6 | — | 0 |
| chromium | direto | nal1 | 6 (0,4/s) | 187/513 | 0 | 10,0 | 17,2 | 6 | 14961,0 | 0 | 10 | 50,0/s | 0 | 0,4 | 0,7 | 1280×720 | 2017 |
| chromium | Cloudflare | nal1 | 13 (0,9/s) | 194/554 | 0 | 30,2 | 39,1 | 6 | 14651,6 | 1 | 8 | 50,0/s | 0 | 14,9 | 21,1 | 1280×720 | 2588 |
| chromium | direto | n3-antiga | 11 (0,7/s) | 230/516 | 0 | 9,8 | 17,4 | 7 | 14827,9 | 1 | 7 | 50,1/s | 0 | 0,4 | 0,7 | 1280×720 | 2044 |
| chromium | Cloudflare | n3-antiga | 13 (0,9/s) | 239/548 | 0 | 33,0 | 41,4 | 7 | 14768,8 | 0 | 11 | 50,0/s | 0 | 16,8 | 22,7 | 1280×720 | 2558 |
| chromium | direto | n3 | 437 (29,1/s) | 519/516 | 0 | 9,7 | 17,1 | 0 | 0,0 | 0 | 0 | 50,1/s | 0 | 0,3 | 0,6 | 1280×720 | 2043 |
| chromium | Cloudflare | n3 | 437 (29,1/s) | 504/555 | 0 | 32,0 | 41,3 | 0 | 0,0 | 0 | 1 | 50,0/s | 0 | 16,0 | 22,6 | 1280×720 | 2600 |
| webkit | direto | claro | 414 (27,6/s) | 490/493 | 0 | 1,0 | 2,0 | 0 | 0,0 | 0 | 0 | 49,4/s | 0 | 1,0 | 1,0 | 1280×720 | 1146 |
| webkit | Cloudflare | claro | 416 (27,7/s) | 488/522 | 0 | 24,0 | 27,0 | 0 | 0,0 | 0 | 1 | 50,4/s | 0 | 16,0 | 22,0 | 1280×720 | 2504 |
| webkit | direto | inteiro | 0 (0,0/s) | 0/495 | 0 | — | — | 1 | 15005,0 | 0 | 41 | 50,5/s | 0 | 0,0 | 1,0 | — | 0 |
| webkit | Cloudflare | inteiro | 0 (0,0/s) | 0/613 | 0 | — | — | 1 | 15005,0 | 0 | 34 | 50,5/s | 0 | 16,0 | 21,0 | — | 0 |
| webkit | direto | nal1 | 5 (0,3/s) | 200/495 | 0 | 2,0 | 2,0 | 5 | 14953,0 | 0 | 6 | 50,5/s | 0 | 0,0 | 1,0 | 1280×720 | 1150 |
| webkit | Cloudflare | nal1 | 6 (0,4/s) | 192/519 | 0 | 23,0 | 27,0 | 5 | 14936,0 | 0 | 13 | 50,4/s | 0 | 15,0 | 21,0 | 1280×720 | 2466 |
| webkit | direto | n3-antiga | 12 (0,8/s) | 271/495 | 0 | 2,0 | 2,0 | 7 | 14804,0 | 0 | 4 | 50,5/s | 0 | 1,0 | 1,0 | 1280×720 | 1151 |
| webkit | Cloudflare | n3-antiga | 13 (0,9/s) | 257/524 | 0 | 24,0 | 28,0 | 6 | 14721,0 | 3 | 6 | 50,5/s | 0 | 16,0 | 22,0 | 1280×720 | 2494 |
| webkit | direto | n3 | 414 (27,6/s) | 492/495 | 0 | 1,0 | 2,0 | 0 | 0,0 | 0 | 0 | 50,5/s | 0 | 0,0 | 1,0 | 1280×720 | 1152 |
| webkit | Cloudflare | n3 | 415 (27,7/s) | 489/533 | 0 | 23,0 | 28,0 | 0 | 0,0 | 0 | 2 | 49,5/s | 0 | 15,0 | 21,0 | 1280×720 | 2561 |

- Pela forma `n3`: no Chromium, o quadro vai de 9,7 para 32,0 ms (+22,3) e a voz de 0,3 para 16,0 ms (+15,7); no WebKit, o quadro de 1 para 23 ms (+22) e a voz de 0 para 15 ms (+15). Nenhuma travada nos dois motores.
- `inteiro` não passa; `nal1` e `n3-antiga` dão menos de 1 quadro/s. É o mesmo resultado do SFU de teste.

## Para a N2 (o que ela pediu para conferir na Cloudflare)

Com `--conferir-api`, contra `https://rtc.live.cloudflare.com/v1` (02/12/2026):

1. **Segredo errado** no `sessions/new`: **HTTP 401**, corpo `{"errorCode":"unauthorized","errorDescription":"Invalid bearer token, please ensure the token is current and not expired"}`.
2. **Todas as mídias de quem assiste paradas: não acontece.** Quem assiste liga e recebe. Depois, um `tracks/close` com `force` das duas faixas dele responde `{"requiresImmediateRenegotiation":false,"tracks":[{"mid":"0"},{"mid":"1"}]}`. O `GET` da sessão continua listando as duas faixas, com `"status":"inactive"`. Assinar de novo devolve uma oferta com **quatro** mídias: as duas velhas continuam `sendonly`, não `port 0`, e há `a=group:BUNDLE 0 1 2 3`. O `str0m` aceita a oferta, e a mídia volta a chegar (20 de 20 pacotes conferidos).

## Achados da Cloudflare (para a N2, a N4, a N5, a N6 e a N7)

Nada disto aparece no SFU de teste, e cada item travou a prova até ser contornado no exemplo:

1. **O `str0m` 0.24.1 não lê os candidatos da Cloudflare.** Ela escreve `a=candidate:… typ host ufrag <u> generation 0`. O parser do `str0m` só aceita as extensões na ordem `generation`, `network-id`, `ufrag`, `network-cost`, e exige o fim da linha logo depois. Na ordem da Cloudflare, a linha inteira vira um atributo desconhecido. O `str0m` fica sem nenhum candidato remoto, não envia uma verificação sequer, e o ICE fica em `Checking` para sempre. A prova reescreve as extensões na ordem do `str0m` antes de entregar o SDP a ele (`candidatos_para_o_str0m`, com teste). **O produto precisa do mesmo**, ou de uma correção no `str0m`. O SFU de teste poderia escrever os candidatos na ordem da Cloudflare para pegar isso.
2. **Os candidatos ICE da Cloudflare são só IPv4 UDP** (dois, `typ host`), mas `rtc.live.cloudflare.com` resolve primeiro para IPv6. Um candidato local escolhido pela rota até a API sai IPv6 e não forma par com nenhum. A prova prefere IPv4.
3. **Só se assina uma faixa que já tem pacotes.** Com quem publica ainda ligando, a resposta é `not_found_track_error`; ligado e ainda sem mandar, é `empty_track_error`. As duas vêm com HTTP 200 e o erro **dentro** da faixa, em `tracks[i].errorCode`, e não no topo da resposta. Uma vez que quem publica manda, a assinatura passou em menos de 1 s (753 ms na conferência). Quem assiste precisa esperar ou tentar de novo.
4. **A sessão de uma assinatura recusada não serve mais.** A próxima chamada responde 406 `invalid_session_description` ("The current signaling state is expecting a remote answer"). A nova tentativa precisa de uma sessão nova.
5. **O `tracks/new` de assinatura pode ficar parado por mais de 5 s** enquanto quem publica está ligando, antes de responder `empty_track_error`. O cliente HTTP da prova espera até 20 s.
6. **O `tracks/close` responde 425** (`session_error`, "Session is not ready yet. Please ensure the PeerConnection is connected") enquanto a conexão daquela sessão ainda não ligou.
7. As respostas trazem `a=ice-lite`. Na publicação, a Cloudflare escolhe o H.264 `profile-level-id=42e01f`, `packetization-mode=1`; na assinatura, a oferta lista vários tipos de carga de vídeo, com o H.264 primeiro.

## O que ficou de fora

- **Do `str0m` para o navegador e do navegador para o `str0m`** (o app transmitindo e a página assistindo): cada lado foi provado com ele mesmo; a ponte entre os dois é da N6 e da N7. A forma é a mesma byte a byte, então o que falta provar é o caminho, não a cifra.
- **A perda no navegador** (ver «O banco»).
- **O teto de retransmissão do `str0m`** (`DEFAULT_RTX_RATIO_CAP`, 15% dos bytes do último segundo, já descrito em `2026-11-10-rtp-sob-perda.md`): uma chave de 120 KiB a 3% de perda muitas vezes não se completa e a imagem fica parada até a próxima. Aparece igual na forma clara e na cifrada (5 rodadas de 10 s a 3%: 4 travadas e 3,3 s congelados na clara, 2 e 1,9 s na NAL), então não é da cifra; mas pesa nas travadas dos dois caminhos.
- Simulcast, a sala pessoal, as máquinas do SEELE (fora do plano).

---

# Rodada 2: as travadas sob perda (N1b)

**Data:** 2026-12-02 · **Ramo:** `feat/nv-prova-2` · **Plano:** parte N1b · **Exemplo:** `crates/seele-enlace/examples/prova_da_nuvem.rs`

**O que responde:** com que correções a tela pela Cloudflare, a 3% de perda, trava no máximo o que o caminho de hoje trava **como ele é** (contagem e tempo parado somado), sem passar de 100 ms a mais na tela e 50 ms a mais na voz, e sem a banda média passar de 20% acima da de hoje.

**Veredito: nenhuma das quatro combinações do plano passa. Passa o pedido de chave pelo controle junto com um ritmo de saída em quem transmite, correção que não estava na lista.** É ela que a N6 deve implementar (ver «Para a N6»). O ritmo sozinho chega perto e não passa. Medido na Cloudflare real, com a credencial do dono lida só do ambiente, nunca impressa nem gravada.

## Conclusão

1. **Nenhuma das quatro combinações do plano passa.** Em 5 rodadas de 20 s a 3% (100 s por linha), o caminho de hoje como ele é travou 1 vez (0,6 s). Pela Cloudflare: sem correção, 5 travadas e 24,1 s parados; com o pedido de chave pelo controle, 5 e 16,9 s; com o RTX sem teto, 5 e 31,3 s; com a chave a cada 2 s, 17 e 61,1 s; com as três juntas, 25 e 55,7 s.
2. **O pedido pelo controle faz o que promete e não basta.** Pela Cloudflare, chegam 100% dos pedidos de chave (89 de 89, contra 30 de 117 pelo PLI). Mas a chave pedida também quebra: o que falta não é o pedido, é a chave chegar inteira.
3. **A chave periódica piora tudo**, nos dois caminhos. O caminho de hoje vai de 1 travada para 22, e a Cloudflare de 5 para 17. Cada chave de 120 KiB é mais uma chance de quebrar a cadeia.
4. **A causa é a janela de NACK do `str0m` de quem recebe, e não o teto de RTX de quem manda.** O `str0m` só acompanha os últimos 100 números de sequência (`MAX_MISORDER`, em `register_nack.rs`), e manda NACK a cada 33 ms. Sem ritmo, uma chave de 120 KiB (cerca de 100 pacotes) sai numa rajada só. Quando o primeiro NACK sairia, um pacote perdido no começo dela já saiu da janela, e nunca é pedido. No *trace* do `str0m`, numa rodada de 10 s do caminho de hoje que travou, 116 pacotes saem da janela: 95 sem nenhum NACK, 21 com um. Por isso tirar o teto de RTX (correção 2) não muda nada: o pacote nem chega a ser pedido. A rodada 1 atribuía as travadas ao teto. Ele pesa menos do que se dizia, e a janela pesa mais.
5. **O ritmo de saída resolve a maior parte.** Um ritmo de 9 Mbit/s em quem manda vídeo espalha a chave em cerca de 110 ms, e o NACK alcança o que se perdeu. Pela Cloudflare, em 10 rodadas (dois lotes), o ritmo sozinho dá 5 travadas e 6,4 s parados, contra 18 e 116,8 s sem correção em 20 rodadas. No caminho de hoje, 1 travada de 0,2 s em 10 rodadas.
6. **O ritmo com o pedido pelo controle passa no critério.** Em cada um dos dois lotes em que rodou, travou menos que o caminho de hoje como ele é, no mesmo lote: 2 travadas e 2,5 s contra 3 e 4,6 s; 2 e 1,7 s contra 3 e 16,1 s. Também trava menos que o caminho de hoje somado nos quatro lotes: 2,0 travadas e 2,1 s por 100 s, contra 2,3 e 6,7 s. Atraso a mais de +65 a +66 ms no quadro e +20 ms na voz; banda igual à de hoje ou menor. O ritmo sozinho passa num lote e não no outro (4 travadas contra 2), e no total perde em contagem (2,5 por 100 s contra 2,3). O pedido pelo controle cobre o que o ritmo deixa: pela Cloudflare, mesmo com ritmo, só metade dos PLI chega (19 de 37 nos dois lotes de ritmo sozinho; 45 de 45 com o controle).
7. **O produto já tem ritmo, e a bancada não tinha.** O `midia::configurar` do enlace liga a estimativa de banda, e o `str0m` ritma a 1,1 × a estimativa. A bancada da rodada 1, e a do `rtp_sob_perda`, não ligam a estimativa (taxa fixa), e por isso não têm ritmo. Logo, a rodada 1 media a nuvem num pior caso que o produto não tem. Mas o ritmo do produto acompanha a estimativa: num enlace rápido, a estimativa alta deixa a chave sair de novo em rajada (ver «Para a N6»).

## O critério

A tela pela Cloudflare, com a melhor combinação, trava **no máximo** o mesmo que o caminho de hoje **como ele é** (contagem e duração somada), sem passar de 100 ms a mais na tela e 50 ms na voz (a mediana, contra o caminho de hoje), e sem a banda média passar de 20% acima da de hoje.

O caminho de hoje como ele é varia muito de lote para lote: 1 travada e 0,6 s, 3 e 4,6 s, 2 e 5,4 s, 3 e 16,1 s, sempre em 100 s. Por isso a comparação vale dentro de cada lote (as mesmas sementes de perda, minutos de diferença) e também contra os quatro lotes somados.

| combinação, pela Cloudflare | travadas (no lote → hoje no lote) | parado (no lote → hoje no lote) | por 100 s, somado (hoje: 2,3 e 6,7 s) | quadro a mais | voz a mais | banda contra hoje | passa? |
|---|---|---|---|---|---|---|---|
| nenhuma | 5 → 1; 5 → 3; 4 → 2; 4 → 3 | 24,1 → 0,6; 35,8 → 4,6; 9,8 → 5,4; 47,1 → 16,1 s | 4,5 e 29,2 s | +59 a +61 ms | +20 ms | +0 a +3% | não |
| controle | 5 → 1 | 16,9 → 0,6 s | 5,0 e 16,9 s | +60 ms | +20 ms | +5% | não |
| RTX sem teto | 5 → 1 | 31,3 → 0,6 s | 5,0 e 31,3 s | +59 ms | +20 ms | +4% | não |
| chave a cada 2 s | 17 → 1 | 61,1 → 0,6 s | 17 e 61,1 s | +60 ms | +20 ms | +11% | não |
| as três | 25 → 1 | 55,7 → 0,6 s | 25 e 55,7 s | +62 ms | +20 ms | +17% | não |
| ritmo (fora do plano) | 1 → 3; 4 → 2 | 0,8 → 4,6; 5,5 → 5,4 s | 2,5 e 3,2 s | +65 a +68 ms | +20 ms | 0% | não (contagem) |
| **controle + ritmo** | **2 → 3; 2 → 3** | **2,5 → 4,6; 1,7 → 16,1 s** | **2,0 e 2,1 s** | **+65 a +66 ms** | **+20 ms** | **+0,4% e −3%** | **sim** |
| controle + RTX sem teto + ritmo | 3 → 3 | 2,4 → 4,6 s | 3,0 e 2,4 s | +64 ms | +20 ms | 0% | empata (um lote só) |

«Banda contra hoje»: o que sai de quem transmite, na média, contra o caminho de hoje sem correção no mesmo lote. O que chega a quem assiste fica igual ou menor em todas as linhas. O atraso a mais é a mediana do quadro e da voz contra a do caminho de hoje sem correção no mesmo lote.

**Com que confiança:** são 2 travadas contra 3 em cada lote, 10 rodadas da combinação e 20 do caminho de hoje. Isso separa com folga o que piora muito (as do plano, o sem correção) e mostra que controle + ritmo fica no nível do caminho de hoje ou abaixo. Não prova que ele é melhor. O critério pede «no máximo o mesmo», e é isso que foi medido.

## As correções no banco

Tudo pelo `str0m`, forma N3 (a cifra de verdade), 3% de perda nos dois enlaces de fora, com a mesma carga e o mesmo decodificador de mentira da rodada 1 (chave de 120 KiB, deltas de 20 KiB, 30 quadros/s; travada = mais de 200 ms sem quadro exibível). A rodada 1 usou 3 rodadas; esta, 5 rodadas de 20 s por célula, depois de 3 s de aquecimento. A banda é o que saiu do enlace de quem transmite (antes da perda) e o que chegou ao de quem assiste, em kbit/s, na média das rodadas.

1. **O pedido de chave pelo controle** (`--correcoes controle`). O produto pede a chave assim hoje (ADR 0067 §4). Quem assiste manda o PLI pela perna dele a quem hospeda, e quem hospeda manda `KeyFrameRequested` pelo canal de controle a quem transmite. Com a nuvem, a perna de quem assiste vai à Cloudflare, e o pedido tem de ir pelo controle desde quem assiste. A bancada imita esse caminho, no lugar do PLI, com dois saltos (quem assiste → quem hospeda → quem transmite). Cada salto leva 25 ms de ida (50 ms de ida e volta até quem hospeda) e roda sobre um fluxo confiável. Cada tentativa some com a perda da medida, e a seguinte sai 100 ms depois (o PTO de um QUIC com essa ida e volta). Quem transmite trata o pedido como um PLI: chave, se a última saiu há mais de 300 ms.
2. **Mais retransmissão** (`--correcoes rtx --teto-rtx sem`). O teto de RTX do `str0m` (`DEFAULT_RTX_RATIO_CAP`, 15% dos bytes do último segundo) é tirado do vídeo de quem manda: quem transmite e, no caminho de hoje, quem hospeda. É o `StreamTx::set_rtx_cache` pela `direct_api`, com o mesmo cache. Uma rodada exploratória com teto de 50% deu o mesmo que sem teto.
3. **A chave periódica** (`--correcoes periodica`), a cada 2 s contados da última chave, pedida ou não, como o GOP de um codificador.
   - **A renovação intra gradual não foi medida: os codificadores do produto não a oferecem.** O OpenH264 (`shiguredo_openh264`, o padrão e a reserva) não tem o parâmetro. O VideoToolbox do macOS não tem chave de propriedade para isso (`objc2-video-toolbox` 0.3.2: só `MaxKeyFrameInterval`). Só o Media Foundation tem um `CODECAPI_AVEncVideoGradualIntraRefresh`, opcional, que só alguns codificadores de hardware respeitam. Não serve de requisito para a N6.
4. **As três juntas** (`--correcoes controle+rtx+periodica`).
5. **Fora do plano: o ritmo de saída** (`--correcoes ritmo --ritmo-kbps 9000`). É um balde de fichas na saída do socket de quem manda vídeo, a 9 Mbit/s, com 5 ms de folga, em que os datagramas pequenos (voz, RTCP, ICE) furam a fila, como a voz no ritmo do `str0m`. O valor: o produto põe o vídeo a 60% do caminho estimado e ritma a 1,1 × a estimativa, o que dá cerca de 1,8 × a carga (4,9 Mbit/s). Entrou porque a medida das quatro mostrou a janela de NACK (item 4 da conclusão). Pela Cloudflare, o ritmo fica só em quem transmite, porque a quem assiste quem manda é a Cloudflare. No caminho de hoje, fica em quem transmite e em quem hospeda.

## As medidas

### As quatro do plano, e o caminho de hoje com as mesmas

5 rodadas de 20 s por linha; latências de todas as rodadas juntas; travadas, tempo parado, chaves e pedidos somados; banda pela média.

| caminho | correções | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos → chegaram | kbps de quem transmite | kbps de quem assiste |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | — | N3 | 3,0% | 2995/3001 | 0 | 33,7 | 82,2 | 1 | 594,2 | 5,4% | 0,5 | 8,6 | 17 | 22 → 21 | 5380 | 5236 |
| nuvem (Cloudflare) | — | N3 | 3,0% | 2299/2988 | 1 | 92,5 | 136,3 | 5 | 24072,9 | 5,8% | 20,1 | 31,6 | 32 | 117 → 30 | 5535 | 5295 |
| hoje (anfitrião) | controle | N3 | 3,0% | 2827/2999 | 0 | 32,9 | 85,8 | 1 | 5919,2 | 5,9% | 0,5 | 8,9 | 25 | 38 → 38 | 5456 | 5244 |
| nuvem (Cloudflare) | controle | N3 | 3,0% | 2519/2985 | 0 | 93,9 | 136,4 | 5 | 16894,9 | 5,9% | 20,2 | 32,2 | 54 | 89 → 89 | 5641 | 5395 |
| hoje (anfitrião) | RTX sem teto | N3 | 3,0% | 2816/3001 | 1 | 33,3 | 86,1 | 2 | 6969,1 | 6,3% | 0,5 | 8,9 | 32 | 54 → 50 | 5467 | 5259 |
| nuvem (Cloudflare) | RTX sem teto | N3 | 3,0% | 2085/2989 | 0 | 92,4 | 143,4 | 5 | 31334,0 | 6,4% | 20,4 | 32,1 | 40 | 153 → 36 | 5569 | 5329 |
| hoje (anfitrião) | chave a cada 2,0 s | N3 | 3,0% | 1526/2995 | 3 | 40,7 | 356,8 | 22 | 57022,0 | 5,7% | 0,6 | 16,9 | 121 | 181 → 164 | 6271 | 5519 |
| nuvem (Cloudflare) | chave a cada 2,0 s | N3 | 3,0% | 1239/2970 | 3 | 94,1 | 159,4 | 17 | 61102,2 | 6,8% | 20,1 | 35,3 | 93 | 224 → 58 | 5986 | 5720 |
| hoje (anfitrião) | controle + RTX sem teto + chave a cada 2,0 s | N3 | 3,0% | 1199/2998 | 3 | 43,5 | 319,6 | 22 | 65946,9 | 5,8% | 0,5 | 18,0 | 139 | 223 → 223 | 6380 | 5557 |
| nuvem (Cloudflare) | controle + RTX sem teto + chave a cada 2,0 s | N3 | 3,0% | 1459/2959 | 0 | 95,3 | 206,3 | 25 | 55668,2 | 6,0% | 20,1 | 36,8 | 135 | 194 → 192 | 6272 | 6004 |

### O ritmo, sozinho e com as outras

Outro lote, logo depois, com as mesmas sementes. A linha do caminho de hoje sem correção se repete para comparar dentro do lote.

| caminho | correções | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos → chegaram | kbps de quem transmite | kbps de quem assiste |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | — | N3 | 3,0% | 2903/2997 | 0 | 34,3 | 87,4 | 3 | 4580,3 | 5,9% | 0,5 | 9,1 | 27 | 44 → 43 | 5427 | 5285 |
| nuvem (Cloudflare) | — | N3 | 3,0% | 1948/2986 | 1 | 94,0 | 142,6 | 5 | 35803,9 | 5,9% | 20,5 | 32,6 | 40 | 164 → 37 | 5572 | 5334 |
| hoje (anfitrião) | ritmo 9,0 Mbit/s | N3 | 3,0% | 2999/3000 | 0 | 68,3 | 119,3 | 0 | 0,0 | 5,8% | 0,9 | 5,8 | 5 | 0 → 0 | 5371 | 5203 |
| nuvem (Cloudflare) | ritmo 9,0 Mbit/s | N3 | 3,0% | 2984/3001 | 0 | 98,9 | 147,6 | 1 | 833,7 | 5,8% | 20,8 | 30,0 | 11 | 14 → 8 | 5429 | 5198 |
| hoje (anfitrião) | controle + ritmo 9,0 Mbit/s | N3 | 3,0% | 3004/3001 | 0 | 67,5 | 123,4 | 0 | 0,0 | 5,9% | 0,8 | 5,7 | 5 | 0 → 0 | 5371 | 5210 |
| nuvem (Cloudflare) | controle + ritmo 9,0 Mbit/s | N3 | 3,0% | 2938/2999 | 0 | 99,7 | 158,3 | 2 | 2457,4 | 6,5% | 20,8 | 30,0 | 13 | 22 → 22 | 5447 | 5214 |
| hoje (anfitrião) | controle + RTX sem teto + ritmo 9,0 Mbit/s | N3 | 3,0% | 2998/3000 | 0 | 67,8 | 123,5 | 0 | 0,0 | 6,3% | 0,8 | 5,9 | 5 | 0 → 0 | 5370 | 5206 |
| nuvem (Cloudflare) | controle + RTX sem teto + ritmo 9,0 Mbit/s | N3 | 3,0% | 2945/3000 | 0 | 98,5 | 151,0 | 3 | 2426,8 | 5,8% | 20,5 | 29,9 | 13 | 20 → 20 | 5443 | 5213 |

### A confirmação: mais dois lotes

O caminho de hoje sem correção contra o ritmo (semente 20261302) e contra controle + ritmo (semente 20261402), 5 rodadas de 20 s cada.

| caminho | correções | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos → chegaram | kbps de quem transmite | kbps de quem assiste |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | — | N3 | 3,0% | 2851/2999 | 0 | 30,7 | 81,6 | 2 | 5425,2 | 6,1% | 0,4 | 8,5 | 25 | 39 → 35 | 5442 | 5209 |
| nuvem (Cloudflare) | — | N3 | 3,0% | 2717/2996 | 0 | 91,9 | 133,2 | 4 | 9786,6 | 5,7% | 20,1 | 30,7 | 25 | 63 → 20 | 5474 | 5249 |
| hoje (anfitrião) | ritmo 9,0 Mbit/s | N3 | 3,0% | 2996/3000 | 0 | 63,9 | 116,0 | 1 | 203,2 | 5,8% | 0,7 | 5,3 | 5 | 0 → 0 | 5362 | 5198 |
| nuvem (Cloudflare) | ritmo 9,0 Mbit/s | N3 | 3,0% | 2871/2999 | 0 | 98,4 | 150,6 | 4 | 5518,4 | 6,2% | 20,5 | 29,3 | 15 | 23 → 11 | 5451 | 5232 |
| hoje (anfitrião) | — | N3 | 3,0% | 2547/2999 | 0 | 33,0 | 88,4 | 3 | 16081,0 | 6,1% | 0,5 | 9,5 | 37 | 64 → 59 | 5585 | 5264 |
| nuvem (Cloudflare) | — | N3 | 3,0% | 1592/2984 | 2 | 93,7 | 138,1 | 4 | 47142,1 | 5,9% | 20,3 | 31,0 | 41 | 200 → 37 | 5607 | 5365 |
| hoje (anfitrião) | controle + ritmo 9,0 Mbit/s | N3 | 3,0% | 3001/3000 | 0 | 67,3 | 123,4 | 2 | 440,6 | 6,0% | 0,9 | 6,2 | 5 | 0 → 0 | 5368 | 5207 |
| nuvem (Cloudflare) | controle + ritmo 9,0 Mbit/s | N3 | 3,0% | 2956/3001 | 0 | 99,2 | 148,0 | 2 | 1688,6 | 6,5% | 21,0 | 30,7 | 16 | 23 → 23 | 5427 | 5202 |

### Por que as do plano não bastam

| caminho | correções | rodadas com travada | PLI ou pedidos feitos → chegaram |
|---|---|---|---|
| hoje (anfitrião) | — | 1 de 5 | 22 → 21 |
| nuvem (Cloudflare) | — | 4 de 5 | 117 → 30 |
| hoje (anfitrião) | controle | 1 de 5 | 38 → 38 |
| nuvem (Cloudflare) | controle | 3 de 5 | 89 → 89 |
| hoje (anfitrião) | RTX sem teto | 2 de 5 | 54 → 50 |
| nuvem (Cloudflare) | RTX sem teto | 5 de 5 | 153 → 36 |
| hoje (anfitrião) | chave a cada 2,0 s | 5 de 5 | 181 → 164 |
| nuvem (Cloudflare) | chave a cada 2,0 s | 5 de 5 | 224 → 58 |
| hoje (anfitrião) | controle + RTX sem teto + chave a cada 2,0 s | 5 de 5 | 223 → 223 |
| nuvem (Cloudflare) | controle + RTX sem teto + chave a cada 2,0 s | 5 de 5 | 194 → 192 |

- **O pedido pelo controle chega todo**, e a Cloudflare continua a filtrar o PLI: 30 de 117 chegam (26%, como os 24% da rodada 1). Mesmo assim, a chave que o pedido traz quebra igual.
- **Uma chave quebrada com o RTX sem teto** mostra que o teto não é o limite. No *trace* do `str0m` (`RUST_LOG=str0m::streams=trace`, `Seq no … missing after N attempts`), os pacotes perdidos saem da janela com 0 ou 1 NACK, e nunca com o teto de 5.
- **Com o ritmo**, quem assiste quase não pede chave (0 pedidos no caminho de hoje; 14 a 23 pela Cloudflare em 100 s), e 5 a 16 chaves bastam para 100 s.
- **O que ainda trava com ritmo, pela Cloudflare,** é a chave que se perde mesmo assim e cujo pedido, pelo PLI, não chega (metade não chega). Com o pedido pelo controle, todos chegam.

## Para a N6 (requisitos que a rodada achou)

1. **O vídeo que vai à nuvem precisa sair com ritmo, e o ritmo precisa segurar a chave abaixo do que a janela de NACK de quem recebe aguenta.** A conta: 100 pacotes de ~1.200 bytes precisam levar mais que um intervalo de NACK (33 ms) mais a ida e volta até a borda (~40 ms), ou seja, menos de cerca de 13 Mbit/s durante a chave. Medido: 9 Mbit/s passa. O ritmo do `str0m` com a estimativa ligada (`midia::configurar`) é 1,1 × a estimativa. Num enlace de 50 Mbit/s a estimativa sobe, e a chave sai de novo em rajada. A N6 precisa de um teto no ritmo do vídeo (ou de chaves fatiadas) e de medir isso com a estimativa de verdade, num enlace rápido. Uma correção no `str0m` (janela de NACK maior que 100) resolveria na raiz, e vale como pedido ao projeto dele.
2. **O pedido de chave pelo controle**, como o produto já faz no caminho de hoje (`KeyFrameRequested` via quem hospeda), e não pelo PLI, que a Cloudflare filtra. Sozinho ele não passa, mas com o ritmo é o que fecha o critério: pela Cloudflare, só 25% dos PLI chegam sem ritmo e cerca de metade com ritmo; pelo controle, todos.
3. **Sem chave periódica.** Ela piora nos dois caminhos com chaves deste tamanho, e confirma o §3.3 (chave só sob demanda).
4. **O teto de RTX pode ficar como está.** Tirá-lo não mudou nada medido.
5. **O atraso da nuvem a 3%** fica em +60 a +65 ms no quadro (o teto é 100). Parte vem do ritmo, uns 15 ms por delta de 20 KiB a 9 Mbit/s. A voz fica em +20 ms (o teto é 50).

## Como rodar

```text
set -a; . ~/.seele-prova-nuvem.env; set +a   # só no comando; nunca impressa
cargo run -p seele-enlace --example prova_da_nuvem -- --caminhos hoje,nuvem --formas n3 --perdas 0.03 \
    --correcoes nada,controle,rtx,periodica,controle+rtx+periodica --teto-rtx sem --rodadas 5 --segundos 20
cargo run -p seele-enlace --example prova_da_nuvem -- --caminhos hoje,nuvem --formas n3 --perdas 0.03 \
    --correcoes nada,ritmo,controle+ritmo,controle+rtx+ritmo --teto-rtx sem --rodadas 5 --segundos 20
```

As opções novas: `--correcoes` (`nada`, ou `controle`, `rtx`, `periodica` e `ritmo` juntas por `+`, separadas por vírgula entre células), `--controle-ms` (a ida de cada salto, 25), `--teto-rtx` (uma razão, ou `sem`; 0,5 por padrão), `--chave-a-cada-ms` (2000) e `--ritmo-kbps` (9000). A tabela ganhou as colunas de correções, de chaves, de pedidos feitos e chegados, e de banda.

## O que ficou de fora

- **O ritmo de verdade do `str0m`** (a estimativa de banda ligada) não foi medido: com a carga de taxa fixa da bancada, a estimativa só faria a fila crescer. A bancada põe um ritmo fixo no socket, que é o efeito que importa aqui (espalhar a chave).
- **A perda em rajadas**: a perda é independente por datagrama, como na rodada 1.
- **O navegador sob perda** e a renovação intra gradual (ver acima).
- **Quantas rodadas bastam:** o caminho de hoje como ele é varia muito entre lotes (de 1 travada e 0,6 s a 3 e 16,1 s em 100 s). Por isso a combinação vencedora foi medida em dois lotes, e a comparação está feita dentro de cada lote e no total. Uma diferença de uma travada em 100 s fica dentro do ruído.
- **A estimativa de banda do produto contra a borda da Cloudflare** (se a Cloudflare devolve TWCC, e que estimativa o `str0m` faz dela): é da N6, com o requisito 1.

---

## A abertura só com canal de dados (N6, conferência manual)

**Data:** 2026-12-02 · **Ramo:** `feat/nv-app` · **Exemplo:** `prova_da_nuvem --conferir-abertura`, com a `seele_enlace::nuvem` do produto (e não o `Rtc` cru da prova).

**Por quê:** o `NuvemAbrir` do fio 15 não leva oferta vazia (`check_sdp`). Por isso a abertura do produto oferece **só um canal de dados**, que nunca leva nada (`RemetenteDaNuvem::abrir`), para o ICE e o DTLS ligarem antes de qualquer faixa. A prova abria a sessão sem oferta, então essa forma não estava provada na Cloudflare.

**Resultado, contra a Cloudflare real** (credencial lida só dentro do comando, saída filtrada com o App ID e o segredo trocados por marcadores; nada gravado):

- `sessions/new` com a oferta só `m=application 9 UDP/DTLS/SCTP webrtc-datachannel`: **aceita**. A resposta traz a mesma linha.
- O ICE e o DTLS **ligaram em 437 ms**, com os candidatos da Cloudflare reescritos por `candidatos_para_o_str0m` e o candidato local IPv4.
- **A voz publicada numa renegociação** (`tracks/new` `local` com a oferta que acrescenta a faixa Opus): aceita, e a resposta aceita pelo `str0m`.
- Quem assina, numa sessão aberta da mesma forma: assinatura na primeira tentativa (a voz já mandava), oferta respondida pelo `renegotiate`, e **137 de 150** pacotes de voz chegaram inteiros em 3 s (os que faltam são do começo, antes da renegociação ligar).
- `tracks/close` à força da voz, com a sessão já ligada: 200, sem pedir renegociação.

**Conclusão:** a abertura com canal de dados funciona na Cloudflare, e as faixas entram depois por renegociação, nos dois sentidos. Contra o SFU de teste fiel (N8), o mesmo roteiro dá o mesmo resultado.

```text
set -a; . ~/.seele-prova-nuvem.env; set +a   # só no comando; saída filtrada
cargo run -p seele-enlace --example prova_da_nuvem -- --conferir-abertura
# sem as variáveis, roda contra o SFU de teste fiel
```

---

# Onda 3 — com o produto

**Data:** 2026-12-02 · **Ramo:** `feat/nv-medida-final` (com a onda 2 inteira: N5 a N10) · **Plano:** onda 3, medida final · **Ferramentas:** `crates/seele-conformance/examples/nuvem_real.rs` (`medir`, `assinatura`, `transmitir`), `apps/seele-app/bancada/app-para-a-pagina-pela-nuvem.cjs` e `apps/seele-app/bancada/nuvem-na-pagina.cjs --nuvem-da-cloudflare` · **Roteiro do dono:** `docs/medidas/2026-12-02-roteiro-nuvem-entre-duas-casas.md`

**O que responde:** as perguntas que a onda 2 deixou para a Cloudflare real.

1. Uma página no WebKit decodifica a tela do app (OpenH264 com CABAC, `profile_idc` 100 no SPS, negociado `42e01f`)?
2. A medida da rodada 2, agora **com o produto**: o `Daemon` com `--nuvem`, o `Enlace` e a `seele_enlace::nuvem`, com o ritmo e a estimativa de verdade do `str0m`. É a perda aleatória ainda pior pelas rajadas?
3. Uma assinatura com `not_found_track_error` prende a sessão?
4. Quanto a voz do WebKit fica calada quando a página aplica a renegociação que assina uma tela?

A credencial do dono foi lida só dentro de cada comando. O arquivo da nuvem que o servidor precisa ficou num disco de RAM, apagado na saída. A saída passou por um filtro que troca o App ID e o segredo por marcadores. Nada foi gravado, impresso ou commitado: conferido com `grep -F` pelos valores antes de cada commit.

## Conclusão

1. **(1) Decodifica.** O WebKit e o Chromium montam o decodificador com `avc1.640c1f`, o perfil High que o SPS do OpenH264 declara, e decodificam todos os quadros. **Não é preciso trocar o perfil por causa do WebKit.** Falta o Safari de verdade, num iPhone, que é o que o roteiro do dono responde.
2. **Dois defeitos do produto apareceram no cruzado**, e nenhum é do perfil:
   - **A tela do VideoToolbox não chega à página.** A chave do codificador do sistema do macOS traz um SEI antes da IDR, e o worker da página falha ao decifrar **toda** chave. Sem chave, nada decodifica, nos dois navegadores. É a N12.
   - **A tela que começa cedo demais não abre.** Se o app transmite logo que a nuvem liga, o servidor joga fora a abertura da tela, e quem assina nunca recebe o `TelaPorMidia`.
3. **(2) Com o produto, a perda aleatória de 3% passa quase empatada, e a perda em rajadas não passa.**
   - Aleatória, em 100 s: 1 travada de 0,2 s pela nuvem, contra nenhuma hoje.
   - Rajadas (Gilbert, média de 3%, ruim por 20 ms em média), em 100 s: 11 travadas e 4,8 s parados pela nuvem, contra 3 e 2,0 s hoje.
   - O atraso a mais fica bem abaixo do teto: a mediana do quadro **cai** 6 a 7 ms, e a voz sobe +16 ms.
   - Um segundo lote em rajadas caiu numa hora em que o caminho real até a Cloudflare travava sozinho (21 travadas em 60 s **sem** perda injetada). Ele não conta para o critério, mas mostrou que a queda e a volta ao caminho de hoje funcionam: a nuvem caiu 6 vezes, e a chamada seguiu pelo caminho de hoje.
4. **A nuvem manda 2,6× menos banda que o caminho de hoje.**
   - Pela Cloudflare, o teto que o produto dá ao codificador para em ~0,72 Mbit/s, ou seja, a estimativa do `str0m` fica perto de 0,85 Mbit/s. No caminho de hoje, o teto chega a ~1,95 Mbit/s com perda e a ~3,2 Mbit/s sem.
   - Acontece também sem perda, então não é a perda que segura.
   - O critério da banda («no máximo 20% acima») passa com folga, mas a imagem pela nuvem sai com menos bits. As travadas não são de cargas iguais.
5. **(3) Não prende, se a oferta da recusa for respondida antes de qualquer outra chamada.**
   - A recusa vem com HTTP 200 e uma oferta para renegociar.
   - Respondida, a sessão segue: a assinatura seguinte passa.
   - Chamar `tracks/new` antes de responder dá 406. Depois disso, a Cloudflare marca a sessão como desconectada (410), sem o `str0m` perceber.
6. **(4) O maior silêncio da voz do WebKit**, em 10 rodadas, foi de **412 a 1063 ms**, abaixo do limiar de queda de 1500 ms. Nenhuma queda.
7. **A colisão de ofertas da página falha na Cloudflare real**, no Chromium e no WebKit: o rollback do par educado esbarra no mapa de extensões que a Cloudflare reusa no mid 1. Vai para a N11, que tira a colisão do protocolo. Sem colisão forçada, a bancada da página passa nos dois motores.
8. **Cada assinatura de uma faixa recém-publicada leva ~8 s na Cloudflare.** Em cada rodada pela nuvem, um `tracks/new` levou de 7,7 a 8,4 s, a mesma espera do `empty_track_error` medida em (3). Isso entra no tempo de abrir uma tela pela nuvem.

## (1) O cruzado: o app transmite, a página assiste

**A bancada** (`app-para-a-pagina-pela-nuvem.cjs`):
- sobe o servidor da bancada na Cloudflare real (`--local --nuvem-da-cloudflare`);
- põe Beto na página, no WebKit (e no Chromium), dentro de uma sala;
- sobe o **app**: o `nuvem_real transmitir`, uma pessoa pelo `Enlace` do produto, que transmite pela câmera de fora um padrão em movimento (1280×720, 30 quadros/s), codificado pelo codificador do produto e seguindo o `Banda` dele.

O `VideoDecoder` da página é embrulhado antes de ela carregar e conta:
- o `codec` que o palco tirou do SPS;
- os quadros que saíram;
- os erros.

A transmissão começa 5 s depois de a nuvem ligar (ver o defeito da abertura abaixo).

| motor | codificador | SPS (`profile_idc`, restrições, nível) | `codec` montado | quadros decodificados | erros | falhas de decifração | palco | pedido de chave → chave |
|---|---|---|---|---|---|---|---|---|
| WebKit | OpenH264 (CABAC) | 100, `0x0C`, 31 | `avc1.640c1f` | 548/548 | 0 | 0 | desenhando, 1280×720 | 202, 1010, 1008 ms |
| WebKit | OpenH264 (CABAC) | 100, `0x0C`, 31 | `avc1.640c1f` | 542/542 | 0 | 0 | desenhando, 1280×720 | 203, 1010, 1010 ms |
| Chromium | OpenH264 (CABAC) | 100, `0x0C`, 31 | `avc1.640c1f` | 553/553 | 0 | 0 | desenhando, 1280×720 | 204, 1210, 1009 ms |
| WebKit | VideoToolbox | 100, `0x00`, 31 | — | 0 | 0 | 24 (todas as chaves) | sem imagem | nenhuma chegou |
| Chromium | VideoToolbox | 100, `0x00`, 31 | — | 0 | 0 | 22 e 25 (todas as chaves) | sem imagem | nenhuma chegou |

- **O perfil passa.** A faixa da nuvem é negociada como `42e01f`, mas o decodificador da página se monta pelo SPS (`armarPeloSps`), e não pela negociação. Os dois motores aceitam o High com CABAC. O WebKit do Playwright usa o mesmo WebCodecs do Safari, mas não é o Safari de um iPhone: o decodificador de hardware de cada aparelho é o que o roteiro responde.
- **O VideoToolbox não passa, e não é o perfil.**
  - A chave dele chega como `SPS, PPS, SEI (6), IDR`, e o OpenH264 manda sem o SEI.
  - Os quadros delta se decifram; só as chaves falham, cerca de uma falha por chave mandada (22 a 25 falhas para 29 a 31 chaves por rodada; parte das chaves sai antes da assinatura).
  - Sem chave, o palco nunca se monta: 0 configurações, 0 erros, a página só não mostra nada.
  - A suspeita: o desempacotador do navegador mexe no claro antes do SEI (o mesmo tipo de achado da N3, em «Para a N3»).
  - É a N12 (t7m, `feat/nv-sei`), que recebeu a bancada no commit `d54cd2b5`.
  - Enquanto ela não entra, **um app no macOS que transmite pela nuvem não aparece em nenhuma página**: o VideoToolbox é o codificador padrão lá.
- **A abertura que chega cedo demais se perde.**
  - Com a transmissão começando no `Aviso::PelaNuvem(true)`, o servidor recebe o `TelaPorMidia` com o membro ainda sem sessão no SFU. A condução descarta a abertura (`m.ativo()` falso em `conducao.rs`).
  - A página assina a faixa, decifra os quadros (709 numa rodada) e não abre a tela: nenhum `TelaPorMidia`, nenhum `ScreenOpened`.
  - Com 5 s de espera, abre sempre. A correção é do servidor: guardar a abertura e mandá-la quando o membro ligar.
- **O pedido de chave pelo controle chega:** a primeira chave pedida vem em ~200 ms. As seguintes vêm em ~1 s, que é o intervalo mínimo entre chaves de quem transmite.

## (2) A medida com o produto

**O banco** (`nuvem_real medir`):
- **O produto não muda nada.** Cada rodada sobe um `Daemon` novo e conecta Ana (dona do servidor, transmite e fala) e Beto (assiste e ouve) pelo `seele_core::enlace::Enlace`. A nuvem é a do produto (`ConfigDaNuvem`, `seele_enlace::nuvem`).
- **A perda entra só por fora:**
  - no enlace de cada um com quem hospeda, por um repasse UDP com perda;
  - na Cloudflare, por um intermediário local da API que troca os candidatos da Cloudflare, nas descrições de sessão, pelos de um repasse local com perda até ela.
  - Os dois sentidos perdem.
- **A carga** é um codificador de mentira pela câmera de fora: segue o `Banda` do produto (85% dele), com chave de 6× o delta e chave quando pedida. Isso é diferente da rodada 2, que tinha 120 KiB de chave fixa.
- **A voz** sai a cada 20 ms pelo `MediaHeader`.
- **A rodada:** quem assiste assiste 1,5 s depois de a transmissão começar, espera a primeira chave, aquece 3 s, liga a perda e mede por 20 s.
- **As métricas**, com o mesmo decodificador de mentira e a mesma travada da rodada 2 (mais de 200 ms sem quadro exibível):
  - a banda é o fluxo que mais sobe de quem transmite e o que mais desce a quem assiste;
  - o teto é o que o `Banda` do produto disse ao codificador.
- **Os dois caminhos** se alternam rodada a rodada, com as mesmas sementes de perda.
- **«Hoje» passa por quem hospeda** neste computador (RTT de ~0). A nuvem passa pela borda real da Cloudflare (a voz mostra ~16 ms a mais). Como na rodada 2, isso favorece o caminho de hoje.

### As medidas

5 rodadas de 20 s por linha, perda de 3% nos enlaces de fora.

**Lote 1** (semente 20261203), a rede real até a Cloudflare limpa (o ensaio sem perda, logo antes, deu 0 travada nos dois caminhos):

| caminho | perda | rodadas | exibidos/gerados | quadro mediana (ms) | quadro p95 (ms) | travadas | parado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos de chave | recusados | kbps de quem transmite | kbps de quem assiste | teto mediano (kbps) | datagramas perdidos | quedas da nuvem |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | 3,0% aleatória | 5 | 3015/3016 | 30,7 | 75,4 | 0 | 0 | 6,0% | 0,5 | 1,2 | 0 | 0 | 0 | 1946 | 1915 | 1984 | 3,00% | 0 |
| nuvem (Cloudflare) | 3,0% aleatória | 5 | 3015/3016 | 24,1 | 98,7 | 1 | 200 | 6,7% | 16,0 | 21,5 | 0 | 0 | 0 | 743 | 712 | 714 | 3,05% | 0 |
| hoje (anfitrião) | 3,0% rajadas (20 ms) | 5 | 2963/2963 | 30,3 | 77,4 | 3 | 2013 | 5,4% | 0,5 | 1,1 | 2 | 2 | 0 | 1977 | 1936 | 1934 | 2,77% | 0 |
| nuvem (Cloudflare) | 3,0% rajadas (20 ms) | 5 | 2901/2904 | 23,3 | 102,0 | 11 | 4756 | 6,0% | 16,2 | 22,4 | 9 | 9 | 0 | 731 | 723 | 719 | 3,09% | 0 |

Rodadas com travada: aleatória, hoje 0 de 5 e nuvem 1 de 5; rajadas, hoje 3 de 5 e nuvem 5 de 5. Nenhuma queda da nuvem.

**Lote 2** (semente 20261303, só rajadas), ~15 minutos depois:

| caminho | perda | rodadas | exibidos/gerados | quadro mediana (ms) | quadro p95 (ms) | travadas | parado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos de chave | recusados | kbps de quem transmite | kbps de quem assiste | teto mediano (kbps) | datagramas perdidos | quedas da nuvem |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | 3,0% rajadas (20 ms) | 5 | 2973/2974 | 39,7 | 90,3 | 4 | 1965 | 6,1% | 0,4 | 1,0 | 2 | 2 | 0 | 2650 | 2585 | 3002 | 3,07% | 0 |
| nuvem (Cloudflare) | 3,0% rajadas (20 ms) | 5 | 2574/2581 | 36,0 | 328,1 | 43 | 25326 | 9,0% | 16,5 | 241,5 | 12 | 12 | 0 | 1011 | 961 | 728 | 3,12% | 6 |

**O controle sem perda, logo depois do lote 2** (só a nuvem; 3 rodadas e mais 2):

| caminho | perda | rodadas | exibidos/gerados | quadro mediana (ms) | quadro p95 (ms) | travadas | parado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos de chave | recusados | kbps de quem transmite | kbps de quem assiste | teto mediano (kbps) | datagramas perdidos | quedas da nuvem |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| nuvem (Cloudflare) | 0% | 3 | 1716/1718 | 35,0 | 581,9 | 21 | 12085 | 0,9% | 20,9 | 262,8 | 7 | 7 | 0 | 719 | 752 | 704 | 0,00% | 0 |
| nuvem (Cloudflare) | 0% | 2 | 1088/1122 | 35,2 | 814,7 | 14 | 7196 | 1,2% | 26,6 | 757,9 | 4 | 4 | 0 | 714 | 727 | 715 | 0,00% | 0 |

- **O lote 2 mede a internet, e não o produto.** Sem nenhuma perda injetada, a nuvem travou 21 vezes em 60 s, e mais 14 em 40 s no segundo controle, com a voz p95 de 263 e 758 ms (e mediana de 142 ms numa rodada). No ensaio de antes do lote 1, sem perda, foram 0 travadas. O caminho de hoje roda neste computador e não passa pela internet, por isso não sentiu.
- A carga da máquina estava baixa (2,4), a rede é cabeada, o ping a 1.1.1.1 ficou em 18 ms sem perda, e nenhum processo local explica. **A piora estava no caminho até a borda da Cloudflare**, fora desta máquina.
- **O produto se defendeu:** a nuvem caiu 6 vezes, nas rodadas 2, 3 e 4, as duas pessoas cada vez. Nas rodadas 2 e 3 a chamada voltou ao caminho de hoje e terminou por ele: a voz a 0,4 ms, e 1,9 Mbit/s na 3. A queda e a volta funcionam com o `Daemon` de verdade.

### Contra o critério da rodada 2

O critério: travar no máximo o que trava o caminho de hoje, sem passar de +100 ms na tela e +50 ms na voz, e sem a banda passar de 20% acima.

Pelo lote 1, o único com a rede real limpa:

| perda | travadas (nuvem → hoje) | parado (nuvem → hoje) | quadro a mais (mediana; p95) | voz a mais | banda de quem transmite contra hoje | passa? |
|---|---|---|---|---|---|---|
| 3% aleatória | 1 → 0 | 0,2 → 0 s | −6,6 ms; +23,3 ms | +15,5 ms | −62% | **não, na letra**: uma travada de 200 ms, a menor que conta, em 100 s |
| 3% em rajadas | 11 → 3 | 4,8 → 2,0 s | −7,0 ms; +24,6 ms | +15,7 ms | −63% | **não** |

- **A perda aleatória empata dentro do ruído.** Uma travada de 200 ms em 100 s é menos do que a rodada 2 aceitou como passando (controle + ritmo, 2,0 travadas e 2,1 s por 100 s). Mas a carga aqui é outra: ~0,7 Mbit/s pela nuvem, contra 5,4 Mbit/s fixos na rodada 2, e uma chave pequena quebra menos.
- **As rajadas não passam.** Pela nuvem, as 5 rodadas travaram, e houve 9 chaves pedidas, contra 2 hoje.
  - A suspeita, não medida: numa rajada de ~20 ms se perde uma sequência inteira de pacotes. O NACK pela nuvem leva a ida e volta até a borda (a voz, que faz as duas pernas, mostra +16 ms; a ida e volta de uma perna é parecida), e o do caminho de hoje, neste banco, quase nada.
  - Entre duas casas, o caminho de hoje também cruza a internet, e essa vantagem dele diminui. Este banco não mede isso.
- **O atraso fica longe do teto** (+100 ms na tela, +50 ms na voz). A mediana do quadro pela nuvem é **menor** que a de hoje porque os quadros são menores: menos banda, menos tempo no ritmo.
- **A banda fica 62% abaixo**, e não 20% acima, o que passa no critério. Mas é a estimativa baixa pela nuvem (abaixo), e não economia.
- **Com que confiança:** um lote limpo, 5 rodadas por linha. A rodada 2 precisou de dois lotes para separar 2 de 3 travadas. Aqui, 11 contra 3 nas rajadas separa; 1 contra 0 na aleatória, não. O segundo lote, que confirmaria, caiu numa hora em que a internet até a Cloudflare travava sozinha.

### Por que a banda é menor pela nuvem

- O `Banda` que o produto dá ao codificador é 85% da estimativa do `str0m` (`para_a_medida_do_teto`, em `enlace.rs`). A estimativa parte de 300 kbit/s (`ESTIMATIVA_INICIAL_BPS`).
- **Pela Cloudflare, o teto para em 714 a 720 kbps** na mediana de cada lote, e também sem perda (720 kbps no ensaio de 10 s). A estimativa fica perto de 850 kbit/s.
- **No caminho de hoje, o teto chega a ~3,2 Mbit/s sem perda** e a ~1,95 Mbit/s com perda, na mesma janela de tempo.
- A estimativa sobe, então a Cloudflare devolve o TWCC. **A causa da parada não foi investigada.** Candidatas:
  - o atraso e o jitter reais até a borda, que o controle por atraso do GCC lê como fila;
  - ou o TWCC da Cloudflare medir só a perna de subida.
- **O efeito:** pela nuvem, a imagem sai com 2,6× menos bits que pelo caminho de hoje, num enlace que aguenta mais (a rodada 2 mandou 5,4 Mbit/s fixos à Cloudflare sem perda além da injetada).
- É um requisito novo, fora desta medida: subir a estimativa pela nuvem, ou semeá-la (`SemearEstimativa`) com a do enlace com quem hospeda.

### O tempo de abrir

- Nas chamadas à API de cada rodada pela nuvem, um `tracks/new` levou de **7,7 a 8,4 s**. Os outros levaram de 0,2 a 0,6 s, e `sessions/new`, `renegotiate` e `tracks/close` levaram de 0,2 a 0,4 s.
- É a mesma espera que a Cloudflare faz numa assinatura de faixa que ainda não recebeu mídia (o `empty_track_error`, 8,3 a 9,2 s em (3)), só que aqui a mídia chega antes do prazo e a resposta é 200.
- Quem pede essa assinatura espera até ela voltar, e por isso a tela ou a voz de quem acabou de publicar demora ~8 s para chegar a quem assina.

## (3) A assinatura com `not_found_track_error`

`nuvem_real assinatura`, pela API crua (`reqwest` com o segredo do app) e pela conexão do produto (`seele_enlace::nuvem`), lendo a conexão o tempo todo numa tarefa.

| cenário | o que a Cloudflare responde | a sessão segue? |
|---|---|---|
| assinar uma faixa que não existe | HTTP 200, `errorCode: not_found_track_error`, `requiresImmediateRenegotiation: true` e uma oferta (BUNDLE com o canal de dados e um `m=audio` mid 0 `inactive`), em 0,8 a 1,6 s | — |
| responder essa oferta (`renegotiate`) logo, ou 3 s depois, e assinar uma faixa que existe | `renegotiate` 200; a assinatura seguinte, 200 | **sim**: 100 de 100 quadros chegaram |
| assinar de novo (`tracks/new`) **sem** responder a oferta | 406 `invalid_session_description` | **não**: a partir daí, 410 em `GET` da sessão, `renegotiate` e `tracks/new`. O `str0m` não percebe: a conexão segue «ligada» |
| assinar uma faixa publicada que ainda não mandou mídia | HTTP 200, `empty_track_error`, com oferta, em 8,3 a 9,2 s | sim, do mesmo jeito: respondida a oferta, segue |
| a colisão no `str0m` (assinatura chega com uma oferta local pendente; `responder_desfazendo` e publicar de novo) | aceita | sim: a voz volta |

**A resposta:** `not_found_track_error` não prende a sessão, **desde que a oferta que vem com a recusa seja respondida antes de qualquer outra chamada**. A condução do servidor tem de tratar a recusa como uma assinatura normal: mandar a oferta ao membro, esperar a resposta e só então seguir.

O mesmo vale para o `empty_track_error`, que além disso leva ~9 s, e por isso quem assina não deve assinar uma faixa antes de ela ter mídia.

## (4) A pausa da voz do WebKit ao assinar uma tela

`nuvem-na-pagina.cjs --nuvem-da-cloudflare --colisao nenhuma`, no WebKit, 10 vezes seguidas. O número é o maior silêncio que o worker de entrada de Ana mediu na voz que vem do WebKit (Beto), quando a página do WebKit aplica a renegociação que assina a tela (caso 3) e, somando, a do caso 4.

| rodada | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| maior silêncio no caso 3 (ms) | 412 | 655 | 644 | 1047 | 655 | 1039 | 666 | 1063 | 663 | 1055 |

- 10 de 10 verdes, nenhuma queda da nuvem. Com o caso 4 somado, o máximo continua 1063 ms.
- O limiar de queda com uma voz só é 1500 ms, e com duas ou mais, 800 ms.
- **Numa sala com três ou mais**, os silêncios acima de 800 ms (4 das 10 rodadas) **passariam do limiar de duas vozes**. A conta do servidor só derruba todos com dois membros distintos em 5 s e metade da sala, mas uma página no WebKit sozinha pode ver a sua nuvem cair.
- No Chromium, a mesma pausa foi de 42 e 50 ms.
- Os pedidos de chave viraram chave em 152 a 174 ms.
- Nenhuma colisão natural em 12 rodadas da bancada.

## A colisão de ofertas na Cloudflare real

- Com a colisão forçada (o padrão da bancada, sem `--colisao nenhuma`), o rollback do par educado da página falha no Chromium e no WebKit:

  ```text
  RTP extension ID reassignment not supported (collision on active MID 1, id=1, old_uri=ssrc-audio-level, new_uri=transport-wide-cc)
  ```

- A Cloudflare reusa o mid 1 com outro mapa de extensões, e o navegador não aceita a troca numa faixa ativa.
- No `str0m`, a mesma colisão funciona (item (3) acima).
- A correção vai para a N11 (t7g, `feat/nv-a-vez`): quem hospeda passa a dar a vez (`NuvemQueroPublicar`/`NuvemSuaVez`), e a colisão sai do protocolo. A opção `--nuvem-da-cloudflare` da bancada, para ela, está no commit `b3d910f2`.

## Como rodar

```text
# a credencial só dentro do comando; o arquivo da nuvem num disco de RAM; a saída filtrada
set -a; . ~/.seele-prova-nuvem.env; set +a
export SEELE_PASTA_DA_CREDENCIAL=<pasta num disco de RAM>
cargo build -p seele-conformance --example nuvem_real
cargo build -p seele-server --example servidor_da_bancada

# (2)
target/debug/examples/nuvem_real medir --perdas aleatoria,rajadas --perda 0.03 --rajada-ms 20 \
    --rodadas 5 --segundos 20 [--semente 20261203] [--json <arquivo>]
# (3)
target/debug/examples/nuvem_real assinatura
# (1): o app sozinho, ou pela bancada
target/debug/examples/nuvem_real transmitir <endereço> <impressão> --codificador openh264|sistema --segundos 60 --espera-ms 5000
ESPERA_MS=5000 node apps/seele-app/bancada/app-para-a-pagina-pela-nuvem.cjs \
    target/wasm32-unknown-unknown/release/seele_web.wasm target/wasm32-unknown-unknown/release/seele_web_cifra.wasm \
    target/debug/examples/servidor_da_bancada target/debug/examples/nuvem_real webkit openh264 --json <arquivo>
# (4)
node apps/seele-app/bancada/nuvem-na-pagina.cjs target/wasm32-unknown-unknown/release/seele_web.wasm \
    target/wasm32-unknown-unknown/release/seele_web_cifra.wasm target/debug/examples/servidor_da_bancada webkit \
    --nuvem-da-cloudflare --colisao nenhuma --json <arquivo>
```

Nenhuma das três ferramentas roda no CI. A `app-para-a-pagina-pela-nuvem.cjs` está no `SEM_LUGAR` do guarda das bancadas, porque precisa da credencial do dono. O `nuvem_real` é um exemplo, que o CI compila (clippy com `--all-targets`) e nenhum teste roda.

## O que ficou de fora

- **O Safari de verdade** e um celular: o roteiro do dono.
- **A tela do Media Foundation** (o codificador da placa no Windows) pela nuvem: só o OpenH264 e o VideoToolbox foram medidos.
- **A causa da estimativa baixa pela nuvem** (acima; achada e corrigida na N13, abaixo).
- **A perda de subida pela nuvem sem `UplinkLoss`** (pendência do ADR 0075): a medida perde nos dois sentidos, e quem transmite não recebe a perda medida pela Cloudflare. Não foi separada.
- **Mais de duas pessoas** na medida com o produto.

# N13 — a banda, as rajadas e o tempo de abrir pela nuvem

**Data:** 2026-12-02 · **Ramo:** `feat/nv-banda` (com a N11, a N12 e a N14 da base) · **Plano:** N13 · **Ferramentas:** `nuvem_real medir` (com `--folga-ms` e o tempo de abrir por rodada), `nuvem_real abertura` (a API crua) e, só nos experimentos, uma cópia remendada do `str0m` 0.24.1 com contadores (nunca commitada)

**O que responde:** por que, pela Cloudflare, a estimativa do `str0m` parava em ~0,85 Mbit/s, por que as rajadas travavam mais e por que abrir uma tela levava ~8 s; o que se corrigiu; e os critérios da N13 medidos com o produto na Cloudflare real.

A credencial foi lida só dentro de cada comando, com a saída filtrada. O arquivo da nuvem ficou num disco de RAM, ejetado no fim. Nada foi gravado nem commitado: conferido com `grep -F` pelos valores antes de cada commit.

## Conclusão

1. **A banda baixa era um defeito do produto, e não da Cloudflare.** Com a nuvem ligada, o motor lia o teto da tela na estimativa da mídia de quem hospeda, por onde nenhum vídeo passava. Ela partia de 3,28 Mbit/s e caía a ~0,83 Mbit/s: era o platô da onda 3. A conexão da nuvem nunca recebia semente nem taxa desejada. Corrigido: o motor lê e semeia a conexão da nuvem.
   - Sem perda, a nuvem agora manda **2,8 Mbit/s em média** (antes 0,73), e o teto mediano é 1,94 Mbit/s (uma estimativa de ~2,3 Mbit/s). O caminho de hoje, no mesmo lote, deu 2,4 Mbit/s e 2,13 Mbit/s.
   - **A variação entre rodadas é maior que a diferença entre os caminhos**, nos dois sentidos: pela nuvem, de 1,0 a 4,2 Mbit/s sem perda; no caminho de hoje, de 1,9 a 3,4. A carga do banco segue o teto (85% dele), então a estimativa só sobe pela sondagem do `str0m`, e cada rodada sorte a sua.
2. **Os ~8 s de abrir não eram a tela.** Eram a sonda do servidor numa faixa que nunca manda: o som da tela, que o banco publica e não enche. A Cloudflare espera ~8,4 s até o `empty_track_error`, mas isso não segura a sonda da tela, que é de outra origem.
   - O que segurava a tela era outro: **a publicação pedia uma chave que não servia a ninguém** (a sonda impede assinar antes dos pacotes) e gastava a vez de `ENTRE_CHAVES_PELA_MIDIA` (2 s). O primeiro que assistia esperava o resto dela, ~0,4 s.
   - Corrigido: a publicação não pede mais chave. Quem assiste pede a sua ao chegar.
   - **Com quem assiste pedindo logo** (`--folga-ms 0`), a tela abre em **1636 ms na mediana** (7 rodadas, de 1434 a 2050 ms). Antes da correção, 2,4 a 2,6 s.
3. **As rajadas seguem piores que no caminho de hoje.** A investigação descartou as hipóteses do plano (abaixo). O que resta é o caminho de duas pernas com ida e volta real até a borda, contra o caminho de hoje, que neste banco roda no mesmo computador.
4. **O atraso fica dentro dos tetos:** a tela de −1 a +23 ms na mediana, e a voz +16 a +17 ms.

## As causas, com a evidência

### A banda

- **O teto lia a fonte errada.** `Motor::medir_o_caminho` lia `Client::remetente_de_midia()`, a mídia de quem hospeda. Com a nuvem ligada, a `Transmissao` manda o quadro pela `TelaNaNuvem`, e aquela mídia fica sem vídeo. Sem vídeo, a estimativa dela cai sozinha.
  - No SFU de teste, a sequência do teto foi 2790 → 1522 → 1235 → 939 → 712 kbps. É o teste novo `o_teto_da_tela_pela_nuvem_segue_a_banda_da_nuvem`, que falhava.
  - Depois da correção: 2790 → 3545 kbps.
- **A correção.**
  - `TelaNaNuvem::banda` dá o `RemetenteDaNuvem` da conexão aberta, com um número por conexão; `Client::banda_da_nuvem` o expõe.
  - O motor prefere essa fonte (`FonteDaBanda`): semeia a estimativa e a taxa desejada nela. Quando a fonte muda, porque a nuvem ligou, caiu ou reconectou, ele semeia a nova com o teto que tinha, em vez de recomeçar dos 300 kbit/s.
- **As hipóteses do plano, conferidas:**
  - **O TWCC da Cloudflare reconhece a sondagem.** Com a cópia remendada do `str0m`, contando por tipo de pacote a cada retorno TWCC: mídia 0 perdidos de 6.425, enchimento 0 de 116, sonda (SSRC 0) 0 de 228, numa rodada sem perda. Nada da sondagem some.
  - **O `str0m` sonda**, desde que tenha taxa desejada: a correção a dá (o dobro da semente).
  - **O balde do ritmo não segura:** a fila dele não passou de 8 datagramas.
  - **A oscilação** entre 1,25 e 5,4 Mbit/s vista num lote no meio da investigação era **a rede desta casa**: o `networkQuality` deu 1,7 Mbit/s de descida e 220 ms de RTT de base, com a máquina quieta. As medidas daquela janela foram descartadas.

### O tempo de abrir

A decomposição de uma abertura na Cloudflare real, pelo registro das chamadas à API, com quem assiste pedindo logo:

| passo | ms |
|---|---|
| quem transmite publica (`tracks/new` local) | ~200 |
| a sonda do servidor abre a sessão descartável (`sessions/new`) | ~270 |
| a sonda assina a tela ali | ~580 |
| a assinatura de quem assiste (`tracks/new` remota) e a renegociação | ~200 + ~200 |
| os primeiros pacotes chegam a quem assiste, que pede a chave | ~470 |
| **o pedido espera a vez da chave da publicação** (corrigido) | **~390** |
| a chave chega | ~60 |

- **O rastro do motor de quem transmite:** o pedido da publicação saiu em t+0,26 s, livre. Os de quem assiste, a partir de t+1,95 s, ficaram presos em «cedo» até t+2,34 s, e a chave chegou em t+2,41 s.
- **O teste novo** `quem_assiste_logo_ve_a_primeira_chave_sem_esperar_a_vez`, no SFU de teste: 2,06 s antes da correção, 1,0 a 1,2 s depois. Com a correção, a chave chega ~40 ms depois do pedido.
- **Pela API crua** (`nuvem_real abertura`), a Cloudflare assina em 0,8 a 1,1 s mesmo com a mídia começando junto do pedido. Uma sonda que desiste em 500 ms piora (3 a 9 s, porque cada nova tentativa paga a espera de novo).
- **O `tracks/new` de ~8,4 s** que aparece em toda rodada é a sonda do som da tela, que termina em `empty_track_error`. Ela não segura a tela. O servidor a refaz a cada ~9 s enquanto a faixa existir; é custo de API, não de imagem.
- **O que resta** são as idas e voltas da API. A maior que sobra dá para cortar: a sessão da sonda poderia vir aberta de antes (~270 ms). Não foi feito, porque já passa do critério e mexeria na condução.

### As rajadas

- **A janela de NACK do `str0m` (`MAX_MISORDER` = 100) não perde vídeo.** Com o rastro do registro de NACK, por registro:
  - os pacotes que saem da janela sem nenhum NACK são todos de registros que nunca mandam NACK: a voz, que não negocia NACK;
  - um pacote de vídeo abandonado depois dos 5 NACKs aparece no máximo uma vez a cada três rodadas.
- **Do lado de quem transmite, a Cloudflare pede cada pacote perdido uma ou duas vezes:** em três rodadas, 388 pedidos únicos, 160 segundos pedidos e 59 terceiros ou mais, só numa rodada. Nenhum pedido caiu fora do cache de RTX.
- **Cada travada é uma cadeia quebrada:** os pedidos de chave acompanham as travadas (5 chaves para 9 travadas no lote final; 6 para 6 num lote anterior). A quebra vem de um quadro que expira no `str0m` depois de `ESPERA_PELA_RETRANSMISSAO` (500 ms) sem a retransmissão: a recuperação precisa da subida (quem transmite → borda) **e** da descida (borda → quem assiste), cada uma com a ida e volta real e a própria rajada.
- **O caminho de hoje, neste banco, roda no mesmo computador** (RTT ~0), e cada NACK volta antes de a rajada acabar. Entre duas casas, ele também cruza a internet, e essa vantagem diminui. Este banco não mede isso.
- **A variação é grande:** a nuvem fez 6, 2, 0 e 9 travadas em lotes diferentes, com o mesmo modelo de perda; o caminho de hoje, de 0 a 3.

## As medidas

O banco é o da onda 3 (`nuvem_real medir`): o `Daemon` e o `Enlace` do produto, a perda injetada por fora nos dois sentidos, a carga a 85% do teto, 3 s de aquecimento sem perda e 20 s medidos. A coluna nova «abrir» vai do começo da transmissão à primeira chave em quem assiste. Ela inclui a folga de 1,5 s da onda 3, salvo no lote do tempo de abrir (`--folga-ms 0`). A rede até a Cloudflare estava limpa: `networkQuality` com 124 Mbit/s de subida e 23 ms de RTT de base, logo antes.

**Lote 1** (semente 20261203), as três perdas:

| caminho | perda | rodadas | exibidos/gerados | quadro mediana (ms) | quadro p95 (ms) | travadas | parado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos de chave | kbps de quem transmite | kbps de quem assiste | teto mediano (kbps) | datagramas perdidos | quedas da nuvem | abrir mediana (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | 0% | 5 | 3015/3015 | 30,4 | 45,8 | 0 | 0 | 0,0% | 0,8 | 1,6 | 0 | 0 | 2369 | 2383 | 2131 | 0,00% | 0 | 1552 |
| nuvem (Cloudflare) | 0% | 5 | 2994/2995 | 35,8 | 52,3 | 2 | 974 | 0,1% | 17,7 | 26,0 | 2 | 2 | 2794 | 2816 | 1940 | 0,00% | 0 | 3256 |
| hoje (anfitrião) | 3% aleatória | 5 | 3012/3015 | 34,5 | 78,8 | 0 | 0 | 6,1% | 0,8 | 1,5 | 0 | 0 | 2318 | 2269 | 2395 | 3,06% | 0 | 1552 |
| nuvem (Cloudflare) | 3% aleatória | 5 | 3003/3016 | 57,7 | 137,8 | 4 | 861 | 5,4% | 16,5 | 52,1 | 0 | 0 | 1785 | 1752 | 1440 | 2,88% | 0 | 3294 |
| hoje (anfitrião) | 3% rajadas (20 ms) | 5 | 2953/2955 | 34,5 | 82,4 | 3 | 2259 | 5,7% | 0,8 | 1,5 | 3 | 3 | 2464 | 2384 | 2473 | 2,96% | 0 | 1553 |
| nuvem (Cloudflare) | 3% rajadas (20 ms) | 4 | 2330/2334 | 33,1 | 111,5 | 9 | 4013 | 5,8% | 16,8 | 25,3 | 5 | 5 | 2131 | 2067 | 1449 | 2,70% | 0 | 3397 |

Uma rodada da nuvem em rajadas falhou com «a nuvem caiu no aquecimento» e não conta: são 4 rodadas, 80 s.

**Lote 2** (semente 20261303), a aleatória e as rajadas:

| caminho | perda | rodadas | exibidos/gerados | quadro mediana (ms) | quadro p95 (ms) | travadas | parado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos de chave | kbps de quem transmite | kbps de quem assiste | teto mediano (kbps) | datagramas perdidos | quedas da nuvem | abrir mediana (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| hoje (anfitrião) | 3% aleatória | 5 | 3014/3015 | 40,2 | 80,6 | 0 | 0 | 5,7% | 0,5 | 1,2 | 0 | 0 | 2444 | 2381 | 2134 | 3,04% | 0 | 1553 |
| nuvem (Cloudflare) | 3% aleatória | 5 | 3009/3015 | 47,1 | 121,4 | 1 | 214 | 6,3% | 16,7 | 22,0 | 0 | 0 | 1746 | 1720 | 1295 | 3,00% | 0 | 3242 |
| hoje (anfitrião) | 3% rajadas (20 ms) | 5 | 2993/2995 | 39,8 | 82,7 | 2 | 945 | 5,7% | 0,7 | 1,4 | 1 | 1 | 2695 | 2611 | 3182 | 2,71% | 0 | 1552 |
| nuvem (Cloudflare) | 3% rajadas (20 ms) | 5 | 2808/2809 | 41,0 | 125,7 | 10 | 8244 | 5,4% | 17,4 | 24,4 | 9 | 9 | 2644 | 2575 | 3154 | 2,72% | 0 | 3392 |

**O tempo de abrir**, só a nuvem, sem perda, quem assiste pedindo logo (`--folga-ms 0`), 7 rodadas de 5 s:

| rodada | 1 | 2 | 3 | 4 | 5 | 6 | 7 | mediana |
|---|---|---|---|---|---|---|---|---|
| do começo da transmissão à primeira chave (ms) | 1435 | 1434 | 1488 | 2050 | 1693 | 1849 | 1636 | **1636** |

Num lote anterior, no mesmo dia, depois da correção da chave: 1745, 1901, 1895, 1842, 1845 (mediana 1845). Antes dela: 2465, 2411, 2609, 2611, 2712 (mediana 2609).

## Contra os critérios da N13

| critério | medido | passa? |
|---|---|---|
| a estimativa sem perda passa de 2,5 Mbit/s | teto mediano 1,94 Mbit/s (estimativa ~2,3); banda média 2,8 Mbit/s; rodadas de 1,0 a 4,2 Mbit/s. Num lote de 2 rodadas logo antes: 4,2 Mbit/s e teto 5,5 Mbit/s. Era 0,72 Mbit/s de teto | **na média sim, na mediana do teto não** |
| com 3% de perda, a estimativa chega a 80% da de hoje | teto: 60% (lote 1) e 61% (lote 2); banda de quem transmite: 77% e 71%. Era 37% | **não** |
| em rajadas, a nuvem não trava mais que hoje (5×20 s) | lote 1: 9 travadas e 4,0 s em 80 s, contra 3 e 2,3 s em 100 s; lote 2: 10 e 8,2 s, contra 2 e 0,9 s | **não** |
| a tela pela nuvem abre em menos de 2 s na mediana | 1636 ms (7 rodadas); 1845 ms num lote anterior | **sim** |
| o atraso dentro dos tetos (+100 ms na tela, +50 ms na voz) | tela de −1 a +23 ms na mediana (p95 até +59 ms, com perda aleatória); voz +16 a +17 ms | **sim** |

### Por que a banda com perda não chega a 80%

- **A estimativa pela nuvem é bimodal sob perda.** Nas 10 rodadas com 3% aleatória, a nuvem deu teto de 1,24 a 1,44 Mbit/s em 7 e de 2,36 a 4,19 Mbit/s em 3. Numa rodada isolada, ela deu 3,48 Mbit/s, contra 3,06 hoje. Ou a sondagem do começo acerta e a estimativa sobe até perto da taxa desejada, ou ela fica perto da semente.
  - A semente é a mesma nos dois caminhos (`semear_a_midia`), e não houve troca de fonte nessas rodadas (o rastro do motor não registrou nenhuma).
  - O caminho de hoje também é bimodal (2,0 a 2,7 contra 3,4 a 3,5 Mbit/s), mas o modo baixo dele fica bem acima do da nuvem (1,24 a 1,44).
- **A suspeita, não provada:** com perda, o controle por perda do `str0m` só deixa subir pelas sondas, e uma sonda pela borda (ida e volta real, jitter da internet) tem menos chance de passar do que uma neste computador. Para provar, falta contar sondas mandadas, aceitas e recusadas por rodada.
- **Com a mesma banda, a nuvem trava mais.** No lote 2 em rajadas, os dois caminhos ficaram com o mesmo teto (3,15 contra 3,18 Mbit/s), e a nuvem travou 10 vezes contra 2. A comparação da onda 3 (0,72 contra 1,93 Mbit/s) favorecia a nuvem, com quadros menores. Aqui as cargas são iguais, e a diferença é do caminho.

### Por que as rajadas não passam

- As hipóteses do plano foram descartadas com evidência, na seção das causas acima:
  - a janela de NACK não perde vídeo;
  - a Cloudflare pede de novo o que perdeu;
  - o cache de RTX tem tudo o que é pedido.
- O que fica é estrutural ao banco: duas pernas com a própria ida e volta até a borda e a própria rajada, contra uma perna de RTT ~0 no caminho de hoje. A quebra acontece quando um quadro espera mais que `ESPERA_PELA_RETRANSMISSAO` (500 ms).
- As travadas sobem com a banda: no lote 2, as rodadas da nuvem a 1,2–1,5 Mbit/s fizeram 0 e 1 travada, e as a 3,3–3,6 Mbit/s fizeram 2, 3 e 4.
- **O que se pode tentar, não feito aqui:**
  - mandar a retransmissão de um pacote pedido duas vezes espaçada além da rajada (~30 ms);
  - medir o caminho de hoje entre duas casas, onde ele também cruza a internet, antes de concluir que a nuvem trava mais na vida real.

## Como rodar (N13)

```text
set -a; . ~/.seele-prova-nuvem.env; set +a
export SEELE_PASTA_DA_CREDENCIAL=<pasta num disco de RAM>
cargo build -p seele-conformance --example nuvem_real
# os critérios
target/debug/examples/nuvem_real medir --caminhos hoje,nuvem --perdas nenhuma,aleatoria,rajadas \
    --rodadas 5 --segundos 20 [--semente 20261303] [--json <arquivo>]
# o tempo de abrir, com quem assiste pedindo logo
target/debug/examples/nuvem_real medir --caminhos nuvem --perdas nenhuma --rodadas 7 --segundos 5 --folga-ms 0
# a API crua: quanto a Cloudflare leva para assinar conforme a mídia começa
target/debug/examples/nuvem_real abertura 3
```

O registro das chamadas à API, no fim de cada `medir`, traz agora o instante, as faixas pedidas e os erros da resposta (`faixa:empty_track_error`, `renegociar`): é dele que sai a decomposição do tempo de abrir.
