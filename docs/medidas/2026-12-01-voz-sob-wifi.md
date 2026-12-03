# Voz sob Wi-Fi emulado: SCTP de hoje × RTP × RTP+FEC, e o jitter buffer

**Data:** 2026-12-01 · **Árvore:** worktree descartável `/Users/dev-alexandre/SEELE/worktrees/medicao-voz`, `origin/main` = `fdeaab74` (SEELE 1.2.0), mais dois exemplos novos e um dev-dependency, **sem commit**. Nada de produto foi alterado. Não houve rede externa, release, VPS nem ponto de encontro.
**O que é:** uma medição, não uma decisão. São 60 células de rede (6 perfis × 2 transportes × 5 sementes × 60 s, ~15 000 quadros por linha), cada trace reproduzido no `JitterBuffer` real do `seele-voz` em 4 fases de relógio (2,5/7,5/12,5/17,5 ms).

## Conclusão (5 linhas)

1. **Hipótese 1 (SCTP) não se sustenta para voz sozinha.** A (canal `voz` do enlace real) ≈ B (RTP) em perda, lacunas e atraso, em todos os perfis. Não houve nenhum "SCTP sem espaço" nem recusa. O cwnd fica preso em 4×MTU, há ~37 fast-retransmits e 3 RTOs por minuto, e isso não move o atraso da voz. O único custo visível é de até +0,16 pp de perda (empacotamento de quadros).
2. **O picote no Wi-Fi emulado vem da própria rede.** As rajadas de perda dão cerca de 3/4 das lacunas audíveis (≥ 60 ms) e as travadas do rádio cerca de 1/4. Nenhum transporte tira isso.
3. **FEC in-band (hipótese 2) é o que mais ajuda.** Com 5% de perda aleatória, os lugares não tocados caem de 5,1% para 0,24%. No Wi-Fi a 3% em rajada, caem de 3,8% para 2,5%, e as lacunas de 18 para 11 por minuto (−40%). O custo de banda medido com o libopus real é zero (115 contra 117 B/pacote a 48 kbps). Depende de `decode_fec` no receptor, que hoje não existe.
4. **O alvo do buffer (hipótese 3) não é o problema do picote.** Fixar o alvo em 60–80 ms quase não muda as lacunas (18,3 → 17,0/min no wifi3 com alvo fixo de 80 ms). Ele só absorve parte das travadas (4,2 → 3,0/min). O defeito real do buffer é outro: depois de cada travada ele toca tudo atrasado e drena devagar. Na fala contínua isso dá atraso p50 de ~130 ms e ~15 emendas de 20 ms por minuto; com pausas de fala, ~85 ms e ~3 por minuto.
5. **Ordem sugerida:** (a) FEC ligado + `decode_fec` + perda esperada; (b) rever a drenagem do buffer depois de uma travada; (c) persistir as métricas da chamada para saber o que aconteceu de fato. Mudar a voz para RTP não compra nada à voz sozinha (com tela ou arquivo disputando o SCTP pode ser outra história, e isso **não foi medido**).

## O banco

- **A, o de hoje:** `Ponta`/`Conexao` reais do `seele-enlace` (ICE, DTLS e SCTP inteiros), voz por `send_datagram` (canal `voz`, unordered, MaxRetransmits 0). O `ctl` leva, nos dois sentidos, um relatório de ~90 B por segundo e um Ping de 30 B a cada 5 s. Esse tráfego de controle é **sintético**: não são as mensagens reais da sessão.
- **B, RTP:** dois `Rtc` do str0m 0.24.1 (`config_de_rtc_cru`), uma trilha Opus `SendOnly`, `reordering_size_audio = 0`. O RTCP volta pelo cano. Não há `ctl` em paralelo (ele não está no caminho do RTP).
- **C, B + FEC:** os mesmos traces do B, com a recuperação **modelada** na reprodução. Um quadro perdido (ou mais tardio que o seguinte) entra no buffer na chegada do pacote seguinte, como faria o LBRR do pacote n+1. Só o último quadro de uma rajada se recupera. Se o buffer já passou do lugar, a cópia chega tarde e é descartada, então o custo de profundidade que o ADR 0010 aponta aparece sozinho. O tamanho no fio é o mesmo (ver a verificação com o libopus real abaixo).
- **Carga:** 50 pacotes/s de 132 B (Opus 48 kbps / 20 ms = ~117 B, mais o cabeçalho), no relógio. Um sentido medido (quem liga → anfitrião).
- **O cano Wi-Fi** é uma cópia adaptada do `Cano` de `seele_enlace::teste`, em loopback, FIFO e sem reordenar:
  - Gilbert-Elliott **no tempo** (e não por pacote, para A e B verem os mesmos episódios apesar de o SCTP mandar mais pacotes): estado ruim de média 60 ms, 80% de perda dentro dele, estado bom calculado para dar a perda média.
  - Jitter uniforme somado a um atraso fixo.
  - **Travadas do rádio:** em média uma a cada 8 s, durando U(100, 200) ms. Tudo o que sairia durante a travada fica preso até o fim dela.
  - A linha do tempo de episódios é a mesma nos dois sentidos (um rádio só).
