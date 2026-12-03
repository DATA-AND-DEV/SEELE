# Protótipo dos e-mails da conta SEELE

Os 5 e-mails que o serviço de contas (`crates/seele-contas`) manda, redesenhados no sistema Frequência. É um protótipo para aprovação: **o Rust não mudou e nenhum e-mail foi enviado.**

Abra `index.html` no navegador: os 5 lado a lado, com escolha de tela (computador ou celular), modo (claro, escuro, pior caso, imagens bloqueadas) e motor (Chromium ou WebKit).

## O que tem aqui

| Caminho | O quê |
|---|---|
| `index.html` | Os 5 lado a lado, a partir das capturas, com o texto puro de cada um |
| `html/` | Os 5 HTML de verdade, com dados de mostra |
| `texto/` | A versão em texto puro de cada um (a parte `text/plain`), com o assunto |
| `eml/` | Os 5 como mensagem MIME completa (`multipart/alternative`), só para conferir. Não foram enviados |
| `modelos/` | Os mesmos HTML e textos com marcadores `{{link}}`, `{{aparelho}}`, `{{quando}}`, para a implementação |
| `imagens/chama@2x.png` | A Chama, 128 × 128, fundo transparente, para ser mostrada em 64 × 64 |
| `capturas/` | 80 PNG: 5 e-mails × Chromium e WebKit × 600 e 375 px × claro, escuro, pior caso, imagens bloqueadas |
| `CONFERENCIA.md` | A conferência automática (regras de e-mail enviável e de privacidade) |
| `ferramentas/` | `gerar.mjs` (fonte da verdade), `chama-png.mjs`, `capturar.mjs`, `indice.mjs`, `conferir.mjs` |

Para regerar tudo (Node e um Playwright já instalado; `PLAYWRIGHT=<caminho>` se não achar):

```sh
node prototipos-email/ferramentas/chama-png.mjs
node prototipos-email/ferramentas/gerar.mjs
node prototipos-email/ferramentas/gerar.mjs --modelo
node prototipos-email/ferramentas/capturar.mjs
node prototipos-email/ferramentas/indice.mjs
node prototipos-email/ferramentas/conferir.mjs
```

## Os textos novos

Cada aviso diz o que aconteceu, o que fazer se foi você (nada) e o que fazer se não foi. Vocabulário do glossário da interface: **24 palavras de recuperação** (e não «frase»), **identidade** (e não «chave»), **aparelho**, **Configurações › Conta**.

| | Assunto | Pré-cabeçalho |
|---|---|---|
| 1 | Confirme seu e-mail para ativar a conta SEELE | Falta só um passo. O link vale por 48 horas. |
| 2 | Alguém tentou criar uma conta SEELE com seu e-mail | Sua conta continua como estava: nada mudou. |
| 3 | Nova entrada na sua conta SEELE | {aparelho} entrou na sua conta. Se foi você, está tudo certo. |
| 4 | A senha da sua conta SEELE mudou | Os outros aparelhos saíram da conta. Se foi você, está tudo certo. |
| 5 | Sua conta SEELE foi apagada | Sua identidade continua nos seus aparelhos e nas suas 24 palavras. |

O corpo de cada um está em `texto/`. Os fatos foram conferidos no código do seele-contas: o link de confirmação não confirma sozinho (abre uma página com botão), trocar a senha derruba as outras sessões, trocar a senha e apagar a conta exigem a assinatura da identidade (um aparelho ou as 24 palavras), e as cópias de segurança cifradas expiram em 30 dias (`docs/implantar-contas.md`).

## Decisões

1. **Grafite nos dois modos.** O e-mail é escuro sempre (`#17181E`, cartão `#20212B`, laranja `#F47732`) e declara `color-scheme: light dark`. Para o Apple Mail e o iOS, isso quer dizer «já cuido do escuro», e eles não mexem nas cores. Os blocos `prefers-color-scheme: dark` e `[data-ogsc]`/`[data-ogsb]` só reafirmam as mesmas cores para quem reescreve cores (Outlook.com, Outlook no Mac).
2. **Pior caso testado: inversão total.** O Gmail no iPhone, no escuro, inverte qualquer e-mail. A captura `inversao` simula isso com filtro (é uma aproximação do algoritmo do Gmail): o e-mail fica claro, o texto escuro, o botão continua laranja e legível, e a Chama não muda (o Gmail não inverte imagens; o PNG transparente funciona nos dois fundos, como o DESIGN.md já mede: 4,78:1 no grafite e 3,55:1 no papel).
3. **Imagens bloqueadas.** A única imagem é a Chama, e o nome SEELE vem logo abaixo **em texto**: sem imagem, a assinatura continua. O `alt` é «Chama do SEELE», com cor e fonte para aparecer como texto laranja onde o leitor mostra o `alt`. Nenhuma informação está só na imagem.
4. **Botão à prova de Outlook.** VML (`v:roundrect`) para o Outlook do Windows; nos outros, um link com borda grossa da cor do botão, para a área toda ser clicável. No celular o botão ocupa a largura toda. O link também aparece como texto copiável, em fonte mono, que quebra em qualquer ponto.
5. **Tipografia sem fonte web.** A pilha começa em Inter e Inter Tight (quem tem instaladas vê a tipografia do site) e cai nas fontes do sistema. Nada é baixado: fonte web seria mais um pedido ao servidor a cada abertura. No Outlook do Windows, Segoe UI.
6. **Privacidade.** Nenhum pixel de rastreio, nenhum link rastreado, nenhum parâmetro na URL da imagem. A URL da Chama é a mesma para todo mundo (`https://contas.seele.sh/email/chama@2x.png`, servida pelo próprio `seele-contas`, sem depender da publicação do site), então buscá-la não identifica quem abriu. Alternativa ainda mais fechada: mandar a Chama embutida (CID, `multipart/related`), sem nenhum pedido externo; custa ~6 KB por e-mail e alguns leitores mostram a imagem também como anexo. Recomendo a URL fixa.
7. **Rodapé.** Diz por que a pessoa recebeu, que é aviso da conta e por isso não tem descadastro, «Dúvidas? Responda a este e-mail» e `SEELE · seele.sh`. Sem link de descadastro e sem `List-Unsubscribe`.
8. **Remetente com nome:** `SEELE <contas@seele.sh>` (hoje o `--smtp-remetente` é só o endereço).
9. **Resposta para `contact@seele.sh`**, o endereço que o site já usa. Os `.eml` levam `Reply-To: contact@seele.sh` e `Auto-Submitted: auto-generated` (evita resposta automática de férias).
10. **Data no horário de Brasília.** Hoje o texto diz `2026-12-03 17:32 UTC`. Proposta: «3 de dezembro de 2026, às 14:32 (horário de Brasília)». O servidor não sabe o fuso de cada pessoa; Brasília é o melhor palpite para um produto em português (sem horário de verão desde 2019). Muda `data_utc` no Rust, na implementação.
11. **Um título por aviso e um rótulo em mono** («Confirmação de e-mail», «Aviso de segurança»), como os dados curtos do site. «Não foi você?» vem com a borda laranja, porque é a parte que pede ação.

