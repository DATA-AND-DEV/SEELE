// Acha um Playwright já instalado na máquina (o protótipo não traz node_modules).
import { createRequire } from 'node:module'
const CANDIDATOS = [
  process.env.PLAYWRIGHT,
  '/Users/dev-alexandre/SEELE/SEELE-MOD-MESA/node_modules/playwright',
  '/Users/dev-alexandre/.npm/_npx/705bc6b22212b352/node_modules/playwright',
].filter(Boolean)
const require = createRequire(import.meta.url)
let pw
for (const c of CANDIDATOS) { try { pw = require(c); break } catch {} }
if (!pw) throw new Error('Playwright não encontrado: rode com PLAYWRIGHT=<caminho/node_modules/playwright>')
export const { chromium, webkit } = pw