- **Perfis** (valores de um sentido):

| perfil | atraso fixo | jitter | perda | travadas |
|---|---|---|---|---|
| limpo | 1 ms | — | — | — |
| wifi1 | 2 ms | 5–40 ms | GE média 1% | sim |
| wifi3 | 2 ms | 5–40 ms | GE média 3% | sim |
| aleat5 | 2 ms | 0–2 ms | 5% Bernoulli | — |
| inet+wifi2 | 22 ms (RTT ≈ 50–100 ms) | 5–40 ms | GE média 2% | sim |
| wifi-sem-perda (controle) | 2 ms | 5–40 ms | — | sim |

- **Métricas, depois do `JitterBuffer` real** (`JitterConfig::default()`, a do produto, e alvos fixos de 60 e 80 ms):
  - **não tocados %:** fração dos lugares, depois do início, que não tocaram um quadro (Conceal, Silence ou Starved: tudo isso se ouve como falta, porque quem fala não parou);
  - **lacunas:** corridas de ≥ 3 lugares seguidos sem tocar (≥ 60 ms);
  - **atraso:** da saída do pacote até o tique que o toca, ou seja rede + buffer. Não inclui captura, codificação nem os buffers do dispositivo;
  - **alvo médio** do buffer e **emendas/min** (`descartes_por_atraso`: cada uma é um corte de 20 ms na fala).

## Rede crua (antes do buffer), 5 sementes × 60 s

| perfil | transporte | perda de quadros % | perda de pacotes UDP no cano (ida) % | rede p50 ms | p95 | p99 | máx |
|---|---|---|---|---|---|---|---|
| limpo | A SCTP | 0,00 | 0,00 | 2,4 | 2,6 | 2,6 | 7 |
| limpo | B RTP | 0,00 | 0,00 | 2,4 | 2,5 | 2,6 | 16 |
| wifi1 | A SCTP | 1,08 | 1,05 | 26,7 | 42,2 | 96,4 | 223 |
| wifi1 | B RTP | 1,09 | 1,10 | 26,4 | 42,0 | 102,0 | 230 |
| wifi3 | A SCTP | 3,26 | 3,10 | 26,8 | 42,1 | 98,2 | 217 |
| wifi3 | B RTP | 3,18 | 3,17 | 26,2 | 41,9 | 99,2 | 230 |
| aleat5 | A SCTP | 5,13 | 5,08 | 4,7 | 5,8 | 5,9 | 11 |
| aleat5 | B RTP | 5,10 | 5,08 | 4,6 | 5,8 | 5,8 | 12 |
| inet+wifi2 | A SCTP | 2,37 | 2,29 | 47,1 | 62,3 | 121,0 | 241 |
| inet+wifi2 | B RTP | 2,49 | 2,45 | 46,5 | 62,0 | 119,9 | 241 |
| wifi-sem-perda | A SCTP | 0,00 | 0,00 | 26,9 | 42,3 | 108,5 | 227 |
| wifi-sem-perda | B RTP | 0,00 | 0,00 | 26,6 | 42,1 | 105,3 | 233 |

