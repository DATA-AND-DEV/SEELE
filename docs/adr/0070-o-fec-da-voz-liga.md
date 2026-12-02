# 0070 — O FEC da voz liga, e quem recebe usa o pacote que já tem

Status: **aceito** · decidido por quem responde pelo projeto em 01/12/2026, no
desenho «Voz que aguenta Wi-Fi, e a chamada que deixa rastro»
(`docs/superpowers/specs/2026-12-01-voz-e-diagnostico-design.md`), sobre a
medição do mesmo dia.
Data: 2026-12-01
**Emenda** o [0010](0010-fec-do-opus.md) (FEC in-band desligado em v1).
Sobre o [0036](0036-bitrate-adaptativo-em-faixas.md) (as faixas de bitrate, que
reconstroem o codificador) e o [0009](0009-orcamento-de-latencia.md) (o
orçamento de latência em LAN).

## Contexto

Uma ligação de app para app, só voz, um lado no cabo e o outro no Wi-Fi,
picotou muito. A medição descartável de 01/12
(`docs/medidas/2026-12-01-voz-sob-wifi.md`) reproduziu o caminho num emulador
de Wi-Fi (perda em rajada e travadas do rádio de 100 a 200 ms) e concluiu:

- o transporte (canal SCTP `voz`) não é a causa: ele perde o mesmo que RTP;
- o picote vem da rede, e o que mais ajuda é o **FEC in-band do Opus**: com 5%
  de perda aleatória, os lugares não tocados caem de 5,1% para 0,24%; no Wi-Fi
  a 3% em rajada, as lacunas de 60 ms ou mais caem de 18 para 11 por minuto;
- o FEC não custa banda: com o libopus real, a 48 kbps, o pacote com voz tem
  115 bytes com FEC e 117 sem (o LBRR sai do mesmo orçamento);
- o quadro refeito pela cópia sai muito melhor que o inventado pelo PLC: 17 a
  18 dB de SNR segmentado contra 4 dB.

O 0010 desligou o FEC por um custo: o LBRR do quadro perdido mora no pacote
**seguinte**, e para usá-lo o jitter buffer teria de segurar um quadro a mais,
+20 ms em toda ligação, inclusive na LAN limpa, onde a perda é zero. E nada
usava `decode_fec` no receptor.

## Decisão

**O FEC in-band liga na voz, e quem recebe só o usa quando o pacote seguinte
já está na fila. O buffer não segura nada a mais por causa dele.**

1. **O codificador de voz** (`VoiceEncoder`, perfil `Voz`, em
   `crates/seele-audio/src/codec.rs`) sai com `InbandFec::Enabled` e perda
   esperada de **10%** (`PERDA_ESPERADA_DA_VOZ_PCT`). A perda esperada não é
   detalhe: com ela em zero o libopus não põe cópia nenhuma. 10, e não 3 ou 5,
   porque nos três o pacote fica do mesmo tamanho e a 10 o quadro refeito sai
   melhor (17,8 contra 17,1 dB). O som de tela (perfil `SomDeTela`) continua
   sem FEC: o LBRR é da camada de fala do Opus, que o modo `Audio` a 96 kbps
   quase não usa.
2. **As faixas do 0036 continuam como estão.** Trocar de bitrate reconstrói o
   codificador pelo mesmo `build`, com o mesmo perfil, e as três faixas (48, 32
   e 16 kbps) saem com o FEC ligado. Um teste confere.
