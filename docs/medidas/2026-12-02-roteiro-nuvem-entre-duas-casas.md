# Roteiro: a voz e a tela pela nuvem entre duas casas

**Data:** 2026-12-02 · **O que é:** um roteiro de medida, não uma medida. Ainda
não foi feito. Plano «a voz e a tela pela nuvem» (onda 3), ADR 0075. A medida
da bancada está em `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`, seção
«Onda 3 — com o produto».

**A pergunta.** Com o app num PC de uma casa e a página no celular de outra,
pela Cloudflare de verdade:

- a voz vai e volta;
- a tela do app aparece no celular, e no Safari do iPhone em especial;
- quanto trava;
- se a voz some quando a tela abre.

A bancada já respondeu isso com o WebKit do Playwright no mesmo computador. Só
duas casas respondem pelo Safari de verdade, pela rede do celular e pelo
caminho até a borda da Cloudflare de cada um.

**Quem faz:** o dono, no PC com o app, e um amigo, com o celular, cada um na
própria casa. O celular fica no 4G/5G, ou no Wi-Fi da casa dele. Um iPhone
responde o que falta. Um Android com Chrome também conta, como segunda linha.

## Antes de começar: o que precisa estar no app

- **As correções da onda 3 integradas.** A medida achou três defeitos que o
  roteiro pegaria antes de qualquer outra coisa:
  - **A colisão de ofertas** da página, que a N11 tira do protocolo.
  - **A tela do VideoToolbox não se decifra na página** (N12).
  - **A tela que começa cedo demais não abre.** Uma transmissão que começa
    logo que a nuvem liga perde a abertura.

  Enquanto esse último não for corrigido, siga o passo 5 abaixo: espere uns
  5 segundos na sala antes de compartilhar.
- **Que codificador o PC usa.** O app não deixa escolher. Anote o sistema:
  - **Mac:** a tela sai pelo VideoToolbox. Sem a N12, o esperado é que a
    imagem **não apareça** no celular, nem no Chrome nem no Safari (a voz
    passa).
  - **Windows:** a tela sai pelo codificador da placa (Media Foundation), ou
    pelo OpenH264 se a placa não tiver um. O Media Foundation ainda não foi
    medido pela nuvem.

  Na bancada, o OpenH264 (CABAC, `profile_idc` 100) decodificou no WebKit e no
  Chromium.

## A nuvem no app (o dono, uma vez)

1. Em **REDE › A NUVEM DE VOZ E TELA**, preencha um dos dois blocos:
   - o **ID DA CONTA** e um **TOKEN DA API COM REALTIME**, e aperte **CRIAR O
     APP NA MINHA CONTA**;
   - ou o **APP ID DO SFU** e o **SEGREDO DO APP** de um app que já existe, e
     aperte **GUARDAR O APP**.

   Nunca cole o token nem o segredo em mensagem, print ou arquivo.
2. Em **ANTES DE USAR A NUVEM**, leia e aperte **LI E ACEITO**.
3. Aperte **TESTAR A NUVEM**. Tem de aparecer «A Cloudflare aceitou o app».
   Se aparecer outra frase, anote-a e pare aqui.
4. Anote o uso do mês que a tela mostra (GB pela nuvem). Ele serve para
   comparar no fim.

## Anotar antes de ligar (cada um)

| quem | o quê |
|---|---|
| dono | sistema do PC (macOS ou Windows, versão); placa de vídeo, no Windows; operadora e tipo de conexão (fibra, cabo, rádio) |
| amigo | modelo do celular; versão do iOS ou do Android; navegador (Safari, Chrome); 4G/5G ou Wi-Fi; operadora |

## A ligação

1. **O dono hospeda e convida.** Num servidor que o dono hospeda, copie o
   **link do navegador** («Para quem entra pelo navegador, sem o app — no
   celular, é este») e mande ao amigo.
2. **O amigo entra pela página.** Abre o link no navegador do celular,
   escolhe um nome e entra. Quando o navegador pedir o microfone, permita.