No A, em todas as 30 células: `voz_nao_saiu` (SCTP sem espaço) = 0, recusas de `send_datagram` = 0, `voz_descartada` no anfitrião = 0. A perda de quadros do A fica 0,03 a 0,16 pp acima da perda de pacotes. É compatível com o SCTP empacotar dois quadros num pacote depois de um aperto do cwnd: um pacote perdido leva os dois. É pequeno.

## Depois do buffer: perfil × transporte

### Buffer do produto, fala contínua (o pior caso: sem DTX para drenar)

| perfil | transporte | não tocados % | lacunas ≥60 ms /min | ms em lacunas /min | maior lacuna ms | atraso p50 | p95 | p99 | alvo médio ms | emendas /min |
|---|---|---|---|---|---|---|---|---|---|---|
| limpo | A SCTP | 0,00 | 0,00 | 0 | 0 | 33 | 41 | 41 | 23 | 0,0 |
| limpo | B RTP | 0,00 | 0,00 | 0 | 0 | 32 | 41 | 41 | 23 | 0,0 |
| limpo | C RTP+FEC | 0,00 | 0,00 | 0 | 0 | 32 | 41 | 41 | 23 | 0,0 |
| wifi1 | A SCTP | 1,76 | 7,55 | 706 | 180 | 128 | 209 | 224 | 48 | 15,6 |
| wifi1 | B RTP | 1,78 | 8,30 | 724 | 200 | 131 | 209 | 226 | 48 | 15,7 |
| wifi1 | C RTP+FEC | 1,32 | 6,80 | 577 | 180 | 130 | 209 | 226 | 48 | 15,9 |
| wifi3 | A SCTP | 3,90 | 18,00 | 1440 | 200 | 132 | 211 | 227 | 48 | 16,4 |
| wifi3 | B RTP | 3,81 | 18,30 | 1515 | 200 | 134 | 210 | 235 | 49 | 15,5 |
| wifi3 | C RTP+FEC | 2,49 | 10,90 | 922 | 180 | 133 | 210 | 236 | 50 | 15,4 |
| aleat5 | A SCTP | 5,13 | 0,40 | 28 | 80 | 36 | 45 | 46 | 23 | 0,0 |
| aleat5 | B RTP | 5,10 | 0,20 | 12 | 60 | 33 | 42 | 43 | 23 | 0,0 |
| aleat5 | C RTP+FEC | **0,24** | 0,00 | 0 | 40 | 36 | 43 | 47 | 24 | 0,0 |
| inet+wifi2 | A SCTP | 2,97 | 12,15 | 1087 | 200 | 153 | 223 | 243 | 49 | 13,9 |
| inet+wifi2 | B RTP | 3,06 | 14,70 | 1275 | 180 | 153 | 220 | 241 | 48 | 13,7 |
| inet+wifi2 | C RTP+FEC | 2,12 | 9,90 | 851 | 180 | 152 | 215 | 241 | 49 | 14,2 |
| wifi-sem-perda | A SCTP | 0,81 | 4,30 | 403 | 180 | 129 | 210 | 234 | 49 | 20,6 |
| wifi-sem-perda | B RTP | 0,76 | 4,20 | 376 | 160 | 127 | 201 | 235 | 49 | 20,3 |

### Buffer do produto, fala com pausas (3 s de fala, 1 s de DTX, sintético)

| perfil | transporte | não tocados % | lacunas /min | atraso p50 | p95 | p99 | alvo médio | emendas /min |
|---|---|---|---|---|---|---|---|---|
| wifi1 | A SCTP | 2,23 | 7,90 | 80 | 196 | 221 | 46 | 1,9 |
| wifi1 | B RTP | 2,22 | 8,35 | 82 | 199 | 219 | 46 | 1,9 |
| wifi1 | C RTP+FEC | 1,74 | 6,55 | 82 | 199 | 219 | 46 | 1,9 |
| wifi3 | A SCTP | 4,63 | 16,35 | 86 | 203 | 226 | 49 | 3,4 |
| wifi3 | B RTP | 4,63 | 17,65 | 86 | 191 | 232 | 48 | 3,8 |
| wifi3 | C RTP+FEC | 3,30 | 11,55 | 86 | 196 | 232 | 49 | 3,9 |
| aleat5 | B RTP | 5,11 | 0,20 | 33 | 42 | 43 | 23 | 0,0 |
| aleat5 | C RTP+FEC | 0,27 | 0,00 | 36 | 43 | 47 | 25 | 0,0 |
| inet+wifi2 | A SCTP | 3,69 | 12,60 | 108 | 218 | 244 | 48 | 3,4 |
| inet+wifi2 | B RTP | 3,76 | 14,95 | 106 | 211 | 240 | 48 | 2,4 |
| inet+wifi2 | C RTP+FEC | 2,76 | 10,50 | 106 | 210 | 240 | 48 | 3,2 |
| wifi-sem-perda | B RTP | 1,12 | 4,60 | 82 | 195 | 225 | 46 | 5,4 |