## O que o dono precisa fazer

- **Na Brevo, desligar o rastreio de abertura e o de cliques dos e-mails transacionais.** Com eles ligados, a Brevo injeta um pixel invisível e troca cada link por um link dela, inclusive o de confirmação, e todo o cuidado deste protótipo se perde. Depois de desligar, conferir no primeiro e-mail real: o código-fonte não pode ter imagem além da Chama nem link fora de `seele.sh` (as regras de `conferir.mjs` dizem o que procurar).
- **A Chama** sai do próprio serviço de contas: `GET https://contas.seele.sh/email/chama@2x.png` (o PNG vai embutido no binário do `seele-contas`). Nada a publicar no site. Antes da implantação, quem abrir os HTML direto vê o `alt` no lugar da imagem; as capturas usam o arquivo local.
- **Garantir que `contact@seele.sh` recebe** (é o endereço de resposta).
- **Aprovar** textos e visual. Depois disso vem a implementação no seele-contas.

## Para a implementação (depois da aprovação)

- `Mensagem` ganha o corpo HTML; `smtp.rs` monta `multipart/alternative` (texto primeiro, HTML depois), com `Reply-To` e `Auto-Submitted`. O modo «registrar» pode continuar só com o texto.
- **Escapar o nome do aparelho no HTML.** Ele é escrito por quem entra (até 64 caracteres, sem caracteres de controle) e pode trazer `<`, `>`, `&`, aspas. A conferência tem um caso hostil que precisa sair escapado. O link de confirmação também passa pelo escape (no `href` e no texto).
- Os modelos com marcadores estão em `modelos/`. As chaves `{}` do CSS colidem com `format!`: melhor guardar o HTML com `include_str!` e trocar os marcadores com `replace`, escapando cada valor.
- Teste do Rust: comparar a saída com `modelos/` (ou com `html/` usando os dados de mostra).

## Checklist manual dos clientes

Sem envio (por ordem), nada foi visto em leitor de e-mail real. O que segue é o que o HTML faz para cada um e o que conferir no primeiro envio de teste.

| Leitor | Risco conhecido | Como o e-mail lida | Conferir no envio de teste |
|---|---|---|---|
| Gmail web | Remove `<style>` em alguns casos, ignora `<body>` | Todo o visual crítico está inline; fundo na tabela de fora | Grafite até as bordas, botão laranja |
| Gmail iOS, escuro | Inverte todas as cores | Desenho legível invertido (captura `inversao`) | Texto e botão legíveis |
| Gmail Android, escuro | Inverte só as partes claras | O e-mail não tem fundo claro: fica como está | — |
| Apple Mail e iOS Mail | Escurece e-mails claros sem `color-scheme` | Declara `light dark`; cores iguais nos dois modos | Nada muda entre claro e escuro (captura `webkit`) |
| Outlook Windows (Word) | Sem `border-radius`, sem `max-width`, sem padding em `<a>`; DPI 120 | Tabela fantasma de 600 px, botão VML, `PixelsPerInch` 96, Segoe UI | Botão com cantos, coluna de 600 px |
| Outlook Windows, escuro | Clareia ou escurece cores por conta própria | Fundos já escuros; texto claro | Contraste do texto auxiliar |
| Outlook.com e app novo | Reescreve cores no escuro (`data-ogsc`) | Reafirma as cores com `[data-ogsc]`/`[data-ogsb]` | Laranja do rótulo e do «Não foi você?» |
| Yahoo, AOL | Suporte parcial a `<style>` | Inline em tudo; `<style>` só refina | Celular sem rolagem lateral |
| Qualquer um, imagens bloqueadas | Chama não aparece | Nome SEELE em texto logo abaixo; `alt` estilizado | Captura `sem-imagens` |
| Leitor de tela | Tabelas lidas como dados | `role="presentation"` em todas, `role="article"`, `lang="pt-BR"` | Leitura na ordem: marca, rótulo, título, texto |
| Detecção automática (iOS, Gmail) | Datas e endereços viram links azuis | `format-detection` e regra para `x-apple-data-detectors` | A data não vira link |

Tamanho de cada HTML: 9 a 11 KB, longe do corte do Gmail (102 KB).
