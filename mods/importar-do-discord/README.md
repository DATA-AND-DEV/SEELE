# Importar do Discord (`seele/importar-do-discord`)

O MOD que traz um servidor do Discord para um servidor SEELE: cargos, canais,
salas de voz e o histórico de mensagens, com os anexos (ADR 0077, API 9, poder
`importar`, só no app, só para o proprietário).

| arquivo | o que é |
| --- | --- |
| `mod.json` | o manifesto: `poderes: ["importar"]`, `origens` do Discord, `plataformas: ["app"]` |
| `cliente/importador.js` | o importador **puro**: recebe `buscar` e `seele` por injeção; testado em node |
| `cliente/main.js` | a página (o passo a passo do robô e o fluxo), com o `importador.js` embutido |
| `montar.cjs` | copia o `importador.js` para dentro do `main.js` (o motor avalia um script só) |
| `testes/` | `node --test`: importação inteira, retomada, idempotência, 429, relatório, o fluxo da página |

**Depois de mexer no `importador.js`**, rode `node mods/importar-do-discord/montar.cjs`;
o teste `fluxo.test.cjs` reprova se o `main.js` ficar com a cópia velha.

**Testes** (sem rede: usam o falso Discord de `ferramentas/falso-discord/`):

    node --test mods/importar-do-discord/testes/*.test.cjs ferramentas/falso-discord/*.test.cjs

**A chave do robô nunca passa por aqui.** O MOD pede a chave pela janela do
produto (`SeeleUI.importar.chave.pedir`), que a entrega direto ao Rust; os
pedidos ao Discord saem por `SeeleUI.importar.buscar` com o *nome* da chave, e
quem põe o cabeçalho é o app. Os testes conferem que o valor não aparece em
nada que o MOD monta, manda ou guarda.

**Publicar.** O indexador fixa `repo` + `commit` (ver `mods/README.md`); para ir
ao catálogo, este pacote vai para um repositório próprio, como os outros MODs.