(Com pausas o "não tocados %" sobe um pouco porque o denominador perde os 25% de lugares de pausa. As lacunas por minuto são comparáveis.)

### Quanto só o buffer resolve: alvo fixo, fala contínua

| perfil | transporte | produto: não tocados % / lacunas/min / p50 | fixo 60 | fixo 80 |
|---|---|---|---|---|
| wifi1 | B RTP | 1,78 / 8,30 / 131 | 1,73 / 8,20 / 132 | 1,57 / 7,45 / 150 |
| wifi3 | A SCTP | 3,90 / 18,00 / 132 | 3,85 / 17,50 / 133 | 3,69 / 16,65 / 152 |
| wifi3 | B RTP | 3,81 / 18,30 / 134 | 3,79 / 18,20 / 134 | 3,60 / 16,95 / 151 |
| wifi3 | C RTP+FEC | 2,49 / 10,90 / 133 | 2,48 / 10,80 / 134 | 2,31 / 9,85 / 151 |
| inet+wifi2 | B RTP | 3,06 / 14,70 / 153 | 2,96 / 14,30 / 153 | 2,79 / 13,50 / 172 |
| wifi-sem-perda | B RTP | 0,76 / 4,20 / 127 | 0,72 / 4,10 / 128 | 0,53 / 2,95 / 146 |
| limpo | B RTP | 0 / 0 / 32 | 0 / 0 / 52 | 0 / 0 / 72 |

Um alvo maior só compra latência: corta ~1 lacuna por minuto (a parte das travadas) e não toca nas rajadas de perda.

## FEC com o libopus real (verificação do modelo do C)

`opus_fec`: fala sintetizada localmente com `say -v Luciana` (31,9 s, 48 kHz mono), codificada com os parâmetros do produto (48 kbps, 20 ms, VoIP, DTX), perdendo 1 de cada 10 quadros com voz (isolados, 159 perdas). A comparação é contra a decodificação sem perda.

| encoder | bytes/pacote (com voz) | kbps | SNR seg. PLC | SNR seg. `decode_fec` |
|---|---|---|---|---|
| FEC desligado (o produto) | 117,1 | 46,8 | 4,0 dB | — |
| FEC ligado, perda esperada 3% | 114,9 | 46,0 | 4,2 dB | **17,1 dB** |
| FEC ligado, perda esperada 5% | 115,0 | 46,0 | 4,2 dB | **17,1 dB** |
| FEC ligado, perda esperada 10% | 115,2 | 46,1 | 4,2 dB | **17,8 dB** |

O LBRR sai a 48 kbps, não aumenta o pacote (o libopus o tira do mesmo orçamento) e recupera o quadro perdido muito melhor que o PLC. O `shiguredo_opus` 2026.2.0 aceita `inband_fec = Enabled` e `packet_loss_perc` **na construção** (não tem setter em tempo de execução, como o ADR 0010 já dizia) e expõe `decode_fec`/`decode_fec_f32`. **Não medido:** quanto o LBRR tira da qualidade dos quadros que chegam (o orçamento é dividido).

## O que acontece depois de uma perda no A (log do `sctp_proto`, wifi3, semente 1, 60 s)

Corrida separada com `RUST_LOG=sctp_proto=trace`. Os eventos estão em `artefatos/sctp-wifi3-a-1-eventos.log`.

