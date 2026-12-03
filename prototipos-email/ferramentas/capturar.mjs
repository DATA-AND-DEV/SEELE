// Capturas de cada e-mail em Chromium e WebKit, coluna de 600 px (janela de 700)
// e celular de 375 px, nos modos: claro, escuro, pior caso (inversão total de
// cores, como o Gmail no iPhone faz no escuro, simulada com filtro) e imagens
// bloqueadas. A imagem da Chama é servida do arquivo local no lugar da URL de
// produção, que ainda não existe.
import { readFileSync, readdirSync, mkdirSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { chromium, webkit } from './pw.mjs'

const RAIZ = join(dirname(fileURLToPath(import.meta.url)), '..')
const SAIDA = join(RAIZ, 'capturas')
mkdirSync(SAIDA, { recursive: true })
const PNG = readFileSync(join(RAIZ, 'imagens/chama@2x.png'))
const emails = readdirSync(join(RAIZ, 'html')).filter(f => f.endsWith('.html')).sort()
const LARGURAS = { 600: 700, 375: 375 }
const MODOS = ['claro', 'escuro', 'inversao', 'sem-imagens']
// Aproximação da inversão total: inverte tudo e gira o matiz de volta; imagens
// voltam ao original (o Gmail não inverte imagens).
const INVERTER = `html{filter:invert(1) hue-rotate(180deg);background:#17181E;min-height:100vh}img{filter:invert(1) hue-rotate(180deg)}`

const so = process.argv[2] // filtro opcional por nome
let n = 0
for (const [nome, tipo] of [['chromium', chromium], ['webkit', webkit]]) {
  const navegador = await tipo.launch()
  for (const [largura, janela] of Object.entries(LARGURAS)) {
    for (const modo of MODOS) {
      const ctx = await navegador.newContext({
        viewport: { width: janela, height: 800 },
        deviceScaleFactor: 1,
        colorScheme: modo === 'claro' || modo === 'sem-imagens' ? 'light' : 'dark',
        isMobile: largura === '375' && nome === 'chromium',
        hasTouch: largura === '375',
      })
      await ctx.route('https://contas.seele.sh/email/chama@2x.png', r =>
        modo === 'sem-imagens' ? r.abort() : r.fulfill({ status: 200, contentType: 'image/png', body: PNG }),
      )
      const pagina = await ctx.newPage()
      for (const f of emails) {
        if (so && !f.includes(so)) continue
        await pagina.goto(pathToFileURL(join(RAIZ, 'html', f)).href)
        if (modo === 'inversao') await pagina.addStyleTag({ content: INVERTER })
        await pagina.waitForTimeout(80)
        const arquivo = `${f.replace('.html', '')}--${nome}-${largura}-${modo}.png`
        await pagina.screenshot({ path: join(SAIDA, arquivo), fullPage: true })
        n++
      }
      await ctx.close()
    }
  }
  await navegador.close()
}
console.log(`${n} capturas em capturas/`)