3. **Quem recebe** (`Source::tocar_um_lugar`, em
   `crates/seele-core/src/voice.rs`): quando o buffer diz que um lugar faltou —
   ocultar **ou** calar — e o quadro da vez seguinte já está na fila
   (`JitterBuffer::quadro_da_vez`, um acessor que só olha) e leva a cópia
   (`codec::tem_lbrr`), o lugar sai de `VoiceDecoder::recover`, que é o
   `decode_fec` do libopus. Sem o pacote, ou sem a cópia, fica o de sempre: PLC
   uma vez, silêncio depois (`specs/03-audio.md`).
   - **Calar também**: numa rajada, o último lugar dela é o que tem o pacote
     seguinte na fila, e é ele que o buffer manda calar. Ali a cópia é áudio de
     verdade, e não o PLC esticado que a spec proíbe.
   - **A cópia é conferida, e não presumida.** O libopus não põe LBRR em todo
     pacote de fala (nos trechos baixos ele pula; na fala sintética do teste,
     ~2/3 dos pacotes a levam), e um `decode_fec` sem cópia cai sozinho no PLC.
     Sem a conferência, um lugar inventado seria contado como refeito, e um
     lugar calado viraria PLC. `tem_lbrr` lê o bit do LBRR no começo da camada
     SILK (RFC 6716 §4.2.3), porque o `shiguredo_opus` 2026.2.0 não expõe o
     `opus_packet_has_lbrr` do libopus; um teste o confere contra o próprio
     libopus, pacote a pacote, e eles concordam em todos.
4. **A contagem** dos lugares refeitos fica na fonte e vai para a telemetria em
   `SourceTelemetry::recuperados_por_fec`. Esses lugares continuam dentro de
   `missing_frames` e da perda: o pacote faltou na rede, e a perda segue
   dizendo a verdade sobre o caminho. O número novo diz quanto dela quem ouve
   não ouviu como falta. É o que o registro da chamada vai gravar.

### Por que isto não reabre o custo do 0010

O 0010 media o FEC como «+20 ms em todo cenário», porque supunha um buffer que
espera o pacote seguinte para todo quadro. Aqui ninguém espera: o FEC refaz um
lugar só quando a fila já tem o pacote seguinte, o que acontece justamente
quando há jitter e o buffer já está mais fundo que um quadro. Na LAN limpa não
há perda, o caminho do FEC nunca roda, e a profundidade não muda. Com perda e
fila rasa, a perda é achada tarde e o lugar que sobra para tocar sai do FEC
mesmo assim (um teste mostra os dois casos). A medição do C, no relatório, já
modelava exatamente isto: uma cópia que chega tarde é descartada.

## Prova

- `codec::tests::um_quadro_perdido_volta_do_fec_e_nao_do_plc`: três perdas
  isoladas numa fala sintética, com o libopus real. O quadro refeito sai a 17
  a 20 dB de SNR contra a decodificação sem perda; o PLC, no mesmo lugar, a
  cerca de −1 dB.
- `codec::tests::o_bit_de_lbrr_e_o_que_o_libopus_escreveu`: `tem_lbrr` contra a
  verdade do libopus (um `decode_fec` sem cópia sai idêntico ao PLC), pacote a
  pacote, e nenhum pacote com LBRR sem o FEC ligado.
- `voice::fec_no_receptor`: pelo mesmo `tocar_um_lugar` que o laço chama, uma
  perda isolada sai do FEC e não do PLC; numa rajada de dois com a fila funda,
  o lugar que o buffer manda calar sai do FEC; numa rajada achada tarde, o
  lugar que sobra sai do FEC; e o laço toca por ele e entrega a contagem.

### O caminho real, nos traces da medição

Os 60 traces da grade de 01/12 (5 sementes × 4 fases do relógio), passados
por este caminho de verdade — a fala da medição codificada pelo
`VoiceEncoder` com FEC, o `JitterBuffer` do produto, `quadro_da_vez`,
`tem_lbrr` e `recover` —, numa bancada descartável que não entrou no
repositório. A coluna «antes» reproduz exatamente a do relatório, o que
confere a reprodução. Fala contínua, buffer do produto:

