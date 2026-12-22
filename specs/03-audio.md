# 03 — Áudio

> **Estado na 1.0** (conferido contra o código em 10/11/2026). Este documento é o desenho original.
>
> - **Continua valendo:** os dois pipelines, as regras do thread de tempo real, os parâmetros do Opus (48 kHz, mono, 20 ms, 16 a 48 kbps, modo VOIP, DTX ligado), o jitter buffer adaptativo e o push-to-talk como o modo em que uma voz nasce, antes de alguém vesti-la (`crates/seele-core/src/voice.rs`).
> - **Mudou:**
>   - **o FEC in-band liga na voz nativa** (ADR 0070, 01/12/2026): perda esperada de 10%, e quem recebe refaz o lugar que faltou do pacote seguinte quando ele já está na fila, sem segurar quadro a mais (`Source::tocar_um_lugar`, em `crates/seele-core/src/voice.rs`). O som de tela e a página continuam sem;
>   - **o padrão de quem chega é o microfone sempre aberto, e não mais o push-to-talk** (decisão do dono, 13/11/2026; a primeira leitura do pedido foi a ativação por voz, e o dono, perguntado, escolheu o sempre aberto). Vale para instalação nova; quem já usava e nunca escolheu continua na tecla, e quem escolheu continua com o que escolheu (`Preferences::assentar_o_padrao_do_microfone`, em `crates/seele-core/src/preferences.rs`). Na página e no celular o padrão é a ativação por voz, como já era (`ui/ponte-web.js`): o seletor do celular não tem o sempre aberto;
>   - **a voz sai pelo canal `voz` do WebRTC**, sem ordem e sem retransmissão, e não por RTP (`crates/seele-enlace/src/ponta.rs`, ADR 0063);
>   - **o binding do Opus é o `shiguredo_opus`**, e não `audiopus` nem `opus` (ADR 0008, `crates/seele-audio/src/codec.rs`);
>   - **a ativação por voz não usa `webrtc-vad`:** é energia com histerese, em Rust (ADR 0015);
>   - **ganho automático e supressão de ruído deixaram de estar em aberto:** existem em `crates/seele-audio/src/ganho.rs` e `supressao.rs` (a supressão, no ADR 0055);
>   - **cancelamento de eco:** o nativo continua sem, com fone exigido (ADR 0007). No navegador a página pede o do próprio navegador (`apps/seele-app/ui/voz-web.js`);
>   - **o portão, o jitter buffer e o mixer moram em `crates/seele-voz`**, para servirem ao desktop e ao navegador; `seele-audio` ficou com dispositivos, codec e DSP;
>   - **o bitrate adaptativo é em faixas, sobre a perda de subida que o servidor mede** (ADR 0036);
>   - **há um segundo perfil de Opus, para o som da tela:** modo `Audio`, 96 kbps, sem DTX (`crates/seele-audio/src/codec.rs`).
> - **Manda agora:** os ADRs 0007, 0008, 0010, 0015, 0036 e 0055, e os crates `seele-audio` e `seele-voz`.

Esta é a parte difícil do projeto. Tratar com prioridade e prototipar cedo.

## Pipeline de captura

```
cpal (callback tempo real)
  └─▶ ring buffer lock-free
        └─▶ thread de processamento
              ├─ conversão para 48 kHz mono f32
              ├─ ganho automático  [EM ABERTO]
              ├─ supressão de ruído  [EM ABERTO]
              ├─ VAD ou push-to-talk
              └─ encoder Opus (quadros de 20 ms)
                    └─▶ canal `voz` do WebRTC (um datagrama por mensagem; até a 0.16, datagram QUIC)
```

## Pipeline de reprodução

```
datagrams (N fontes)
  └─▶ um jitter buffer por ssrc
        └─▶ decoder Opus por ssrc
              └─▶ mixer (soma + ganho por usuário + clipping suave)
                    └─▶ ring buffer
                          └─▶ cpal (callback tempo real)
```

## Regras invioláveis do thread de tempo real

O callback do `cpal` roda em thread de prioridade alta com deadline de poucos milissegundos. Dentro dele:

- **Sem alocação de heap.** Nada de `Vec::push`, `String`, `format!`, `Box`.
- **Sem `Mutex`** que possa bloquear. Só estruturas lock-free.
- **Sem I/O, sem log, sem `println!`.**
- **Sem `.await`.** O callback não é async.

Violar isso produz estalos audíveis que são difíceis de diagnosticar depois. Sugestão: um teste de CI que falhe se o crate de áudio no caminho crítico usar alocação (ferramentas como `assert_no_alloc`).

## Codec

**Opus**, via `audiopus` ou `opus` (bindings para libopus).

