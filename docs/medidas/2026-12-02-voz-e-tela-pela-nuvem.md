# A voz e a tela pela nuvem: a prova (N1)

**Data:** 2026-12-02 · **Ramo:** `feat/nv-prova` (a partir de `feat/alcance-e-conta`, com a N2 e a N3 já integradas) · **Plano:** `docs/superpowers/plans/2026-12-02-voz-e-tela-pela-nuvem.md`, parte N1 · **Desenho:** `docs/superpowers/specs/2026-12-02-tela-pela-nuvem-design.md`

**O que responde:** se uma voz Opus e uma tela H.264 **cifradas quadro a quadro** passam por um SFU com a API do Cloudflare Realtime e são decifradas e tocadas do outro lado, a partir do `str0m` e do navegador (Chromium e WebKit); que bytes do H.264 precisam ficar em claro; e quanto atraso e quantas travadas a nuvem soma, com 0% e 3% de perda, contra o caminho de hoje.

**Estado:** **a cifra passa** pelo `str0m`, pelo Chromium e pelo WebKit e pelo SFU de teste da N2 (que repassa RTP pacote a pacote, como a Cloudflare), **depois de um ajuste no `bytes_em_claro` da N3** (abaixo, «Para a N3»). **Falta a Cloudflare real:** a credencial do dono ainda não chegou, e com ela faltam o atraso e as travadas contra a nuvem de verdade e as duas respostas que a N2 pediu. Tudo está pronto para rodar (ver «Como rodar»); esta medida ganha as seções da Cloudflare quando a credencial existir.

## Conclusão

1. **O quadro inteiro cifrado não passa** em lugar nenhum (nem no `str0m`, nem nos navegadores, com ou sem SFU). O H.264 precisa de um começo em claro.
2. **Só o cabeçalho da unidade NAL em claro (a regra da N3 até aqui) passa no `str0m` e não passa nos navegadores:** o desempacotador do Chromium e do WebKit lê o começo do cabeçalho da fatia antes da transformação que decifra. Com esse começo em claro (o `first_mb_in_slice`, o `slice_type` e o `pic_parameter_set_id`, de 1 a 2 bytes), **passa tudo**: ~28 quadros/s, 0 falha de decifração, 0 travada, nos dois motores, pelo caminho direto e pelo SFU de teste. O `bytes_em_claro` foi ajustado assim (commit `9e0ee4d8`, com o aval do coordenador).
3. **A voz Opus cifrada inteira passa** em todos os casos (50 pacotes/s decifrados, nenhuma falha).
4. **O SFU de teste nunca leu nada:** nem a marca que vai dentro de cada quadro nem o enchimento da voz aparecem nas cargas que ele viu, e na forma clara aparecem (o teste `a_forma_da_n3_passa_pelo_str0m_e_pelo_sfu_de_teste_sem_ser_lida`).
5. **Local, o salto a mais custa pouco:** pelo SFU de teste, contra o caminho de hoje na mesma máquina, o quadro soma 2–4 ms de mediana sem perda e ~9 ms a 3%, a voz ~1,5 ms, e as travadas a 3% **não pioram** (0 contra 1 em 3 rodadas de 20 s, na forma da N3). O número que decide (b) e (c) do critério é o da Cloudflare, que falta.

## O critério de parada do desenho

O desenho volta ao dono se (a) a cifra não passar pelo SFU, (b) o atraso mediano a mais, contra o caminho de hoje na mesma rede, passar de **100 ms na tela ou 50 ms na voz**, ou (c) as travadas a 3% de perda forem piores que as de hoje.

- **(a) A cifra passa pelo SFU:** **sim** no SFU de teste (o `str0m` e os dois navegadores), com o `bytes_em_claro` ajustado. Na Cloudflare: **pendente** (a credencial).
- **(b) O atraso a mais:** local, muito abaixo do teto (tela +2 a +9 ms, voz +1,5 ms). Na Cloudflare: **pendente**.
- **(c) As travadas a 3%:** local, não pioram. Na Cloudflare: **pendente**.

## Para a N3

