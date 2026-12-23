# 0021 — Quem entra num Dogma: convite de uso único, senha como alternativa

Status: aceito · o convite de uso único virou de vários usos, contados por
pessoa e com prazo opcional, pelo [0071](0071-o-convite-que-entra-direto.md)

> **Vocabulário.** Esta página é anterior ao [ADR
> 0035](0035-o-codigo-deixa-de-falar-evangelion.md) e diz `Dogma` onde o
> produto hoje diz **servidor** — inclusive no título e no nome do arquivo. O
> texto fica como foi escrito: o 0035 preserva de propósito o registro de
> ontem, e o `docs/glossario.md` é a autoridade sobre a palavra de hoje.

Contexto: `specs/08-seguranca.md` fechava a seção de autenticação com **[EM ABERTO — escolher em M2]** e uma recomendação: *"chave pública como mecanismo primário, com convite por token de uso único para entrada em um Dogma. Senha como fallback opcional configurável pelo operador."* A escolha nunca foi feita, e o efeito prático só ficou visível quando surgiu a pergunta de compartilhar acesso com um amigo: **não havia porteiro nenhum.** Quem alcançasse a porta UDP completava o handshake e ganhava uma conta.

Para uma rede local entre duas máquinas isso é o comportamento certo, e é por isso que passou despercebido por cinco milestones. No dia em que alguém abre a porta no roteador, deixa de ser.

Decisão: implementar exatamente o que a spec recomendava — os dois mecanismos, com o convite como primário.

**Convite de uso único.** 160 bits de aleatoriedade em base32 de Crockford (sem `0`, `1`, `I`, `O`, `L`, porque alguém vai ditar isso por telefone). Vale sete dias e uma vez só. O consumo é um `UPDATE ... WHERE usado_em IS NULL`, então dois clientes com o mesmo convite no mesmo instante não passam os dois.

**Senha do Dogma.** Argon2id, como a spec pede nominalmente. Para quem prefere um segredo único do grupo.

**Um Dogma sem nenhum dos dois continua aberto.** É o padrão, de propósito: é o que faz o teste em rede local funcionar sem cerimônia. O `seeled` avisa em voz alta ao subir assim escutando fora do loopback — um padrão inseguro que se anuncia é diferente de um padrão inseguro silencioso.

O segredo viaja no `Hello`, portanto **antes** do desafio-resposta. Deliberado: gastar verificação de assinatura com quem nem devia estar batendo à porta é trabalho de graça para quem varre a internet. O canal já é TLS 1.3 desde o primeiro byte.

A recusa é sempre `CredentialRejected`, seja senha errada, convite gasto ou vencido. `specs/08-seguranca.md` exige falha uniforme, e um erro que distingue os casos conta a quem está adivinhando qual palpite chegou mais perto. O motivo real vai para o log do operador, que tem direito de saber o que houve na máquina dele.

Alternativas:

1. **Só senha.** Mais simples e pior: não dá para revogar o acesso de uma pessoa sem trocar para todo mundo, e uma senha compartilhada vaza pelo membro mais descuidado.
2. **Só convite.** Quase escolhido. A senha ganhou lugar porque um grupo fixo e pequeno — que é o caso de uso central — não quer gerar convite toda vez que alguém reinstala o cliente.
3. **Lista de chaves públicas autorizadas**, estilo `authorized_keys`. É o fim certo desta estrada e exige o amigo mandar a chave dele antes, o que inverte o fluxo social: quem convida é quem tem trabalho. Fica para quando houver administração de verdade.

Consequências:

- Um Dogma exposto na internet tem como se fechar, o que antes não tinha.
- O convite é o que torna uma URL compartilhável defensável: um token gasto que vaze depois não vale nada. Ver ADR 0006.
- **Não resolve abuso de quem já entrou.** Um convidado legítimo pode inundar de mensagens; não há limitação de taxa (dívida registrada, `DisconnectReason::RateLimited` existe e nunca é enviado). — *Fechado depois, pelo ADR 0025: dois baldes de fichas, um por endereço antes de autenticar e outro por conexão depois, com aviso antes da porta.*
- A senha em Argon2id custa alguns milissegundos por handshake, de propósito. Não é caminho quente.

Custo de reverter: **baixo**. Um módulo, uma migração aditiva, e um campo opcional no `Hello` que Dogmas abertos ignoram.

## Emenda (22/12/2026): o aparelho pode lembrar a senha

**Divergência registrada:** o parecer de segurança recomendou a caixa desmarcada na página. Fica marcada nas duas: a reclamação que trouxe a mudança inclui o navegador, e aquele navegador já guarda a identidade com que a pessoa entra. O aviso de computador de outra pessoa fica logo abaixo da caixa.

Num servidor com senha e sem a aprovação do dono, a porta não reconhece quem já entrou, e o app e a página não guardavam a senha: quem a digitou certo era cobrado de novo a cada abertura do app e a cada página recarregada. Agora o diálogo tem a caixa «Lembrar neste aparelho», marcada, e a volta não pergunta.

- **No app**, a senha fica no cofre do sistema: o Chaveiro no Mac e o Gerenciador de Credenciais no Windows, só neste computador (`persistence=Local`; o padrão do Windows pode acompanhar a conta para outros). Nunca num arquivo do SEELE nem no registro. **No Linux ainda não:** traria doze pacotes novos e ninguém provou o cofre com a janela aberta. Sem cofre, ela não é guardada, e a caixa não aparece.
- **Na página**, no registro do servidor, cifrada por uma chave do WebCrypto que não se exporta, como a chave de envelope (ADR 0076). **O limite:** protege de quem copia o banco do navegador. Um script que rodasse dentro da página, ou quem usa aquele navegador, consegue entrar. Por isso a página avisa para não marcar em computador de outra pessoa.
- **É do servidor, pela chave dele, e da pessoa.** Só sai depois de o outro lado provar a chave. Num endereço que já apresentou outra chave ela não sai, porque ali o pino vale mais que a impressão esperada (ADR 0003).
- **Só é guardada depois de o servidor aceitar.** Recusada, é apagada na hora e o diálogo abre com o motivo; ela não é tentada de novo.
- **A frase para quem já entrou e não tem senha guardada** é «Este servidor está pedindo senha.»: vale para a porta que mudou e para quem não quis guardá-la, porque o app não sabe qual dos dois foi.
- **O cofre é que confirma.** A tela só diz «Senha esquecida» quando ele confirma, e abrir o menu não lê o segredo.
- **Tirado o servidor da lista e com o cofre sem responder,** a chave do servidor, e não a senha, fica num arquivo, e a abertura seguinte do app tenta apagar de novo.
- **Não vai ao arquivo de chaves antigas** que a página guarda ao entrar na conta.
- **Some** também quando a pessoa remove o servidor da lista, entra com a caixa desmarcada, escolhe «Esquecer a senha guardada» no menu do servidor, sai da conta ou troca de identidade.
- **O servidor que lembra quem entrou pela senha** (2.1.0) convive com isto: a senha guardada vai, ele a aceita e renova a lembrança.

O link continua sem levar a senha (ADR 0006), e nada muda no fio: o servidor a recebe no `Hello`, como sempre. Funciona com os servidores que já estão no ar.

Quem ganha acesso à conta do sistema desta pessoa pode ler a senha do servidor, como já podia usar a `identity.key` dela.
