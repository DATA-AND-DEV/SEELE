// Conferência local dos e-mails (não há linter de e-mail instalado na máquina,
// e o protótipo não baixa nada). Regras de e-mail transacional enviável, mais
// as regras de privacidade do SEELE. Sai com código 1 se alguma falhar.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { EMAILS, html, esc } from './gerar.mjs'

const RAIZ = join(dirname(fileURLToPath(import.meta.url)), '..')
const linhas = []
let falhas = 0
const ok = (cond, msg) => { linhas.push(`${cond ? 'ok   ' : 'FALHA'} ${msg}`); if (!cond) falhas++ }

const DOMINIOS = new Set(['seele.sh', 'contas.seele.sh'])
const RASTREIO = /utm_|mc_eid|sendibt|sendinblue|brevo|r\.mail|click\.|track|\bopen\b\.|pixel|beacon/i

function luminancia(hex) {
  const c = hex.match(/[0-9a-f]{2}/gi).map(x => parseInt(x, 16) / 255).map(v => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
const contraste = (a, b) => { const [x, y] = [luminancia(a), luminancia(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }

for (const f of readdirSync(join(RAIZ, 'html')).filter(f => f.endsWith('.html')).sort()) {
  const id = f.replace('.html', '')
  const h = readFileSync(join(RAIZ, 'html', f), 'utf8')
  const t = readFileSync(join(RAIZ, 'texto', `${id}.txt`), 'utf8')
  const eml = readFileSync(join(RAIZ, 'eml', `${id}.eml`), 'utf8')
  linhas.push('', `## ${id}`)
  const bytes = Buffer.byteLength(h)
  ok(bytes < 102 * 1024, `tamanho ${bytes} bytes (< 102 KB, o Gmail corta acima)`)
  ok(!/<script|javascript:|\son[a-z]+\s*=/i.test(h), 'sem JavaScript')
  ok(!/<svg|\.svg/i.test(h), 'sem SVG')
  ok(!/@font-face|@import|<link\b/i.test(h), 'sem fonte web nem CSS externo')
  ok(!/<(form|iframe|video|audio|object|embed)\b/i.test(h), 'sem formulário, iframe ou mídia')
  ok(!/display\s*:\s*(flex|grid)|position\s*:\s*(absolute|fixed)/i.test(h), 'sem flex, grid ou posição absoluta')
  const imgs = [...h.matchAll(/<img\b[^>]*>/gi)].map(m => m[0])
  ok(imgs.length === 1, `uma imagem só (a Chama): ${imgs.length}`)
  for (const i of imgs) {
    const src = i.match(/src="([^"]+)"/)?.[1] ?? ''
    ok(src === 'https://contas.seele.sh/email/chama@2x.png', `imagem na URL fixa, sem parâmetro que identifique quem abriu: ${src}`)
    ok(/\balt="[^"]+"/.test(i), 'imagem com alt')
    ok(/width="64"/.test(i) && /height="64"/.test(i), 'imagem com largura e altura (64 px, arquivo 2x)')
  }
  const hrefs = [...h.matchAll(/href="([^"]+)"/g)].map(m => m[1].replaceAll('&amp;', '&'))
  for (const u of new Set(hrefs)) {
    const url = new URL(u)
    ok(url.protocol === 'https:' && DOMINIOS.has(url.hostname), `link só https e só seele.sh: ${u}`)
    ok(!RASTREIO.test(u), `link sem rastreio: ${u}`)
  }
  ok(/<body[^>]*>\s*<div role="article"[^>]*>\s*<div style="display:none;[^"]*mso-hide:all/.test(h), 'pré-cabeçalho escondido no começo do corpo')
  ok(/name="color-scheme" content="light dark"/.test(h) && /supported-color-schemes/.test(h), 'declara claro e escuro (color-scheme)')
  ok(/prefers-color-scheme: dark/.test(h) && /\[data-ogsc\]/.test(h), 'reafirma as cores no escuro (Apple Mail, Outlook.com)')
  ok(/<html lang="pt-BR"/.test(h) && /role="article"/.test(h), 'idioma e papel de artigo para leitor de tela')
  ok(/max-width:600px/.test(h) && /<table role="presentation" width="600"/.test(h), 'coluna de 600 px (e tabela fantasma para o Outlook)')
  ok(/max-width:620px/.test(h), 'ajuste para celular (375 px)')
  const tabelas = [...h.matchAll(/<table\b[^>]*>/gi)]
  ok(tabelas.every(m => /role="presentation"/.test(m[0])), `todas as ${tabelas.length} tabelas com role="presentation"`)
  const temBotao = /class="botao"/.test(h)
  if (temBotao) {
    ok(/<v:roundrect/.test(h) && /<!--\[if !mso\]><!-->/.test(h), 'botão à prova de Outlook (VML + link em tabela)')
    const link = h.match(/<v:roundrect[^>]*href="([^"]+)"/)[1].replaceAll('&amp;', '&')
    ok(hrefs.filter(x => x === link).length >= 3, 'link do botão igual ao do VML e ao link copiável')
    ok(/word-break:break-all/.test(h), 'link copiável quebra no celular')
    ok(t.includes(link), 'texto puro tem o mesmo link')
  }
  const e = EMAILS.find(x => x.id === id)
  ok(t.includes(e.titulo) && h.includes(esc(e.titulo)), 'título igual no HTML e no texto')
  ok(t.includes('Não foi você?') && h.includes('Não foi você?'), 'diz o que fazer se não foi a pessoa (HTML e texto)')
  ok(!/descadastr(ar|e)\b|unsubscribe/i.test(h.replace(/não tem opção de descadastro/g, '')), 'sem link de descadastro (aviso de segurança da conta)')
  ok(/Responda a este e-mail/.test(h) && /^Reply-To: contact@seele\.sh/m.test(eml), 'endereço de resposta definido (Reply-To)')
  ok(/^Content-Type: multipart\/alternative/m.test(eml) && /text\/plain/.test(eml) && /text\/html/.test(eml), '.eml multipart/alternative com texto e HTML')
  ok(/^Auto-Submitted: auto-generated/m.test(eml) && !/List-Unsubscribe/i.test(eml), 'Auto-Submitted, sem List-Unsubscribe')
}

// O nome do aparelho vem de quem entra: tem que sair escapado.
linhas.push('', '## escape do nome do aparelho')
const hostil = '<img src=x onerror=alert(1)>"&\''
const e3 = structuredClone(EMAILS.find(e => e.id === '3-entrada-nova'))
e3.blocos = e3.blocos.map(b => (b.dados ? { dados: [['Aparelho', hostil], ['Quando', 'agora']] } : b))
const h3 = html(e3)
ok(!h3.includes('<img src=x') && h3.includes('&lt;img src=x onerror=alert(1)&gt;&quot;&amp;&#39;'), 'nome hostil sai escapado')

linhas.push('', '## contraste (WCAG, texto comum 4,5:1)')
for (const [nome, a, b, min] of [
  ['tinta / cartão', '#F3F1FF', '#20212B', 4.5],
  ['texto auxiliar / cartão', '#B6B4C6', '#20212B', 4.5],
  ['texto auxiliar / fundo', '#B6B4C6', '#17181E', 4.5],
  ['laranja / cartão (rótulo, "Não foi você?")', '#F47732', '#20212B', 4.5],
  ['laranja / fundo (link copiável)', '#F47732', '#17181E', 4.5],
  ['texto do botão / laranja', '#21160F', '#F47732', 4.5],
  ['contorno do cartão / fundo (decorativo)', '#41414F', '#17181E', 1.0],
]) {
  const r = contraste(a, b)
  ok(r >= min, `${nome}: ${r.toFixed(2).replace('.', ',')}:1`)
}

const relatorio = `# Conferência automática\n\nGerada por \`node prototipos-email/ferramentas/conferir.mjs\`. ${falhas ? `**${falhas} falha(s).**` : 'Tudo passou.'}\n\n\`\`\`\n${linhas.join('\n').trim()}\n\`\`\`\n`
writeFileSync(join(RAIZ, 'CONFERENCIA.md'), relatorio)
console.log(linhas.join('\n'))
console.log(falhas ? `\n${falhas} falha(s)` : '\ntudo passou')
process.exit(falhas ? 1 : 0)
