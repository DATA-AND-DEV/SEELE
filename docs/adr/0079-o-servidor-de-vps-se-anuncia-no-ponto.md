# 0079 — O servidor de VPS se anuncia no ponto, para o código e o nome o acharem

Status: **aceito** · decidido pelo coordenador da 2.0.2 em 04/12/2026, depois
do teste do dono (o nome `seele://esquiz0boys` e o código do servidor da frota
não abriam o servidor)
Data: 2026-12-04
**Emenda** o [0022](0022-alcancar-um-dogma-pela-internet.md) («o `seeled` é o
degrau 1 e não convoca ponto de encontro nenhum»): continua sem escada, mas
anuncia no ponto quando pedido. **E emenda** o limite do
[0069](0069-o-codigo-de-um-servidor.md) «um servidor guardado com IPv4 global
na placa não tem código que o ache», para o `seeled` com `--anunciar`.

## Contexto

O dono instalou a 2.0.2, hospedou na VPS do SEELE (a frota criou dois
servidores em `216.238.100.11:9000` e `:9001`) e ganhou o nome
`seele://esquiz0boys`, que o serviço de contas resolve no código do servidor
da porta 9000. Nem o nome nem o convite curto `seele://CÓDIGO` abriram o
servidor.

O código não carrega endereço: quem o abre pergunta ao ponto de encontro pelas
marcas do código (0069), e o nome só leva ao código (emenda de 03/12 ao 0069).
Mas o ponto só conhece quem se registrou, e **o `seeled` não se registrava**:
pelo 0022 ele é o servidor de VPS, o degrau 1, e não fala com ponto nenhum. A
frota sobe `seeled --cego --proprietario <dono> [::]:<porta>`, e o
`install.sh` da VPS própria sobe `seeled --cego`. Resultado: o código e o
nome, que são justamente o que se vende para servidores de VPS, não achavam
servidor de VPS nenhum. O teste de conformidade do código passava porque ele
registra o servidor no ponto por conta própria.

## Decisão

**O `seeled` ganha `--anunciar`**: depois de ligar, ele registra as marcas do
servidor no ponto de encontro pelo `MORA3`, pelo próprio socket, com a
impressão do certificado longo no `ATENDE`. É exatamente o degrau 4 do
HOSPEDAR do app num servidor guardado — `Convocacao::com_o_ponto_padrao` (o
`PONTO_PADRAO`, ou o do `$SEELE_ENCONTRO`) e `encontro::abrir` —, **sem a
escada**: nada de UPnP nem PCP, que numa VPS não têm roteador a quem pedir.

- **Insiste** (`encontro::Anuncio`): o `abrir` desiste em 1 s, o certo para
  quem apertou HOSPEDAR; um daemon que liga com o ponto fora do ar tenta de
  novo, esperando de 5 s, dobrando, até 5 min. De pé, o encontro reaviva o
  registro a cada 15 s, como sempre, e um ponto que reinicia volta a conhecer
  o servidor no reavivar seguinte. Só desiste do ponto aposentado e da caixa
  do ENC/3 já tomada.
- **É opcional no `seeled`**: sem a flag, nenhum pacote sai para ponto
  nenhum, e o `seeled` de terminal continua o degrau 1 calado do 0022.
- **É ligado onde o código e o nome se vendem**: na unidade-modelo da frota
  (`seele-frota`, `UNIDADE_MODELO`, que o cloud-init e o script do host
  adotado escrevem), no `install.sh --servidor` (padrão, com
  `--sem-anunciar` para desligar, escolha guardada na unidade) e na imagem do
  Docker.
- **O `--anunciar` vai depois do endereço** (`seeled --cego [::]:8383
  --anunciar`): um `seeled` de antes desta decisão lê a opção como um segundo
  posicional e a ignora. Uma unidade nova com um binário velho sobe sem
  anúncio, em vez de não subir.
- O `seeled` diz no terminal o ponto e o **código do servidor**, com o
  convite curto `seele://CÓDIGO`.

## O que não muda

- **O fio do ponto** (0058, 0063, 0069): o `MORA3`, o `ATENDE` com a
  impressão e o `AQUI` são os de sempre. Nenhum verbo novo, nenhum campo novo.
- **O serviço de contas**: o nome continua apontando para o código, assinado;
  `seele://nome` é resolver → código → ponto → entrar.
- **A conferência de quem entra**: 95 bits do código na primeira entrada,
  contra a impressão que o DTLS mostra, e o pino da impressão inteira daí em
  diante (0069).

## O que o ponto aprende

O mesmo que já aprende de todo servidor hospedado atrás de NAT: o endereço
público da VPS e a porta, as marcas (os 64 primeiros bits da impressão) e a
impressão inteira, que de todo modo vai no convite completo; e, de quem entra
pelo código ou pelo nome, o endereço de quem chamou e quando. Nada do que é
dito passa por ele. O `docs/servidor-na-vps.md` diz isso a quem instala, com o
`--sem-anunciar` ao lado.

**A taxa do ponto** (`seele-encontro`, 8 pedidos por segundo por prefixo,
rajada de 64) comporta a frota: cada servidor anunciado custa dois `MORA3` a
cada 15 s, e um host com 60 servidores fica em 8 por segundo. Um host maior
que isso precisa de mais de um prefixo ou de outra taxa para a frota.

## Alternativas

1. **O registro do nome leva o endereço assinado.** Recusada: muda o serviço
   de contas e o `GET /v1/resolver`, e conserta só o nome — o
   `seele://CÓDIGO` continuaria sem achar o servidor. E o endereço assinado
   envelhece quando a frota move o servidor.
2. **O `seeled` sobe a escada inteira.** Recusada: o UPnP e o PCP numa VPS só
   custam o prazo deles, e o 0022 tem razão em não pedir nada a roteador que
   não existe.
3. **Anunciar sempre, sem flag.** Recusada: quem roda o `seeled` à mão, numa
   rede de confiança, não pediu para um terceiro saber do servidor. Quem
   instala pelo `install.sh` recebe o anúncio por padrão e é avisado.

## Custo de reverter

Baixo. Tirar o `--anunciar` das unidades volta ao comportamento anterior; o
código e o nome deixam de achar os servidores de VPS, como antes. A flag pode
continuar existindo sem uso.