3. **Os dois entram na mesma sala de voz.** No app, o estado da ligação tem de
   mostrar **«PELA NUVEM»** depois de alguns segundos. Anote quanto tempo
   levou para aparecer, ou se não apareceu.
4. **A voz, 1 minuto.** Os dois falam, um de cada vez, contando de 1 a 20.
   Anote:
   - se cada um ouve o outro;
   - se há cortes, e quantos.
5. **Espere uns 5 segundos na sala.** Depois, o dono **compartilha a tela**
   com algo que se mexe o tempo todo: um vídeo, ou um relógio com segundos.
6. **O amigo assiste.** Toca na transmissão do dono para assistir. Anote:
   - **se aparece imagem**, e quantos segundos levou;
   - ou a frase que aparece no lugar. Um «ESTE APARELHO NÃO DECODIFICA
     avc1.…» é a resposta que mais importa: tire um print com o código
     inteiro;
   - **se a voz do dono sumiu quando a tela abriu**, e por quanto tempo. Na
     bancada, com o WebKit, ela sumiu até cerca de 1 s ao abrir a tela.
7. **Três minutos assistindo**, falando de vez em quando. O amigo conta:
   - quantas vezes a imagem **travou** (parou e voltou);
   - quanto tempo, mais ou menos, ficou parada na pior delas;
   - se a voz cortou.
8. **A troca de rede (se der).** Com a tela aberta, o amigo troca do Wi-Fi
   para o 4G/5G, ou ao contrário. Anote:
   - se a página volta sozinha;
   - em quanto tempo;
   - se a imagem e a voz voltam.
9. **O fim.** O dono para de compartilhar. Na página, a tela tem de fechar
   sozinha. Os dois saem da sala.

## A mesma ligação sem a nuvem (para comparar)

No app, aperte **RETIRAR O ACEITE**. Repita os passos 3 a 7: agora o
«PELA NUVEM» não aparece, e a voz e a tela saem do PC do dono. Anote as
mesmas coisas. No fim, aperte **LI E ACEITO** de novo, se a nuvem deve
continuar ligada.

## Depois: o que mandar

- **O dono:**
  - Em CONFIGURAÇÕES, no bloco **DIAGNÓSTICO DAS CHAMADAS**, aperte **COPIAR
    DIAGNÓSTICO** e cole num arquivo `nuvem-dono.jsonl`, logo depois de cada
    uma das duas ligações.
  - Anote o uso do mês de novo. Ele tem de ter subido depois da ligação pela
    nuvem.
  - No painel da Cloudflare, em **Realtime › SFU**, tire um print do gráfico
    de uso do app no horário da ligação.

  Nada disso pode levar o token ou o segredo.
- **O amigo:** os prints da imagem aparecendo e de qualquer frase de erro,
  com a hora.

## A tabela para preencher

| # | caminho | «PELA NUVEM» em | voz ida/volta | imagem apareceu em | voz sumiu ao abrir a tela | travadas em 3 min | pior travada | voltou da troca de rede |
|---|---|---|---|---|---|---|---|---|
| 1 | pela nuvem | | | | | | | |
| 2 | sem a nuvem | — | | | | | | — |

**O que responde a pergunta:**

- **Pela nuvem, a imagem aparece no Safari** e não trava mais que sem a nuvem:
  a onda 3 fecha.
- **«ESTE APARELHO NÃO DECODIFICA»** num Safari, com o OpenH264: o perfil do
  codificador volta à mesa. Quem decide é o coordenador; o print com o
  `avc1.…` é a evidência.
- **A imagem não aparece, sem frase de erro**, num Mac: é o defeito do
  VideoToolbox (N12), se ela ainda não estiver no app.
- **A voz some por mais de 1,5 s** quando a tela abre: o limiar de queda da
  nuvem com uma voz só (1500 ms) pode derrubar a nuvem de quem assiste.
  Anote quantas vezes.
