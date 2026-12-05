# 0080 — A aparência pública de um servidor, pedida a ele antes de entrar

Status: **aceito por default** · frente «aparência pública», 05/12/2026,
depois do pedido do dono («tem que puxar o banner de começo»)
Data: 2026-12-05
**Completa** o conserto «banner antes» (ramo `conserto/banner-antes`), que só
resolveu os servidores da VPS para o titular, pela conta. **Emenda** o 0076
(servidor cego) na lista do que é público.

## Contexto

O cartão de um servidor na tela inicial desenha o que os `conhecidos`
guardam. O nome e o ícone PNG chegam pela sincronia da conta. O banner e o
ícone animado só chegavam depois do `Session` (protocolo 18), e só uma sessão
aberta os gravava. O «banner antes» trouxe a aparência real da VPS pela conta,
mas só o **titular** a lê. Ficaram de fora:

- o **membro que não é titular**: a namorada do dono, num servidor da VPS
  dele;
- os servidores **hospedados em casa**, que não passam pelo serviço de contas;
- quem só tem **o código, o nome `seele://` ou um convite**.

Não existia nenhuma conversa com o servidor antes do `Session`.

## Opções, com números

O banner vai até 10 MiB (`perfil::TETO_DA_IMAGEM`); o típico é um GIF de 200
KiB a 2 MiB. O ícone PNG vai até 8 KiB.

| | (a) **o servidor responde, antes do `Hello`** | (b) o ponto ou o resolver serve | (c) o convite carrega |
|---|---|---|---|
| Quem cobre | todo servidor que se alcança: casa, VPS, cego; qualquer membro; quem tem só o código | (b1) o ponto: todos os anunciados; (b2) o resolver: só os que têm nome | quem recebeu aquele convite |
| Bytes por consulta | pedido: ~70 B; resposta: ~150 B mais o PNG (até 8 KiB), que não vem se o hash dele já está guardado | os mesmos, mas por HTTP | o link: o nome e os hashes cabem (~150 B); o PNG e o banner não (um QR leva ~2,9 KB) |
| Bytes das imagens | só quando o hash muda, pelo fluxo de imagem de sempre | idem, servidos pelo SEELE | nenhum: precisaria de (a) ou (b) |
| Custo | um aperto DTLS no servidor e um `CHAMA` no ponto (o mesmo de uma entrada), sem Argon2 nem Ed25519; no máximo uma vez a cada 10 min por servidor e aparelho | guardar e servir as imagens de todos os servidores: 1.000 servidores × 2 MiB = 2 GiB, mais o tráfego; o ponto (UDP, 8 pedidos/s por prefixo) viraria um depósito de arquivos | nenhum, mas a aparência fica velha assim que o dono troca o banner |
| Privacidade | o servidor vê o IP de quem pediu, sem chave nem apelido; o ponto vê o que já vê numa entrada | o SEELE passa a guardar a aparência de servidores de casa que nunca pediram isso | o convite repassado leva a aparência junto |
| Servidor desligado | o cartão fica com o que já tem | funciona | funciona, com dados velhos |
| O que implantar | o `seeled` (nada no ponto, nada nas contas) | o ponto ou as contas, e um caminho novo de envio no `seeled` | nada, mas não resolve |

**A variante de (a) com o ponto anunciando os hashes** (o `MORA3` levaria os
hashes, e o `AQUI` os repassaria) foi recusada. Ela muda o fio do ponto, que
não tem campo para isso (ADR 0058, 0069). Economiza só o aperto DTLS quando
nada mudou. E deixaria o ponto ligar os hashes de uma imagem a um código.

## Decisão: (a)

O cliente abre a conexão de sempre: o endereço, ou o `CHAMA` pelo código. Ele
confere quem atendeu dentro do DTLS: a impressão inteira guardada, ou os 95
bits do código. No `ctl`, **no lugar do `Hello`**, manda
`ClientMessage::PedirAparencia { faixa, ja_tem }` (ordinal 82).

O servidor responde `ServerMessage::AparenciaPublica { aparencia }` (95), com:

- o nome;
- o ícone PNG, por hash, e os bytes só se o hash não está em `ja_tem`;
- o banner e o ícone animado, só por referência (hash, tipo, tamanho).

Os bytes grandes, quem quer pede pelo fluxo de imagem de sempre
(`PedidoDeImagem::LerDoBanner`, `LerDoIcone`) **na mesma conexão**. Ali o
servidor atende só esses dois pedidos: no máximo dois fluxos, por 30 s. Depois
fecha. Não há sessão, nem pessoa, nem conta, nem portaria, nem convite gasto.

- **Cache por hash.** As imagens ficam nos arquivos dos `conhecidos`, como no
  «banner antes». A sondagem só baixa o que mudou, e uma imagem que o servidor
  tirou sai do cartão.
- **Quando.** O cartão desenha do disco primeiro, então nada pisca. Depois, no
  máximo uma vez a cada 10 minutos por servidor, e no máximo 4 sondagens ao
  mesmo tempo.
- **O dono pode esconder.** `ClientMessage::DefinirAparenciaPublica
  { publica }` (83) vem de quem tem `AdministerServer`. O servidor guarda a
  escolha e difunde `ServerMessage::AparenciaPublicaDefinida { publica }` (96)
  a quem administra, também logo depois do `Session`. Com a aparência
  escondida, a resposta é `aparencia: None`, e o cartão fica com o que já
  sabia de uma entrada anterior. **O padrão é pública**: é o que o dono pediu.
  E o código, que é o que se compartilha, já é um bilhete para o servidor.
- **Cego (0076).** O cego protege o **conteúdo**: texto, anexos, voz e tela.
  O nome e os ícones já eram «do servidor», e todo membro admitido já os via.
  A sondagem **acrescenta** à lista do que é público o nome, o ícone, o ícone
  animado e o banner, para quem alcança o servidor. Ela **não** leva lista de
  membros, contagem, nomes de canais ou salas, cargos, tema, MODs, nem nada do
  cofre. Um servidor cego responde à sondagem como qualquer outro: ela
  acontece antes da regra «cego pede 16», que é sobre quem vai mandar texto.
- **Sala pessoal.** Uma sala pessoal não responde: a aparência de uma pessoa
  é o perfil dela, e não um cartão de servidor.

## Compatibilidade (aditiva)

- **Servidor 2.0.4–2.0.6 (19 ou menos), app novo.** O primeiro quadro sai
  carimbado com a mínima da linha (10), como o `Hello`. O servidor velho não
  conhece o ordinal 82, recusa com `Disconnecting { ProtocolViolation }` nesse
  mesmo carimbo e fecha. O app lê isso como «servidor sem aparência pública» e
  só tenta de novo depois de 6 h. O cartão fica como hoje.
- **App velho, servidor novo.** O app nunca manda o pedido. Nada muda.
- **Número.** As mensagens de sessão (83 e 96) são do **protocolo 20**, o
  mesmo da frente «um lugar na chamada» (ramo `feat/um-lugar-na-chamada`, que
  usa o servidor 94). O 94 fica reservado neste ramo (`ReservadoAoUmLugar94`)
  para a junção. O pedido 82 e a resposta 95 não passam pela negociação: são
  a conversa de antes da sessão, e a sessão nunca os vê.

## Custo de reverter

Baixo. Um `seeled` sem o atendimento volta a recusar o pedido, e o app trata
isso como servidor antigo. O cartão volta ao comportamento do «banner antes».
