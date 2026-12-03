// Gera imagens/chama@2x.png (128 x 128, fundo transparente) a partir do SVG mestre
// da marca (imagens/fonte/chama.svg, cópia de site public/marca/icone-app/chama.svg).
// No e-mail ela aparece em 64 x 64: 2x para telas de alta densidade.
import { readFileSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from './pw.mjs'
const RAIZ = join(dirname(fileURLToPath(import.meta.url)), '..')
const svg = readFileSync(join(RAIZ, 'imagens/fonte/chama.svg'), 'utf8')
const b = await chromium.launch()
const p = await b.newPage({ viewport: { width: 128, height: 128 }, deviceScaleFactor: 1 })
await p.setContent(`<html><body style="margin:0;background:transparent">${svg.replace('<svg ', '<svg width="128" height="128" ')}</body></html>`)
await p.locator('svg').screenshot({ path: join(RAIZ, 'imagens/chama@2x.png'), omitBackground: true })
await b.close()
console.log('imagens/chama@2x.png')
