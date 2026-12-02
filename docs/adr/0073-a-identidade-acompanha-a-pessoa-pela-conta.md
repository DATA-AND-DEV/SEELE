# 0073 — A identidade acompanha a pessoa pela conta, e o `identity.key` continua cru

Status: **proposto** · parte C3 do plano
`docs/superpowers/plans/2026-12-01-alcance-e-conta.md`, desenho
`docs/superpowers/specs/2026-12-01-conta-seele-design.md` (decisões 1–8 e
A–N)
Data: 2026-12-02
**Emenda o [ADR 0061](0061-a-identidade-e-uma-por-maquina.md).**

## Contexto

O 0061 fez a identidade ser **uma por máquina**: um `identity.key` de 32 bytes
crus, numa pasta fora das linhas (`seele_ffi::pasta_da_identidade`, a variável
`SEELE_IDENTIDADE`), que nasce uma vez e não muda. Ser a mesma pessoa em dois
computadores era copiar o arquivo à mão.

A conta SEELE (desenho de 01/12/2026) é opcional, no estilo «sem conta tudo
funciona»: quem entra passa a ser **a mesma pessoa, com o mesmo código, em todo
aparelho**. Isso muda duas coisas que o 0061 dava como certas: o conteúdo do
`identity.key` agora pode mudar com o app aberto, e a máquina passa a ter um
nome próprio (o id do aparelho) separado de quem a usa.

## Decisão

**1. O contrato cru do 0061 fica.** O `identity.key` continua 32 bytes crus, no
mesmo caminho, montado num lugar só (`so_um_lugar_monta_o_caminho_da_chave`),
com a mesma variável. A conta não cria formato novo: ela **troca o conteúdo**
do arquivo, e só em três atos da pessoa (abaixo). A linha legada (0.15) lê o
mesmo arquivo e passa a ser a pessoa nova na próxima abertura. A regra dos 32
bytes também fica: o desafio da conta é assinado com o rótulo `SEELE-CONTA-v1`
e tem mais de 32 bytes (decisão J), para que um 0.15 malicioso não obtenha uma
assinatura que valha nela.

**2. A identidade viaja num cofre que só o aparelho abre.** No aparelho,
Argon2id (64 MiB, 3 passes; iguais no app e no wasm) deriva da senha uma chave
de autenticação (o serviço guarda só o hash) e uma do cofre, que nunca sai. O
serviço guarda a chave da identidade selada e não consegue abri-la. Entrar abre
o cofre e confere a chave contra a pública da conta (`abrir_e_conferir`).

**3. A frase é a chave escrita de outro jeito.** As 24 palavras BIP39 são os 32
bytes exatos: recuperam a identidade e, pela decisão N, as listas (a chave das
listas sai da identidade por HKDF com rótulo próprio). **A frase é a única
forma da chave que atravessa a webview**, e só quando a pessoa pede, depois do
aviso com as palavras do desenho («esquecer a senha e perder as 24 palavras
perde a identidade»). A confirmação pede quatro posições sorteadas. A chave em
si, e a troca pendente que a carrega, ficam no Rust.

**4. Trocar e remover arquivam; nada é apagado.** Os três atos que mudam o
`identity.key` são: confirmar a troca ao entrar numa conta de outra pessoa
(decisões C e G), confirmar a recuperação pela frase (com ou sem conta), e
«remover minha identidade deste PC» (decisão H, que sorteia uma chave nova).
Antes de escrever, a chave atual vai para
`<pasta da identidade>/identidades/<CÓDIGO sem hífens>-<segundos Unix>.key`
(os mesmos 32 bytes crus), e CONFIGURAÇÕES › CONTA lista as guardadas com a
frase de cada uma à mão. A mesma chave é um não-ato. Escrever segue o
`arquivo_local::gravar` (0600, atômico).

