# A conta SEELE: entrar se quiser, ser a mesma pessoa em todo lugar — desenho

**Data:** 2026-12-01 · **Ramo de integração:** o mesmo da frente de alcance (as duas frentes andam juntas, decisão do dono)

## Por que

Hoje o SEELE funciona sem cadastro, e cada máquina é uma pessoa: a identidade é uma chave Ed25519 de 32 bytes por máquina (`identity.key`, ADR 0017/0061), e o código pessoal sai dela (ADR 0060). Quem usa o PC e o notebook aparece como duas pessoas nos servidores, com dois códigos, duas listas de servidores e duas agendas de amigos. O dono quer o modelo do AnyDesk: **usa sem conta, como hoje; se quiser, entra numa conta em Configurações › Conta, e o app e a página do navegador trazem os servidores, os amigos e o resto.** A conta é também a base dos planos pagos futuros (máquinas, servidores, limites), que **não** entram agora.

## Decisões do dono (01/12/2026)

1. **Sem conta continua funcionando como hoje.** A conta é opcional, numa aba **Conta** das Configurações, no app e na página do navegador.
2. **A mesma pessoa em todo lugar, com o mesmo código.** Entrar num aparelho novo traz **a mesma identidade** (a mesma chave), e não só as listas.
3. **O cofre (1):** a chave da identidade é guardada na conta **cifrada no aparelho**, com uma chave derivada da senha. O servidor de contas só guarda um bloco que não consegue abrir.
4. **Frase de recuperação de 24 palavras** (BIP39, lista oficial em português), exibida em blocos numerados e confirmada pedindo algumas palavras em posições sorteadas. As 24 palavras **são** a própria chave de 32 bytes escrita de outro jeito (256 bits + 8 de checagem): quem já usa o SEELE ganha a frase **sem mudar de código**, e a frase recria a identidade em qualquer aparelho **mesmo sem o servidor de contas**.
5. **Entrar por e-mail e senha (a)**, com confirmação por e-mail. A conta continua presa à chave por baixo: o e-mail é só o jeito de entrar e de ser avisado. «Entrar com Google/Discord» fica para depois.
6. **Infraestrutura:** o serviço de contas roda na VPS que já hospeda o ponto de encontro, como **processo separado** (usuário e serviço próprios), com **backup cifrado fora da VPS**, desenhado para mudar de máquina depois. Se a VPS cair, o login fica indisponível, mas as ligações e os servidores continuam como sem conta.
7. Esquecer a senha e perder as 24 palavras **perde a identidade**: é o preço de o servidor nunca conseguir ler a chave, e a tela diz isso com essas palavras antes de mostrar a frase.

## Decisões do coordenador (a conferir pelo dono)

- **A. As listas também vão cifradas.** Servidores, amigos e preferências sincronizados viajam e moram na VPS cifrados com uma chave que só os aparelhos da pessoa têm. A VPS sabe que a conta existe, o e-mail, a chave pública e o tamanho do que guarda — não em quais servidores a pessoa está nem quem são os amigos dela (o mesmo cuidado com metadado do ADR 0022 e da ponte de amigo).
- **B. Trocar a senha pelo e-mail não abre o cofre.** «Esqueci a senha» pede as 24 palavras (o aparelho que confirma fica para depois, item I). Um link por e-mail sozinho **não** redefine a senha da conta: quem tomasse o e-mail de alguém tomaria a conta junto. O e-mail serve para confirmar o endereço e avisar de cada entrada nova.
- **C. Entrar num aparelho que já tem identidade diferente** pergunta: «Este aparelho já é **outra pessoa** (código XXXX-…). Trocar para a pessoa da conta? A identidade deste aparelho fica guardada e pode ser recuperada pela frase dela.» A identidade antiga é **arquivada**, nunca apagada.
- **D. Criar conta num aparelho que já tem identidade** usa **a identidade dele** (o código não muda). Sem identidade, cria uma.
- **E. A página do navegador** entra na mesma conta: a chave é aberta na página (Argon2id e a cifra rodam no wasm que ela já tem) e fica só na memória da aba, a não ser que a pessoa marque «lembrar neste navegador». A página continua sem hospedar (ADR 0063) e sem agenda própria: com conta, ela mostra os servidores e os amigos da conta.

### Depois da revisão de construtor (coordenador, a conferir)