- **O que fica em claro no H.264** (o `bytes_em_claro` de `seele_proto::cifra_de_midia`, ajustado nesta parte com o aval do coordenador, commit `9e0ee4d8`): tudo até o cabeçalho da primeira unidade NAL de fatia (tipos 1 a 5), inclusive — os códigos de início, o SPS, o PPS e o SEI de antes dela —, **e o começo do cabeçalho da fatia até o `pic_parameter_set_id`** (`first_mb_in_slice`, `slice_type`, `pic_parameter_set_id`, em Exp-Golomb, 7.3.3 do H.264, pulando o `03` da prevenção de emulação), estendido até um byte que não é zero. Na prática, 1 ou 2 bytes depois do cabeçalho da unidade: `0x9a` numa fatia P do OpenH264, `0x88 0x84` numa IDR com `slice_type` 7.
- **Por quê:** o desempacotador H.264 do Chromium (151) e do WebKit (26.5) lê o começo do cabeçalho da fatia **antes** da `RTCRtpScriptTransform` de quem assiste. Com só o byte do cabeçalho da unidade em claro (a regra de antes), cerca de metade dos quadros não chega à transformação e quase nada decodifica (1 a 9 quadros apresentados em 5 s, contra ~140), no caminho direto e pelo SFU; com o cabeçalho da unidade e mais 1 byte, ou mais, passa tudo (tabela abaixo). O `str0m` não olha dentro da fatia, e passa com qualquer uma das formas NAL.
- **O que esses bytes dizem:** que a primeira fatia começa no macrobloco 0, se é I ou P, e o número do PPS (quase sempre 0). Nada da imagem. O SPS e o PPS (resolução, perfil) já estavam em claro.
- **Por que «até um byte que não é zero»:** a prevenção de emulação da parte cifrada começa contando do zero; um claro terminado em `00` seguido de uma cifra que começa em `00 01` formaria um código de início.
- **A regra só lê bytes que ficam em claro**, então quem recebe acha o mesmo número no quadro cifrado. A única exceção é um cabeçalho de fatia cortado pelo fim do quadro (H.264 inválido): quem recebe lê cifra onde quem mandou não tinha nada, e o quadro não decifra. O proptest pula esse caso; nos outros, o mesmo número dos dois lados e nenhum código de início depois do claro continuam provados.
- **O cabeçalho que funcionou:** os 9 bytes no fim (época u8, contador u64), depois da etiqueta de 16, como a N3 já fazia. Nenhum SFU, nenhum empacotador e nenhum navegador reclamou do tamanho nem da posição.
- **O AAD não mudou:** o SPS e o PPS dentro dele passaram nos dois navegadores e no `str0m`. (A prova chegou a tirá-los na sua cifra descartável por precaução — um empacotador que reescrevesse o VUI do SPS derrubaria todo quadro-chave —, e não foi preciso.)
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

### Na Cloudflare

**Pendente** (a credencial).

## Para a N2 (o que ela pediu para conferir na Cloudflare)

**Pendente** (a credencial). O exemplo já faz as duas conferências (`--conferir-api`) e imprime só a forma das descrições (sem endereços nem segredo):

1. **O que a Cloudflare devolve com um segredo errado** no `sessions/new` (o estado HTTP e o corpo). O SFU de teste dá 401 com `errorCode`.
2. **Todas as mídias de quem assiste paradas:** fecha à força as duas faixas assinadas, lê a sessão (`GET`), assina de novo e diz se a oferta nova tem o `a=group` e se o `str0m` a aceita. No SFU de teste a conferência roda inteira (teste `a_conferencia_da_api_roda_inteira_contra_o_sfu_de_teste`): depois do fechamento a sessão fica sem faixas, e a oferta nova mantém as mídias velhas como `sendonly` (não paradas), com o `a=group` das quatro, e o `str0m` aceita.

## O que ficou de fora

- **Do `str0m` para o navegador e do navegador para o `str0m`** (o app transmitindo e a página assistindo): cada lado foi provado com ele mesmo; a ponte entre os dois é da N6 e da N7. A forma é a mesma byte a byte, então o que falta provar é o caminho, não a cifra.
- **A perda no navegador** (ver «O banco»).
- **O teto de retransmissão do `str0m`** (`DEFAULT_RTX_RATIO_CAP`, 15% dos bytes do último segundo, já descrito em `2026-11-10-rtp-sob-perda.md`): uma chave de 120 KiB a 3% de perda muitas vezes não se completa e a imagem fica parada até a próxima. Aparece igual na forma clara e na cifrada (5 rodadas de 10 s a 3%: 4 travadas e 3,3 s congelados na clara, 2 e 1,9 s na NAL), então não é da cifra; mas pesa nas travadas dos dois caminhos.
- Simulcast, a sala pessoal, as máquinas do SEELE (fora do plano).
