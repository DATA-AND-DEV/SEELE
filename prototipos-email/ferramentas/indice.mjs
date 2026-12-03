// Gera index.html: os 5 e-mails lado a lado, com escolha de motor, tela e modo,
// a partir das capturas; e o texto puro de cada um embaixo.
import { readFileSync, writeFileSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { EMAILS, esc, REMETENTE, RESPONDER_PARA, IMAGEM_CHAMA } from './gerar.mjs'
const RAIZ = join(dirname(fileURLToPath(import.meta.url)), '..')

const colunas = EMAILS.map(e => {
  const txt = readFileSync(join(RAIZ, 'texto', `${e.id}.txt`), 'utf8')
  return `<article class="email">
  <header class="caixa">
    <p class="de">${esc(REMETENTE)}</p>
    <p class="assunto">${esc(e.assunto)}</p>
    <p class="pre">${esc(e.preCabecalho)}</p>
  </header>
  <a class="quadro" href="html/${e.id}.html" title="Abrir o HTML"><img data-id="${e.id}" alt="Captura: ${esc(e.assunto)}" loading="lazy"></a>
  <p class="arquivos"><a href="html/${e.id}.html">HTML</a> · <a href="texto/${e.id}.txt">texto</a> · <a href="eml/${e.id}.eml">.eml</a> · <code>${esc(e.funcao)}</code></p>
  <details><summary>Versão em texto puro</summary><pre>${esc(txt)}</pre></details>
</article>`
}).join('\n')

const pagina = `<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>SEELE · protótipo dos e-mails da conta</title>
<style>
:root{color-scheme:dark;--bg:#14151B;--surface:#20212B;--ink:#F3F1FF;--muted:#B6B4C6;--accent:#F47732;--on-accent:#21160F;--line:#41414F;--focus:#FFA070}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.55 Inter,system-ui,-apple-system,"Segoe UI",sans-serif}
main{padding:32px clamp(20px,4vw,72px) 64px}
h1{font:700 clamp(26px,3vw,36px)/1.15 "Inter Tight",Inter,system-ui,sans-serif;margin:0 0 8px}
.marca{display:flex;align-items:center;gap:12px;margin-bottom:24px;font:670 20px "Inter Tight",Inter,sans-serif;letter-spacing:.5px}
.marca b{font-weight:780}.marca span{font-weight:510}
.sub{color:var(--muted);max-width:72ch;margin:0 0 24px}
.controles{display:flex;flex-wrap:wrap;gap:16px 32px;margin:0 0 28px;padding:16px 20px;background:var(--surface);border:1px solid var(--line);border-radius:12px;position:sticky;top:12px;z-index:1}
fieldset{border:0;margin:0;padding:0;display:flex;gap:6px;align-items:center;flex-wrap:wrap}
legend{float:left;margin-right:8px;font:12px "JetBrains Mono",ui-monospace,monospace;color:var(--muted)}
label{cursor:pointer}
input{position:absolute;opacity:0}
label span{display:inline-block;padding:6px 12px;border:1px solid #868396;border-radius:999px;font-size:14px;transition:background 160ms,border-color 160ms}
input:checked+span{background:var(--accent);border-color:var(--accent);color:var(--on-accent);font-weight:600}
input:focus-visible+span{outline:3px solid var(--focus);outline-offset:3px}
.grade{display:grid;gap:24px;grid-template-columns:repeat(5,minmax(0,1fr));align-items:start}
.grade.celular{grid-template-columns:repeat(5,minmax(0,375px))}
@media (max-width:1500px){.grade:not(.celular){grid-template-columns:repeat(auto-fill,minmax(420px,1fr))}}
@media (max-width:1100px){.grade.celular{grid-template-columns:repeat(auto-fill,minmax(300px,1fr))}}
.caixa{background:var(--surface);border:1px solid var(--line);border-radius:12px 12px 0 0;padding:12px 14px;border-bottom:0}
.caixa p{margin:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.de{font-size:13px;color:var(--muted)}.assunto{font-weight:650}.pre{font-size:14px;color:var(--muted)}
.quadro{display:block;border:1px solid var(--line);border-radius:0 0 12px 12px;overflow:hidden;background:#000}
.quadro img{display:block;width:100%;height:auto}
.arquivos{font-size:14px;color:var(--muted);margin:10px 0}
a{color:var(--accent)}a:focus-visible{outline:3px solid var(--focus);outline-offset:3px}
code,pre{font:13px/1.55 "JetBrains Mono",ui-monospace,monospace}
code{color:var(--muted)}
pre{white-space:pre-wrap;background:var(--surface);border:1px solid var(--line);border-radius:8px;padding:14px;margin:8px 0 0}
summary{cursor:pointer;color:var(--muted);font-size:14px}
.nota{margin-top:48px;max-width:80ch;color:var(--muted)}
.nota h2{color:var(--ink);font:700 22px/1.2 "Inter Tight",Inter,sans-serif}
</style>
</head>
<body>
<main>
<div class="marca"><img src="imagens/chama@2x.png" width="36" height="36" alt=""><div><b>SEE</b><span>LE</span></div></div>
<h1>Os 5 e-mails da conta SEELE</h1>
<p class="sub">Protótipo para aprovação. Cada quadro é a captura do HTML de verdade, o que vai ser mandado. Clique num quadro para abrir o HTML. Nenhum e-mail foi enviado.</p>
<form class="controles" aria-label="O que mostrar">
  <fieldset><legend>tela</legend>
    <label><input type="radio" name="tela" value="600" checked><span>Computador (600 px)</span></label>
    <label><input type="radio" name="tela" value="375"><span>Celular (375 px)</span></label>
  </fieldset>
  <fieldset><legend>modo</legend>
    <label><input type="radio" name="modo" value="claro" checked><span>Claro</span></label>
    <label><input type="radio" name="modo" value="escuro"><span>Escuro</span></label>
    <label><input type="radio" name="modo" value="inversao"><span>Pior caso: cores invertidas</span></label>
    <label><input type="radio" name="modo" value="sem-imagens"><span>Imagens bloqueadas</span></label>
  </fieldset>
  <fieldset><legend>motor</legend>
    <label><input type="radio" name="motor" value="chromium" checked><span>Chromium</span></label>
    <label><input type="radio" name="motor" value="webkit"><span>WebKit (Apple Mail)</span></label>
  </fieldset>
</form>
<section class="grade" id="grade">
${colunas}
</section>
<section class="nota">
<h2>Como ler os modos</h2>
<p><b>Claro e escuro:</b> o e-mail é grafite nos dois e declara <code>color-scheme: light dark</code>, então o Apple Mail e o iOS não mexem nas cores. <b>Pior caso:</b> o Gmail no iPhone, no modo escuro, inverte as cores de qualquer e-mail; a captura simula isso com um filtro de inversão (aproximação do algoritmo do Gmail). O texto continua legível e o botão continua laranja. <b>Imagens bloqueadas:</b> a Chama some e o nome SEELE, em texto, fica no lugar.</p>
<p>Remetente <code>${esc(REMETENTE)}</code>, resposta para <code>${esc(RESPONDER_PARA)}</code>, imagem em <code>${esc(IMAGEM_CHAMA)}</code> (arquivo pronto em <code>imagens/chama@2x.png</code>). Decisões e o que falta no <a href="LEIAME.md">LEIAME.md</a>; conferência em <a href="CONFERENCIA.md">CONFERENCIA.md</a>.</p>
</section>
</main>
<script>
const form = document.querySelector('.controles')
const grade = document.getElementById('grade')
function mostrar() {
  const d = new FormData(form)
  const tela = d.get('tela'), modo = d.get('modo'), motor = d.get('motor')
  grade.classList.toggle('celular', tela === '375')
  for (const img of grade.querySelectorAll('img[data-id]')) img.src = 'capturas/' + img.dataset.id + '--' + motor + '-' + tela + '-' + modo + '.png'
}
form.addEventListener('change', mostrar)
mostrar()
</script>
</body>
</html>
`
writeFileSync(join(RAIZ, 'index.html'), pagina)
console.log('index.html')