**5. Trocar a identidade é trocar de pessoa por inteiro** (decisão G). A sala
pessoal religa com a chave nova na hora. Os servidores hospedados passam para a
pessoa nova **na próxima subida**, porque cada subida já declara o dono pela
identidade da máquina (ADR 0064); a tela de troca lista quais antes de
confirmar. Amigos e servidores daqui **somam** às listas da conta.

**6. Sair não troca de pessoa** (decisão H). Sair apaga a sessão deste aparelho;
o `identity.key` fica. Encerrar um aparelho pela lista só corta a sincronização
dele, e a tela diz que quem está com ele continua com a chave.

**7. O aparelho ganha um id, guardado com a identidade.** `<pasta da
identidade>/aparelho`: 8 bytes aleatórios, criados uma vez, que **não mudam com
a troca de identidade** (não são segredo; são desta máquina). A sala pessoal
assina a linha `APARELHO` (o id e a hora em que ligou o receber) no `MORO3`;
o ponto novo devolve `OUTRO` com prova a quem perdeu a vez, e essa sala para de
disputar o código e diz «suas ligações estão chegando em outro aparelho seu»
(decisão M). Versionado: ponto antigo ignora a linha; sala sem a linha se
registra como antes; um `OUTRO` sem a prova é ignorado. Se a linha não cabe, a
sala manda uma dica só; se ainda não cabe, vai sem a linha. Até o ponto novo
entrar no ar, entrar na conta com outro aparelho aberto avisa que só um deve
ficar recebendo ligações.

**8. A conta é da linha 1.** O estado (`<home>/conta`, 0600: endereço do
serviço, e-mail, sessão, lista, última sincronização) mora na pasta de dados, e
a sincronização é a da linha 1 (decisão L): servidores em que entra, amigos,
perfil (o nome), e os hospedados como «hospedado no PC X». Preferências não
sincronizam nesta entrega.

**9. O endereço do serviço é configurável.** Padrão: o do projeto
(`https://contas.seele.sh`, a confirmar no deploy); `SEELE_CONTAS` no ambiente;
ou CONFIGURAÇÕES › CONTA, fora da sessão. Só `https://`, ou `http://` no
próprio aparelho (testes, e quem sobe o serviço ao lado).

## Alternativas

- **Chave por aparelho, assinada pela da pessoa** (opção 3 do desenho):
  encerrar um aparelho perdido tiraria a chave dele de verdade. Exige mudar o
  fio de todo servidor e da sala pessoal. Fica para depois; o remédio de hoje é
  remover a identidade (um código novo).
- **Um formato novo de arquivo com a conta dentro:** quebraria a linha legada,
  que lê os 32 bytes crus, e o 0061 diz que esse arquivo é contrato.
- **Apagar a identidade antiga na troca:** mais simples, e irreversível. O
  arquivo custa 32 bytes por troca.
- **O id do aparelho derivado da identidade:** mudaria a cada troca, e dois
  aparelhos da mesma pessoa teriam o mesmo.

## Consequências

- O `identity.key` deixa de ser imutável. Quem guarda a chave em memória tem de
  religar: a sala pessoal religa no ato; hospedagens pegam a nova na próxima
  subida; sessões já abertas em servidores seguem com a antiga até reconectar.
- Perder a senha **e** a frase perde a identidade. É o preço de o serviço nunca
  ler a chave, e a tela diz isso antes de mostrar a frase.
- Quem lê o `identity.key` do disco lê as listas (decisão N). Essa pessoa já se
  passaria pelo dono em qualquer lugar.
- Os testes de ponta a ponta sobem o `seele-contas` real
  (`crates/seele-core/tests/conta_no_aparelho.rs`): criar sem mudar o código,
  entrar de outra pasta e virar a mesma pessoa, trocar com arquivo, recuperar
  pela frase, listas convergindo, sair sem trocar de pessoa.

## Custo de reverter

Baixo para o arquivo: tirar a conta deixa o `identity.key` e o `aparelho` onde
estão, e o 0061 volta a valer como está. As identidades guardadas continuam
legíveis (32 bytes crus). A linha `APARELHO` é opcional no fio: parar de mandá-la
volta ao registro antigo.