- **F. A página só entra; criar conta é no app** (até 03/12/2026; ver o acréscimo abaixo). As chaves da página são do WebCrypto e **não exportáveis** (`identidade-web.js`), então a identidade do navegador não vai para o cofre nem vira 24 palavras. Quem só usa a página e cria conta por ela ganha uma identidade nova (um código novo). Ao entrar na conta pela página, a chave da conta passa a valer em todos os servidores; as chaves por servidor e a identidade pessoal antigas ficam **arquivadas** no IndexedDB (não apagadas), e os contatos da página **somam** aos amigos da conta.
  - **Acréscimo de 03/12/2026 (pedido do dono, decisão do coordenador): a conta também se cria fora do app, na página do site `https://get.seele.sh/conta/`.** O dono: «deveria dar pra criar a conta pelo navegador, por que só dá pelo app?». As chaves do WebCrypto continuam não exportáveis, então a página não usa nenhuma delas: o formulário gera uma **identidade nova** dentro do `seele_web_conta.wasm` (a feature `conta` do `seele-web`, ação `gerar`, com o acaso do `crypto.getRandomValues`), mostra as **24 palavras** dela com o mesmo aviso do app (item 7), pede «guardei» e confere **três** palavras em posições sorteadas (`conferir`; o app confere quatro), e só então cria a conta (`criar`): o sal, o Argon2id com os parâmetros fixos, o cofre e a assinatura do desafio, na mesma ordem do `Conta::criar` do app. Para a mesma identidade, senha, sal, nonce e desafio, o `POST /v1/contas` da página é o do app **byte a byte** (o mesmo vetor fixo em `crates/seele-conta/tests/api.rs`, `crates/seele-web/tests/conta.rs` e dentro do `.wasm` em `xtask/web/conta.mjs`). A página confirma o e-mail (o link do e-mail, ou colado nela) e termina dizendo para entrar no app ou em `seele.sh` com o e-mail e a senha: **a página do site nunca entra**, não guarda nada (nem IndexedDB, nem `localStorage`) e esquece a identidade ao sair. Quem entra depois, no app (C) ou na página do navegador (o «entrar» de hoje: a chave vai ao WebCrypto como não exportável, as chaves antigas da página ficam arquivadas e os contatos somam), recebe essa identidade pelo cofre. O site não compila Rust: o `seele_web_conta.wasm` do `cargo xtask pacote-web` vai copiado para ele com o commit do SEELE e o SHA-256 num manifesto, e um teste do site confere os dois. O serviço de contas aceita a origem `https://get.seele.sh` com um segundo `--origem` (`docs/implantar-contas.md`). A aba Conta do `seele.sh` continua só entrando, com um link «Criar conta» para a página do site; o app mantém a criação dele.
- **G. Trocar a identidade do aparelho (C) é trocar de pessoa por inteiro, com aviso.** É o mesmo humano, então: os servidores hospedados ali **passam** para a pessoa da conta na próxima subida, e a tela de troca lista quais antes de confirmar; amigos, servidores em que entra e bloqueados **somam** às listas da conta; a chave antiga vai para um arquivo de identidades (com a frase dela à mão para recuperar).
- **H. Sair não troca de pessoa.** Sair para a sincronização e apaga a sessão e o cofre aberto deste aparelho; a `identity.key` fica (o arquivo cru é contrato da linha legada, ADR 0061), e o aparelho continua sendo a pessoa. Quem quer que ele deixe de ser marca «remover minha identidade deste aparelho» (a chave vai para o arquivo e nasce uma nova). **Encerrar um aparelho perdido** pela lista só corta a sincronização dele, e a tela diz com essas palavras que quem tem o aparelho continua com a chave; o remédio de verdade é trocar de chave (um código novo) ou, no futuro, a chave por aparelho (opção 3).
- **I. Confirmar por um aparelho já conectado fica para depois.** Nesta entrega, «esqueci a senha» é só pelas 24 palavras, e a tela diz isso.
- **J. O desafio do serviço de contas é assinado com rótulo próprio e mais de 32 bytes**, para que um servidor 0.15 malicioso (que assina qualquer desafio de 32 bytes, ADR 0061) não consiga uma assinatura que valha na conta.
- **K. A mesma pessoa em dois aparelhos no mesmo servidor:** vale o que já existe — o último aparelho a entrar na voz fica com o assento (`server.rs`, `seat`). Registrado no ADR.
- **L. Sincroniza só a linha 1** (a agenda, os conhecidos e as preferências são por linha, ADR 0061).

### As duas últimas decisões do dono (01/12/2026)

- **M. Dois aparelhos recebendo ligações: o ponto de encontro passa a saber o aparelho (1-a).** O registro do código leva um identificador do aparelho; vale o **último que ligou «receber ligações»**, e os outros ficam sabendo («suas ligações estão chegando no PC X») e param de disputar. Entra no mesmo ponto novo da frente de alcance (deploy do dono). Até o deploy, o app avisa, ao entrar na conta num segundo aparelho, que só um deve ficar recebendo ligações.
- **N. A chave das listas sai da identidade (2-a):** HKDF da chave da identidade com rótulo próprio. As 24 palavras recuperam tudo (identidade e listas). Aceito: quem lê a `identity.key` do disco lê as listas — essa pessoa já se passaria pelo dono em qualquer lugar.