| lado | fast retransmit (FR) | T3-rtx (RTO) | mensagens abandonadas (PR-SCTP) |
|---|---|---|---|
| quem liga (manda a voz) | 37 | 3 | 118 |
| anfitrião (só `ctl`) | 0 | 4 | 0 |

- O cwnd fica no piso: em 38 das 41 atualizações, cwnd = ssthresh = 4360 B (4×MTU de 1090). Nas 3 do RTO, cai a 1090 B (1 MTU) e volta a 4360 em ~0,5 s pelo próximo FR. Como a voz usa ~8 KB/s e o inflight é de 400 a 3000 B, quase nunca esbarra no cwnd.
- **RTO_MIN do sctp-proto 0.10.7 = 1000 ms** (RTO_INITIAL 3000). Os 3 RTOs de quem liga não coincidem com piora da voz: no ±0,5 s em volta de cada um, o atraso máximo da voz foi de 43–44 ms e a perda de 0–1 quadro em 50. O alinhamento entre o relógio do log e o do trace é aproximado (~0,1–0,5 s).
- Os 4 RTOs do anfitrião são o `ctl` sozinho: sem outro DATA atrás para gerar SACK com lacuna, uma mensagem perdida do `ctl` espera o RTO de 1 s. Isso atrasa controle e estatística em ~1 s por perda, **não a voz**. Com DTX (sem voz saindo), o mesmo valeria para o `ctl` de quem fala.

## O mecanismo da latência no buffer (o achado inesperado)

Tique a tique (`serie`, wifi-sem-perda, B, semente 1):

```
t=23538 Play 1174 atraso 60   prof 0   alvo 40.8
t=23558..23678 Starved ×7                      ← travada de ~150 ms: lacuna de 140 ms
t=23698 Play 1175 atraso 198  prof 180 alvo 62.8   ← a rajada chega; toca tudo, atrasado
...
t=39298 Play 1958 atraso 139  prof 100 alvo 48.3 emendas 4   ← 16 s depois, ainda +80 ms
```

Antes da travada o buffer anda no limite: depois de tocar, a profundidade é de 0–40 ms. Durante a travada ele passa fome (isso é a lacuna). Quando os quadros presos chegam, ele não descarta os vencidos (`tardios` = 0, `buraco_pulado` = 0) e toca todos com ~200 ms de atraso. Depois o excesso medido pelo **piso** da janela fica entre 1 e 2 quadros (o jitter faz o piso descer), que é o regime de "deriva": uma emenda espera até 6 s por uma pausa (`ADIAMENTO_DA_EMENDA_TICKS = 300`). Sem pausa, sai ~1 quadro a cada 4–6 s, e a próxima travada (~8 s) chega antes de o atraso voltar. Daí o p50 de ~130 ms com alvo de 48 ms, e as ~15 emendas de 20 ms por minuto na fala contínua. Com pausas de DTX, a pausa paga o excesso e o p50 cai para ~85 ms. **Isso é latência e emendas, não a perda que faz o picote**, mas emendas frequentes também se ouvem como picote.

## Ressalvas: o que o emulador não representa

- **Loopback, um processo, sem o aplicativo:** sem dispositivo de áudio, sem `PlayoutClock` real, sem deriva de relógio, sem o mixer. O tique é ideal (20 ms exatos). O atraso medido não inclui captura, codificação nem os buffers do dispositivo.
- **Rede inventada:** GE e travadas com parâmetros escolhidos por mim, não medidos num Wi-Fi real. O cano não reordena, não tem fila de gargalo nem banda limitada, e não modela retransmissão da camada MAC além da "travada". A linha de episódios é a mesma nos dois sentidos. A e B com a mesma semente veem a mesma linha do tempo, mas deslocada pelo tempo do aperto, então as células não são pareadas quadro a quadro. Diferenças A×B de até ~±15% numa célula (ex.: inet+wifi2, lacunas 12,2 contra 14,7/min) são ruído de 5 sementes.
- **Só voz:** sem tela, câmera ou arquivo na mesma associação. É o cenário da chamada do dono, mas não diz nada sobre contenção (a hipótese 1 pode valer com volume no SCTP).
- **Um sentido**, sempre falando (fluxo contínuo). As pausas são sintéticas (3 s / 1 s), e a detecção de "lugar de pausa" na contagem de lacunas é aproximada.
- **FEC modelado na reprodução** (C reaproveita os traces do B). O tamanho no fio e a recuperação do LBRR foram conferidos com o libopus real em fala **sintetizada**, não em voz gravada. A perda de qualidade dos quadros que chegam com FEC ligado não foi medida. O receptor do produto hoje não chama `decode_fec`.
- **Tráfego do `ctl` sintético** (90 B/s + Ping a cada 5 s), não as mensagens reais da sessão.
- **Medida, não diagnóstico da chamada real:** não há métrica persistida da ligação do dono (`seele-voz` mede, mas nada vai para o disco). Os números dizem quais mecanismos pesam num Wi-Fi assim, não o que aconteceu naquela chamada.
- **Correções feitas no meio:** (1) o relógio de reprodução alinhado à fase da primeira chegada criava um artefato de até 20 ms no atraso; virou a média de 4 fases. (2) Um quadro perdido no fim do trace gerava uma "lacuna" falsa de ~900 ms no rabo; o laço agora para quando nada mais vai chegar e a fila esvaziou. Todas as tabelas acima são da análise corrigida.