| perfil | transporte | não tocados % | lacunas ≥ 60 ms/min | refeitos/min | SNR do lugar refeito |
|---|---|---|---|---|---|
| limpo | RTP | 0,00 → 0,00 | 0,0 → 0,0 | 0 | — |
| wifi-sem-perda | RTP | 0,76 → 0,76 | 4,2 → 4,2 | 0 | — |
| wifi1 | RTP | 1,78 → 1,38 | 8,3 → 6,9 | 12 | 1,7 → 7,5 dB |
| wifi3 | SCTP (o de hoje) | 3,90 → 2,65 | 18,0 → 11,3 | 38 | 1,9 → 9,6 dB |
| wifi3 | RTP | 3,81 → 2,74 | 18,3 → 12,4 | 32 | 2,0 → 8,4 dB |
| inet+wifi2 | RTP | 3,06 → 2,24 | 14,7 → 10,6 | 25 | 1,6 → 8,5 dB |
| aleat5 | RTP | 5,10 → 1,11 | 0,2 → 0,0 | 120 | 5,1 → 20,7 dB |

- No Wi-Fi, o ganho é o que o modelo da medição previu (wifi3: 18 → 11 a 12
  lacunas por minuto). Mais da metade dos lugares refeitos são os que o buffer
  manda **calar**, o último de cada rajada.
- Na perda aleatória o modelo previa 0,24%, e o real dá 1,1%: 14% dos pacotes
  desta fala saem sem LBRR (os trechos baixos), e a perda que cai antes deles
  volta ao PLC.
- O lugar refeito depois de uma rajada sai pior (~9 dB) que o de uma perda
  isolada (~20 dB), porque o decodificador chega a ele sem os quadros de antes;
  ainda assim melhor que o silêncio (0 dB) ou o PLC de antes.
- Sem perda (limpo, wifi-sem-perda), nada muda: o FEC nunca roda.

## Limites

- **A perda esperada é fixa.** O `shiguredo_opus` só aceita `packet_loss_perc`
  na construção, e reconstruir o codificador custa um quadro sem histórico
  (`VoiceEncoder::set_bitrate`). Atualizá-la pela perda observada é possível
  **sem reconstrução a mais**: o controlador do 0036 já reconstrói o
  codificador quando muda de faixa, e a perda que o fez mudar poderia entrar
  na mesma reconstrução. Não foi feito: não há medida de que outro valor ajude,
  e o tamanho do pacote não mudou entre 3 e 10%.
- **Não medido: quanto o LBRR tira dos quadros que chegam.** O libopus divide
  o orçamento; o tamanho do pacote mostra que o total não cresce, e não diz o
  que a cópia custa à qualidade do quadro principal na LAN limpa.
- **Só o último quadro de uma rajada volta.** O LBRR leva uma cópia, do quadro
  imediatamente anterior. As rajadas do Wi-Fi emulado chegam a 8 a 10 quadros;
  delas o FEC salva um. O resto é da drenagem do buffer e do alcance, que são
  outras frentes do mesmo desenho.
- **A página do navegador não usa a cópia.** Ela não tem PLC do Opus ([0057](0057-o-celular-entra-pelo-navegador.md)) e
  não chama `decode_fec`; um decodificador que não a usa ignora o LBRR. Nada
  muda para ela, e nada muda no fio: é o mesmo Opus mono de 20 ms, com a cópia
  dentro do quadro.

## Alternativas

1. **Segurar um quadro a mais no buffer, para o FEC sempre ter o seguinte.**
   Recusada: é o custo que o 0010 recusou, e a medição mostrou que o buffer já
   fica mais fundo onde há perda.
2. **Ligar o FEC só no codificador, sem `decode_fec`.** Recusada: a cópia iria
   no fio e ninguém a usaria.
3. **Perda esperada de 3 ou 5%.** Recusada pela medição: o mesmo tamanho de
   pacote e um quadro refeito pior.
4. **Voz por RTP com FEC.** Recusada pela medição: o transporte não é o
   gargalo da voz sozinha.

## Custo de reverter

**Baixo.** Desligar volta a ser uma linha no `build` do codec. O receptor
continua correto sem a cópia: `tem_lbrr` diz «não», e o lugar volta ao PLC.
Nada no fio nem em versão de protocolo depende disto.