## O que entra nesta entrega

1. **O serviço de contas** (um binário novo do workspace, ex. `seele-contas`): HTTP atrás do proxy TLS que a VPS já tem para o `--sinal`, SQLite, sem estado em memória que não possa cair. Pontos: criar conta, confirmar e-mail, entrar, sair, trocar senha, recuperar pela frase, ler/gravar o cofre, ler/gravar as listas, apagar a conta, listar e encerrar sessões (aparelhos). Limites de tentativa por IP e por conta. Envio de e-mail por SMTP configurável (o provedor e as credenciais são do dono, no deploy).
2. **A senha nunca chega ao servidor.** No aparelho, Argon2id(senha, sal da conta) gera duas chaves: uma de **autenticação** (o servidor guarda só o hash dela) e uma do **cofre** (nunca sai do aparelho). O cofre guarda a chave da identidade e a chave das listas.
3. **A conta é a chave pública.** Criar a conta, recuperar pela frase e trocar a senha exigem uma **assinatura** da chave da identidade sobre um desafio do servidor: só quem tem a chave mexe na conta dela.
4. **A frase de 24 palavras:** gerar a partir da chave existente, mostrar em blocos numerados, confirmar posições sorteadas, e **digitar** a frase (com correção de palavra pela lista e conferência do dígito de checagem) para recuperar — também sem conta, como «recuperar identidade» na tela de identidade.
5. **Sincronização:** a lista de servidores que a pessoa usa (os guardados/da trilha, com nome, endereço/convite e ícone; os servidores que ela **hospeda** aparecem nos outros aparelhos como «hospedado no PC X», sem mover o banco), os **AMIGOS** (código, nome, e a lembrança «é ponte» da frente de alcance), o perfil (nome, avatar, banner) e as preferências que fazem sentido entre aparelhos. Cada item tem versão, e a junção é por item (o último que mudou vence; apagar é uma marca, não um sumiço).
6. **No app:** Configurações › Conta (entrar / criar / sair / aparelhos conectados / mostrar a frase / apagar conta), o aviso de troca de identidade (C), e o primeiro uso sem conta inalterado.
7. **Na página:** a mesma aba Conta, e a lista de servidores e amigos vinda da conta.
8. **LGPD:** um texto curto do que a conta guarda e onde; apagar a conta apaga tudo do servidor na hora (o backup expira no prazo dele, dito no texto); exportar os dados da conta (o que o servidor tem, que é pouco e quase todo cifrado).
9. **ADR** novo: a identidade pode viver em vários aparelhos (emenda o 0061: «uma por máquina» passa a ser «uma por pessoa, que pode estar em várias máquinas»), o cofre, a frase e o serviço de contas.

## Não-objetivos

Planos pagos, máquinas e servidores na plataforma; login social; mensagens ou conteúdo de servidor passando pela conta; presença/«online» dos amigos; chave por aparelho assinada pela conta (a opção 3, evolução futura); o deploy (é do dono: o código e um roteiro de implantação ficam prontos).

## Anti-objetivos

- O servidor de contas conseguir ler a chave, as listas ou a senha.
- A conta virar obrigatória para qualquer coisa que hoje funciona sem ela.
- Quem já usa o SEELE mudar de código por causa da conta.
- Um link por e-mail bastar para tomar a conta de alguém.
- Uma queda do serviço de contas (ou da VPS) impedir ligar, hospedar ou entrar num servidor.

## O que existe e pesa

- `crates/seele-core/src/identity.rs`: a chave em `<pasta da identidade>/identity.key`, 32 bytes crus, `0600` (ADR 0017/0061); uma pasta da identidade comum a todas as linhas de versão.
- `apps/seele-app/src/servidores.rs`: os servidores que esta máquina hospeda (`<config>/servidores.json`, um banco por servidor). Os servidores em que a pessoa **entra** estão na trilha (`conhecidos`, pins TOFU).
- `crates/seele-core/src/agenda.rs`: os AMIGOS, locais.
- O servidor SEELE já separa duas conexões vivas da mesma pessoa (`session.rs`), o que sustenta a mesma chave em dois aparelhos ao mesmo tempo.
- A sala pessoal registra o código no ponto de encontro (`MORO2/MORO3`): com a mesma chave em dois aparelhos «recebendo ligações», os dois registram o mesmo código.

## O que fica para quem constrói

O framework HTTP e o formato das mensagens; os parâmetros do Argon2id (dentro do recomendado, iguais no app e no wasm); a cifra (XChaCha20-Poly1305 ou AES-GCM); quais preferências sincronizam; a forma da junção por item; o texto final das telas (UX), no sentido acima; o formato do identificador de aparelho no registro do ponto (decisão M).
