# O negócio do SEELE: grátis no máximo, Premium cego, Empresa

**Data:** 02/12/2026 · **Situação:** decisões do dono registradas; preço e meio de pagamento em aberto.

## Por quê

O SEELE compete com um serviço gratuito e enorme (o Discord). Ninguém troca de app para ter menos. Então o que é grátis no SEELE é **tudo no máximo**, e o dinheiro vem de coisas que custam dinheiro de verdade ou que só existem nos servidores do SEELE — sem nunca dar ao SEELE acesso aos dados de quem usa.

## As três camadas

| Camada | Para quem | O que é | Quem paga |
|---|---|---|---|
| **Grátis** | todo mundo | app, servidor caseiro, voz, tela, câmera e texto **na qualidade máxima**, servidores sem limite, todos os mods, a nuvem com a chave da Cloudflare da própria pessoa. Sem cadastro. | ninguém |
| **Premium** | um grupo | o **servidor sempre ligado** numa máquina do SEELE, **cego**, mais vantagens que moram nos servidores do SEELE | os membros do grupo, juntando (decisão do dono, opção b) |
| **Empresa** | organização | licença comercial, cota, suporte, gestão de equipe (o `SEELE-EMPRESAS` e o `PLANO-DE-CONTAS.md` do site) | a empresa, por proposta |

## Decisões do dono (02/12)

1. **A qualidade é igual para todos.** Nada da versão grátis é piorado de propósito para vender o Premium.
2. **O carro-chefe do Premium é o servidor sempre ligado**, para o grupo não depender do PC de quem hospeda.
3. **Ele roda numa VPS e é cego.** O dado do usuário não fica sob o poder do SEELE e o SEELE não tem acesso a ele: mensagens guardadas cifradas, voz e tela repassadas cifradas (a mesma ideia da cifra do grupo da nuvem, ADR 0075), a chave só com os membros.
4. **Os membros juntam para pagar** (como os impulsos do Discord), para o servidor não ficar na mão de uma pessoa só.
5. **Os mods não são exclusivos.**

## Propostas do coordenador (a corrigir)

- **Por que VPS e não a Cloudflare:** um grupo de 10 com uma tela em 1080p por 3 h/dia gera ~2 TB/mês; pela Cloudflare (1 TB grátis por conta, dividido entre todos) seriam ~US$ 110/mês por grupo pesado. Uma VPS com 20 TB inclusos custa ~€ 5/mês e cabe vários servidores; o servidor do SEELE já repassa a mídia sozinho.
- **O que o servidor cego ainda vê, dito na página do Premium:** quem está conectado, de que IP, quando e o tamanho do que trafega. O conteúdo, não.
- **O que muda por ser cego:** o servidor não modera conteúdo nem roda mods que leem mensagens (passam ao app dos membros); um convidado novo só lê quando a chave do grupo lhe for entregue — por um membro online ou deixada cifrada para ele no convite.
- **Vantagens além do servidor** (todas moram nos servidores do SEELE, então um fork não as copia): link personalizado (`seele.sh/nome`), selo e perfil verificados pela conta, a nuvem do SEELE sem chave própria, cópia cifrada da identidade e das configurações, acesso antecipado.
- **Quando as contribuições param:** um prazo de carência; depois o servidor dorme, e como os dados são cifrados e só os membros têm a chave, o grupo pode **levá-lo para casa** (o PC de um membro volta a hospedar). Nada se perde e o SEELE nunca precisa ler para migrar.

## Em aberto

- Preço, moeda e o que exatamente cada contribuição dá (horas, meses, um servidor).
- O meio de pagamento (Stripe é o candidato; decidir com recorrência, recibos, reembolso, notificações assinadas e Pix).
- O desenho técnico do servidor cego (frente própria, com o dono).

## As frentes, em paralelo

1. **Este plano** (feito, a corrigir).
2. **Identidade visual e site** — agente do Codex; protótipos aprovados pelo dono; o Premium aparece como «em breve».
3. **Servidor cego na VPS** — desenho com o dono, depois agentes.
4. **Conta e assinatura** — depois do meio de pagamento; o painel sem cobrança pode adiantar.