## Como reproduzir

```sh
cd /Users/dev-alexandre/SEELE/worktrees/medicao-voz   # worktree de origin/main (fdeaab74)
# o spike precisa de: crates/seele-enlace/examples/voz_sob_wifi.rs,
# crates/seele-audio/examples/opus_fec.rs e, em crates/seele-enlace/Cargo.toml,
# [dev-dependencies] seele-voz = { path = "../seele-voz" }
# (cópias em artefatos/ ao lado deste relatório)
export CARGO_TARGET_DIR=$PWD/target-medicao
cargo build --release -p seele-enlace --example voz_sob_wifi
cargo build --release -p seele-audio --example opus_fec
B=$CARGO_TARGET_DIR/release/examples/voz_sob_wifi

# a grade: 6 perfis × A/B × 5 sementes × 60 s, 10 em paralelo (~7 min numa máquina de 15 núcleos)
O=$PWD/medidas-voz/grade
for p in limpo wifi1 wifi3 aleat5 inet+wifi2 wifi-sem-perda; do for t in a b; do for s in 1 2 3 4 5; do
  echo "$p $t $s"; done; done; done |
  xargs -P 10 -L 1 sh -c "$B medir --perfil \$0 --transporte \$1 --semente \$2 --segundos 60 --saida $O"

# todas as tabelas (produto, fixo 60, fixo 80; contínua e com pausas; A, B, C)
$B analisar --entrada $O > medidas-voz/grade-analise.md

# o log do SCTP numa célula A
RUST_LOG=sctp_proto=trace $B medir --perfil wifi3 --transporte a --semente 1 --segundos 60 \
  --saida medidas-voz/log 2> medidas-voz/sctp-wifi3-a-1.log
grep -c '(FR)' medidas-voz/sctp-wifi3-a-1.log; grep -c 'T3-rtx timed out' medidas-voz/sctp-wifi3-a-1.log

# o buffer tique a tique em volta das lacunas de um trace
$B serie --arquivo $O/wifi-sem-perda_b_1.csv --minimo 3 [--fase 2.5] [--fixo 80]

# FEC com o libopus real
say -v Luciana -o fala.aiff "…texto…" && afconvert -f WAVE -d LEI16@48000 -c 1 fala.aiff fala.wav
$CARGO_TARGET_DIR/release/examples/opus_fec fala.wav --cada 10
```

## Artefatos

- `artefatos/voz_sob_wifi.rs`: a bancada (medir / analisar / serie).
- `artefatos/opus_fec.rs`: a verificação do FEC com o libopus.
- `artefatos/grade-analise.md`: todas as tabelas brutas da análise corrigida (inclui fixo 60/80 com C).
- `artefatos/sctp-wifi3-a-1-eventos.log`: os eventos FR/RTO do sctp-proto.
- `artefatos/cargo-toml.diff`: o único arquivo de manifesto tocado (dev-dependency).
- Traces brutos (60 CSV): `/Users/dev-alexandre/SEELE/worktrees/medicao-voz/medidas-voz/grade/`. Somem junto com o worktree.