| Parâmetro | Valor |
|---|---|
| Taxa de amostragem | 48 000 Hz |
| Canais | 1 (mono) na captura |
| Tamanho do quadro | 20 ms (960 amostras) |
| Bitrate | 16–48 kbps, adaptativo |
| Modo | VOIP |
| FEC in-band | ~~Desligado em v1~~ **Ligado na voz, perda esperada 10%** — ver ADR 0070, que emenda o 0010 |
| DTX | Ligado (economiza banda em silêncio) |

Bitrate adaptativo reage à taxa de perda: cai para 16 kbps sob perda > 5%, sobe
de volta gradualmente. A faixa declarada acima inclui os 16 kbps; a redação
anterior dizia 24–48 e depois mandava cair para 16, o que se contradizia.

**FEC in-band está desligado em v1.** *(Emendado pelo ADR 0070 em 01/12/2026: ligado na voz, e o receptor só usa a cópia quando o pacote seguinte já chegou, sem os +20 ms abaixo. O parágrafo fica como o registro de v1.)* Ele só ajuda se o decoder receber o pacote
*seguinte* ao perdido, o que obriga o jitter buffer a segurar um quadro extra:
+20 ms. `M1.7` mediu que em LAN e no perfil de aceite o buffer assenta exatamente
no piso de 20 ms, então ligar FEC dobraria a profundidade para proteger contra
perda que, em LAN, é zero. Reavaliar em M2, quando houver canal de realimentação
e medição de perda em internet regional. Ver `docs/adr/0010-fec-do-opus.md`.

## Jitter buffer

O componente que separa "funciona" de "funciona bem". Um buffer **adaptativo** por fonte:

- Alvo inicial: 40 ms (2 quadros).
- Mede o jitter de chegada continuamente; ajusta o alvo entre 20 ms e 200 ms.
- Cresce rápido sob instabilidade, encolhe devagar sob estabilidade — assimetria intencional, porque cortar áudio é pior que atrasar.
- Quadro faltante → PLC do Opus (`decode` com `null`) para um quadro; a partir do segundo, silêncio com fade.
- Quadro atrasado além do alvo → descartado, contabilizado como perda.
- Expõe métricas: profundidade atual, perdas, quadros ocultados, descartes tardios. Isso alimenta o sinal.

Escrever o jitter buffer como módulo **puro e determinístico**, testável sem áudio real: entra sequência de quadros com timestamps, sai sequência de decisões. Isso permite testes de propriedade contra padrões de rede sintéticos.

## VAD e push-to-talk

- **Push-to-talk** era o padrão do desenho original: mais previsível, sem falso positivo. Continua sendo o modo em que a voz nasce e o de quem já usava o produto; o padrão de quem chega passou a ser o microfone sempre aberto (ver «Estado na 1.0», acima).
- **Ativação por voz** via `webrtc-vad`, com histerese: limiar de abertura mais alto que o de fechamento, e um *hangover* de ~300 ms para não cortar fim de frase.
- Ambos alimentam o mesmo sinal `falando: bool`, que é anunciado ao servidor para a interface poder destacar quem fala.
- Na sala em que a pessoa está, a interface não espera esse anúncio, que é de um por segundo: a marca de cada um sai da voz que esta ponta manda e recebe, pelo som, e não pelo pacote (`seele-voz`, módulo `fala`). O anúncio vale para as outras salas e para quem está sem áudio.

Captura de tecla global (PTT com a janela sem foco) é um problema específico por plataforma. **[EM ABERTO]** — no terminal, PTT global exige permissão de acessibilidade no macOS e acesso a `evdev`/portal no Linux/Wayland. Definir se v1 suporta ou exige foco na janela.

## Cancelamento de eco

**[EM ABERTO — decisão importante]** Não existe implementação madura de AEC em Rust puro hoje. Opções:

1. **Exigir fone de ouvido** e documentar isso. Solução honesta, zero código, aceitável para o público-alvo. Recomendada para v1.
2. **Bindings para `webrtc-audio-processing`** (C++). Traz AEC, AGC e supressão de ruído de qualidade, ao custo de build multiplataforma mais complicado.
3. **`speexdsp`** — AEC mais simples e mais leve, qualidade inferior.

Recomendação: v1 sai com opção 1 documentada e a arquitetura preparada para plugar a opção 2 como feature opcional de compilação.

## Dispositivos

- Enumerar entrada e saída via `cpal`; permitir escolha explícita, com "padrão do sistema" como opção.
- Tratar **desconexão de dispositivo em tempo de execução** (fone tirado no meio da chamada). Isso vai acontecer e não pode derrubar a sessão: pausar, reenumerar, retomar no novo padrão, avisar na interface.
- Testar em WASAPI (Windows), CoreAudio (macOS) e ALSA + PipeWire (Linux). PipeWire é o caso mais comum e mais chato.

## Métricas expostas ao restante do sistema

`nivel_entrada`, `nivel_saida`, `falando`, `profundidade_jitter_ms`, `perda_pct`, `quadros_ocultados`, `bitrate_atual`, `rtt_ms`. Tudo isso aparece na barra de telemetria da interface e no cálculo de sincronização.
