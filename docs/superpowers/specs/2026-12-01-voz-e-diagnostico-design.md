# Voz que aguenta Wi-Fi, e a chamada que deixa rastro — desenho

**Data:** 2026-12-01 · **Base:** `origin/main` = `fdeaab74` (SEELE 1.2.0) · **Ramo de integração:** `feat/voz-e-diagnostico`

## Por que

O dono ligou para um amigo, app com app, pela sala pessoal (ADR 0068), **só voz**, um no cabo e outro no Wi-Fi. A voz picotou muito, e a chamada não deixou rastro nenhum: o app mede perda, jitter e quadros ocultados, mas não grava nada. O SEELE precisa ser uma ferramenta que funciona quando se diz «vamos testar», e que, quando não funciona, diz por quê.

A medição descartável de 01/12 (relatório em `docs/medidas/2026-12-01-voz-sob-wifi.md`, trazido deste spike) concluiu, num emulador de Wi-Fi (perda em rajada, travadas do rádio de 100–200 ms):

1. A voz pelo canal SCTP `voz` **não** é a causa: SCTP ≈ RTP para voz sozinha.
2. O **FEC in-band do Opus** é o maior ganho: a 5% de perda aleatória, 5,1% → 0,24% de lugares não tocados; no Wi-Fi a 3% em rajada, 18 → 11 lacunas ≥ 60 ms por minuto. Custo de banda ≈ zero a 48 kbps (115 contra 117 B por pacote).
3. O jitter buffer não causa o picote, mas **depois de cada travada toca tudo atrasado e drena devagar** (regime de deriva, espera pausa de até 6 s): na fala contínua, atraso p50 ~130 ms com alvo de ~48 ms e ~15 emendas de 20 ms por minuto.

## Objetivos

1. **FEC ligado na voz** (perfil `Voz`), com a perda esperada informada ao encoder, e **recuperação por `decode_fec`** no receptor nativo: quando um quadro falta e o pacote seguinte já está no buffer, o quadro perdido é refeito do LBRR do seguinte em vez de inventado pelo PLC. Emenda o ADR 0010 num ADR novo.
2. **O buffer volta ao alvo depressa depois de uma travada**, sem esperar uma pausa de fala, e sem trocar picote por corte audível: o excesso acumulado é drenado em poucos segundos, com emendas que não se ouvem como corte (ou com a menor quantidade possível delas).
3. **Registro local de cada chamada**, nos dois PCs: um arquivo por chamada na pasta de dados do app, as últimas 20, com o caminho usado (rede local / IPv6 / porta / furo pelo ponto, IPv4 ou IPv6, tipo do candidato), uma amostra por segundo (RTT, perda nos dois sentidos quando conhecida, jitter, quadros ocultados e recuperados por FEC, lacunas, alvo e profundidade do buffer) e os eventos (travada, troca de caminho, queda, motivo do fim), mais dispositivo de áudio e versões. **Nunca** áudio nem conteúdo de mensagem. Nada sai do PC sozinho: um botão **COPIAR DIAGNÓSTICO** põe o registro da última chamada na área de transferência para a pessoa mandar a quem desenvolve.
4. **Aviso simples durante a ligação**: um indicador de qualidade por pessoa (barras) e, quando a qualidade cai, **uma frase** que diz de que lado está o problema («A sua internet está instável…» / «A internet do João está instável…»), sem jargão; some quando volta.

## Não-objetivos (nesta entrega)

- Mover a voz para RTP (a medição mostrou que não compra nada à voz sozinha).
- A página do navegador (`seele-web`): fica como está. FEC no fio é compatível — um decodificador que não usa `decode_fec` ignora o LBRR.
- Alcance (relay da Cloudflare com a chave no app, ponte de amigo com aceite na hora, medir IPv6): é a entrega seguinte.
- Plataforma com conta.
- Enviar registro a qualquer servidor.

## Anti-objetivos

- Mudar o fio publicado (protocolo, quadros, `seele_proto`) sem necessidade. Se uma parte só fecha mudando o fio, ela para e é decidida antes.
- Aumentar a latência em LAN limpa de forma perceptível (ADR 0009): o FEC só custa profundidade quando há perda.
- Um aviso que acende à toa, ou que culpa o lado errado.

## Restrições

- Monorepo Rust (edição e toolchain do `rust-toolchain.toml`), app Tauri com frontend sem framework e sem npm (ADR 0019), textos de interface em PT-BR em `apps/seele-app/ui/frases.js`.
- `shiguredo_opus` 2026.2.0: `EncoderConfig { inband_fec, packet_loss_perc, .. }` na construção; `Decoder::decode_fec_f32` existe.
- Commits no estilo do repositório (`feat: …` / `fix: …`, em inglês), locais, sem push.

## Abordagens consideradas

- **Voz por RTP + FEC** — descartada pela medição: o transporte não é o gargalo.
- **Só aumentar o alvo do buffer** — descartada pela medição: 18,3 → 17,0 lacunas/min.
- **FEC + correção da drenagem + registro + aviso** — escolhida: ataca o que a medição apontou e dá a evidência de campo que faltou.

## Divisão em quatro partes (cada uma com o seu ramo e worktree)

| Parte | Ramo | Dona de |
|---|---|---|
| A. FEC | `feat/vd-voz-fec` | `crates/seele-audio/src/codec.rs`, o caminho de decodificação em `crates/seele-core/src/voice.rs`, um acessor novo e pequeno em `crates/seele-voz/src/jitter.rs` (sem mexer na lógica do `tick`), ADR novo |
| B. Drenagem do buffer | `feat/vd-voz-buffer` | a lógica interna do `JitterBuffer` em `crates/seele-voz/src/jitter.rs` (deriva, recuperação, emendas) e os testes dele |
| C. Registro da chamada | `feat/vd-registro` | coleta e gravação no app (`apps/seele-app/src`, e o que precisar expor do `seele-core`/`seele-enlace`), comando e botão COPIAR DIAGNÓSTICO |
| D. Aviso de qualidade | `feat/vd-aviso` | o indicador e a frase na interface da ligação (`apps/seele-app/ui`), e o evento que os alimenta |

A integração junta os quatro em `feat/voz-e-diagnostico` e roda os testes do que mudou.

## O que fica para quem constrói

Os nomes, o formato exato do arquivo de registro (JSON Lines é a sugestão), os limiares do indicador e da frase, e como o buffer drena — desde que medido no mesmo tipo de cenário da medição de 01/12.
