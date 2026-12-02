# Roteiro: IPv6 entre duas casas

**Data:** 2026-12-02 · **O que é:** um roteiro de medida, não uma medida. Ainda
não foi feito. Desenho de alcance, §5
(`docs/superpowers/specs/2026-12-01-alcance-relay-e-ponte-design.md`).

**A pergunta.** Quantas ligações entre casas de verdade abrem pelo IPv6 direto
(degrau 2 do ADR 0022)? Quantas caem no furo pelo ponto, no relay de quem liga
ou na ponte de um amigo? A resposta decide se o IPv6 merece mais trabalho, por
exemplo pedir ao roteador que deixe entrar, ou o «chama de novo» pelo IPv6.

**Quem faz:** o dono e um amigo, cada um na própria casa, de preferência em
operadoras diferentes. Duas casas já respondem. Quatro ou mais, com pelo menos
uma em CGNAT, respondem melhor.

## Antes de ligar: anotar a rede (cada um)

1. Abra <https://test-ipv6.com> e anote:
   - IPv6 sim ou não;
   - a nota (0 a 10);
   - o nome da operadora.
2. Anote também:
   - o tipo de conexão: fibra, cabo, rádio ou 4G/5G roteado;
   - se o roteador é da operadora ou próprio.
3. No SEELE, em CONFIGURAÇÕES, anote a frase do alcance da sala pessoal (o
   degrau). «IPv6 direto» e «endereço próprio» são os que interessam.
4. **Não mexa no roteador** durante a medida: o que se quer saber é o caso de
   quem nunca mexeu.

## As ligações

Faça **seis ligações pessoais** (`@CÓDIGO`), de pelo menos 2 minutos cada,
falando:

| # | quem liga | o que muda |
|---|---|---|
| 1 | A → B | nada (as duas casas como estão) |
| 2 | B → A | nada |
| 3 | A → B | A sem IPv6: desligue no sistema (macOS: Ajustes › Rede › Detalhes › TCP/IP › Configurar IPv6: «Somente link local»; Windows: desmarque «Protocolo IP versão 6» no adaptador) |
| 4 | B → A | B sem IPv6, A de volta como estava |
| 5 | A → B | A no 4G/5G do celular (ponto de acesso), B como estava |
| 6 | B → A | o mesmo, invertido |

Não configure o relay da Cloudflare nem ligue a ponte de um amigo: se a
ligação só abrir por um deles, a resposta muda de pergunta. Se uma ligação não
abrir, anote a frase da tela e siga para a próxima.

## Depois de cada ligação: o diagnóstico (os dois)

Em CONFIGURAÇÕES, no bloco **DIAGNÓSTICO DAS CHAMADAS**, aperte **COPIAR
DIAGNÓSTICO** e cole num arquivo `ligacao-<#>-<A|B>.jsonl`. O registro grava,
no cabeçalho e em cada troca de caminho:

- `como`:
  - `rede_local`, `ipv6`, `endereco_publico`;
  - `furo_pelo_ponto`;
  - `relay_cloudflare`, `ponte`.
- `familia`: `ipv4` ou `ipv6`.
- `candidato`: `host`, `srflx`, `prflx` ou `relay`.

O registro não leva voz nem mensagens. Ele leva os endereços IP do caminho,
então combine com o amigo antes de mandar.

## O que conta como resultado

Uma linha por ligação, e as duas pontas por ligação (o caminho visto de cada
lado pode ser diferente):

| # | IPv6 A | IPv6 B | abriu? | `como` (A) | `como` (B) | `familia` | tempo até a voz | troca de caminho? |
|---|---|---|---|---|---|---|---|---|

**Como ler:**

- `familia = ipv6` com `como = ipv6` nas ligações 1 e 2: o IPv6 direto
  funciona entre essas duas casas sem mexer em nada.
- `furo_pelo_ponto` com as duas casas tendo IPv6: o firewall de um dos
  roteadores recusa a entrada pelo IPv6 (o caso que o degrau 2 já avisa:
  «chance», não certeza).
- Ligações 3 a 6: o que sobra sem IPv6. É a fatia que o relay de quem liga e a
  ponte de um amigo cobrem (ADR 0074).

## Onde guardar

O resultado vira uma medida neste diretório:

- o arquivo: `docs/medidas/AAAA-MM-DD-ipv6-entre-duas-casas.md`;
- os registros crus, sem os IPs se o amigo preferir: num diretório `brutos-…`
  ao lado.

Uma conclusão de 5 linhas no topo, como em `2026-12-01-voz-sob-wifi.md`.
