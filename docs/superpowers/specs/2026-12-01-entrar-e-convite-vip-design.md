# Entrar em mais um servidor sem sair da tela, e o convite VIP — desenho

**Data:** 2026-12-01 · **Ramo de integração:** `feat/voz-e-diagnostico`

## Por que

O SEELE já deixa ficar em vários servidores ao mesmo tempo (ADR 0031: várias sessões, a voz numa sala só). Dois atritos, nas palavras do dono:
1. «Clicar em mais e voltar para a tela inicial é desconfortável.» Entrar em mais um servidor deveria ser um modal onde se cola o link.
2. Entrar num servidor sempre passa pelo porteiro (ADR 0030), mesmo quando quem hospeda já convidou a pessoa. Ele quer, como no Discord, o **link geral** (passa pelo porteiro, como hoje) e o **convite** com limite de usos que entra **sem porteiro** — um «VIP access».

## Decisões do dono

- O `+` abre um modal por cima da sessão atual; nada fecha.
- Convite: **quem cria escolhe, convite por convite**, «entra direto» (VIP) ou «passa pelo porteiro»; o padrão é **entra direto**; usos e prazo ajustáveis.

## O que existe

- Convite de uso único, 7 dias (`crates/seele-server/src/admissao.rs`: `criar_convite`, `Passe`, `gastar`, `Recusa`; `UPDATE … WHERE usado_em IS NULL` como guarda de corrida), gerado na tela da portaria (`apps/seele-app/ui/camada-portaria.js` → comando `criar_convite_do_server` em `apps/seele-app/src/main.rs`). O token viaja no link (`seele_proto::uri`, campo `convite`) e no `Hello`.
- A portaria (`crates/seele-server/src/portaria.rs`) decide depois do desafio-resposta; hoje «um convite conferido não aprova ninguém» (ADR 0030) e só aparece no pedido com a observação.
- Os comandos de portaria e convite vivem «na casa, não no fio» (ADR 0030).

## Desenho

### Convite VIP (servidor + tela da portaria)
- Cada convite passa a ter: `usos_maximos` (1, 3, 5, 10 ou outro número ≥ 1), prazo (1 dia, 7 dias, 30 dias ou sem prazo; padrão 7 dias) e `entra_direto` (padrão sim).
- **O uso é contado por pessoa (impressão da chave), não por conexão:** quem já entrou com aquele convite e volta não gasta outro uso. A corrida entre duas pessoas no último uso continua decidida por um `UPDATE` atômico condicionado.
- **Entra direto:** um convite válido, com uso disponível e `entra_direto`, grava a decisão `admitido` na portaria em nome do convite (com a observação dele) e a pessoa entra sem esperar. O **banimento continua valendo** (a terceira camada). Um convite «passa pelo porteiro» se comporta como hoje.
- Quem hospeda vê, por convite: observação, tipo, usos (gastos/máximo), prazo, **quem entrou com ele** (nome e impressão curta) e um botão **REVOGAR**.
- Convites que já existem no banco migram como hoje se comportam: 1 uso, passa pelo porteiro, prazo original.
- A recusa para quem está de fora continua uniforme (`CredentialRejected`); o motivo detalhado é só do log de quem hospeda.
- **O fio não muda**: o token é o mesmo campo do link e do `Hello`. Versões antigas do cliente entram com um convite VIP normalmente.
- ADR novo `0071` emenda o 0030 (o convite pode aprovar, quando quem criou disse que pode) e o 0021 (convite de vários usos), registrando o preço: um link VIP encaminhado deixa entrar quem o tiver, até acabarem os usos — por isso usos, prazo, a lista de quem entrou e o revogar.

### O `+` abre um modal (casca do app)
- O `+` da trilha lateral abre um modal sobre a sessão atual: um campo «cole o link ou o código do servidor», ENTRAR e CANCELAR (Esc fecha). Aceita o que a tela inicial aceita hoje (link `seele://…`, código curto, link com convite).
- Entrar usa o mesmo caminho da tela inicial (`irParaOServidor`, `camada-servidores.js`), não um caminho novo; o erro aparece dentro do modal, com as frases que já existem; sucesso fecha o modal e abre a sessão nova na trilha, sem fechar as outras.
- Opcional, se couber sem esforço: os servidores visitados recentemente como atalhos no modal.

## Não-objetivos
Mudar o fio; convites na página do navegador (a página não hospeda); permissões novas de quem pode convidar (fica quem pode hoje).
