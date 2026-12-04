// Gera os 6 e-mails da conta SEELE (HTML + texto puro + .eml de exemplo) a partir
// de um só conjunto de dados. É a fonte da verdade do protótipo: a implementação
// no seele-contas deve reproduzir o que sai daqui.
//
//   node prototipos-email/ferramentas/gerar.mjs            exemplos com dados de mostra
//   node prototipos-email/ferramentas/gerar.mjs --modelo   modelos com {{marcadores}}
//
// Nada aqui manda e-mail. Os .eml são só arquivos, para conferir o MIME.

import { writeFileSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const RAIZ = join(dirname(fileURLToPath(import.meta.url)), '..')
const MODELO = process.argv.includes('--modelo')

// ---------- Marca (DESIGN.md, Frequência) ----------
const C = {
  fundo: '#17181E', // grafite pedido para o e-mail
  cartao: '#20212B', // --surface
  tinta: '#F3F1FF', // --ink
  apagado: '#B6B4C6', // --muted
  acento: '#F47732', // --accent
  sobreAcento: '#21160F', // --on-accent
  linha: '#41414F', // --line
  chama: '#E0560F',
}
const FONTE = "'Inter',-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif"
const FONTE_TITULO = "'Inter Tight','Inter',-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif"
const FONTE_MONO = "'JetBrains Mono',ui-monospace,'SF Mono',Menlo,Consolas,'Liberation Mono',monospace"

export const IMAGEM_CHAMA = 'https://contas.seele.sh/email/chama@2x.png'
export const REMETENTE = 'SEELE <contas@seele.sh>'
export const RESPONDER_PARA = 'contact@seele.sh'

// ---------- Dados de mostra (ou marcadores) ----------
const D = MODELO
  ? {
      link: '{{link}}',
      aparelho: '{{aparelho}}',
      quando: '{{quando}}',
      servidor: '{{servidor}}',
    }
  : {
      link: 'https://contas.seele.sh/confirmar?token=Qm9hLW5vaXRlLWVzdGUtZS1zby11bS1leGVtcGxvLTE',
      aparelho: 'iPhone de Marina',
      quando: '3 de dezembro de 2026, às 14:32 (horário de Brasília)',
      servidor: '040G2-08104-0G208-1040A',
    }

// ---------- Os 6 e-mails ----------
// Blocos: p, botao, copiar, dados, foi, naoFoi, nota.
const MOTIVO_CONTA = 'Você recebeu este e-mail porque este endereço está ligado a uma conta SEELE.'
const MOTIVO_CRIACAO = 'Você recebeu este e-mail porque este endereço foi usado para criar uma conta SEELE.'

export const EMAILS = [
  {
    id: '1-confirmar',
    funcao: 'textos::confirmar(para, link)',
    assunto: 'Confirme seu e-mail para ativar a conta SEELE',
    preCabecalho: 'Falta só um passo. O link vale por 48 horas.',
    rotulo: 'Confirmação de e-mail',
    titulo: 'Confirme seu e-mail',
    blocos: [
      { p: 'Oi! Uma conta SEELE acabou de ser criada com este endereço, provavelmente por você.' },
      { p: 'Para ativar a conta, abra o link abaixo e confirme na página que abrir.' },
      { botao: { texto: 'Confirmar meu e-mail', href: D.link } },
      { copiar: { antes: 'Se o botão não abrir, copie este link no navegador:', href: D.link } },
      { nota: 'O link vale por 48 horas.' },
      { naoFoi: 'Pode ignorar este e-mail. Sem a confirmação, ninguém entra numa conta com este endereço.' },
    ],
    motivo: MOTIVO_CRIACAO,
  },
  {
    id: '2-ja-tem-conta',
    funcao: 'textos::email_ja_tem_conta(para)',
    assunto: 'Alguém tentou criar uma conta SEELE com seu e-mail',
    preCabecalho: 'Sua conta continua como estava: nada mudou.',
    rotulo: 'Aviso de segurança',
    titulo: 'Este e-mail já tem uma conta',
    blocos: [
      { p: 'Alguém tentou criar uma conta SEELE com este endereço, mas ele já tem uma conta. Nada mudou na sua conta.' },
      { foi: 'Entre com a sua senha no app. Se esqueceu, use <b>Esqueci a senha</b> e troque-a com as suas 24 palavras de recuperação.' },
      { naoFoi: 'Não precisa fazer nada. Só o seu e-mail não basta para entrar na sua conta.' },
    ],
    motivo: MOTIVO_CRIACAO,
  },
  {
    id: '3-entrada-nova',
    funcao: 'textos::entrada_nova(para, aparelho, quando)',
    assunto: 'Nova entrada na sua conta SEELE',
    preCabecalho: `${D.aparelho} entrou na sua conta. Se foi você, está tudo certo.`,
    rotulo: 'Aviso de segurança',
    titulo: 'Sua conta foi aberta num aparelho',
    blocos: [
      { p: 'Alguém acabou de entrar na sua conta SEELE:' },
      { dados: [['Aparelho', D.aparelho], ['Quando', D.quando]] },
      { foi: 'Está tudo certo, não precisa fazer nada.' },
      { naoFoi: 'Troque a senha agora no app. Se não conseguir entrar, troque-a com as suas 24 palavras de recuperação. Ao trocar a senha, todos os outros aparelhos saem da conta. Depois, confira a lista de aparelhos em <b>Configurações › Conta</b>.' },
    ],
    motivo: MOTIVO_CONTA,
  },
  {
    id: '4-senha-trocada',
    funcao: 'textos::senha_trocada(para, quando)',
    assunto: 'A senha da sua conta SEELE mudou',
    preCabecalho: 'Os outros aparelhos saíram da conta. Se foi você, está tudo certo.',
    rotulo: 'Aviso de segurança',
    titulo: 'Sua senha mudou',
    blocos: [
      { p: 'A senha da sua conta SEELE foi trocada em:' },
      { dados: [['Quando', D.quando]] },
      { p: 'Os outros aparelhos que estavam na conta saíram e vão pedir a senha nova.' },
      { foi: 'Está tudo certo, não precisa fazer nada.' },
      { naoFoi: 'Quem trocou a senha tem as suas 24 palavras de recuperação ou usou um aparelho seu. Troque a senha de novo com as 24 palavras e, se puder, crie uma identidade nova no app: quem tem as palavras consegue se passar por você.' },
    ],
    motivo: MOTIVO_CONTA,
  },
  {
    id: '5-conta-apagada',
    funcao: 'textos::conta_apagada(para, quando)',
    assunto: 'Sua conta SEELE foi apagada',
    preCabecalho: 'Sua identidade continua nos seus aparelhos e nas suas 24 palavras.',
    rotulo: 'Aviso de segurança',
    titulo: 'Sua conta foi apagada',
    blocos: [
      { p: 'A sua conta SEELE foi apagada em:' },
      { dados: [['Quando', D.quando]] },
      { p: 'O servidor de contas apagou na hora o seu e-mail e tudo o que guardava da conta. As cópias de segurança, que são cifradas, somem em até 30 dias. Este é o último e-mail que vamos mandar para este endereço.' },
      { p: 'A sua identidade continua nos seus aparelhos e nas suas 24 palavras de recuperação. Você pode criar uma conta nova quando quiser.' },
      { foi: 'Não precisa fazer nada.' },
      { naoFoi: 'Quem apagou a conta tem as suas 24 palavras de recuperação ou usou um aparelho seu. Crie uma identidade nova no app: quem tem as palavras consegue se passar por você.' },
    ],
    motivo: MOTIVO_CONTA,
  },
  {
    // Desenho de hospedagem, nomes e Premium (03/12/2026), pedaço C: a frota
    // põe para dormir um servidor que ninguém banca, e o serviço de contas
    // avisa o titular com a data em que ele vira apagado (+ carencia_dias).
    id: '6-servidor-dormindo',
    funcao: 'textos::servidor_dormindo(para, servidor, quando)',
    assunto: 'Seu servidor no SEELE está dormindo',
    preCabecalho: 'Ninguém está bancando o servidor. Nada se perdeu, e há prazo para acordá-lo.',
    rotulo: 'Aviso do servidor',
    titulo: 'Seu servidor está dormindo',
    blocos: [
      { p: 'O seu servidor na VPS do SEELE dormiu porque ninguém está bancando ele: nem uma assinatura Premium, nem contribuições dos membros.' },
      { dados: [['Servidor', D.servidor], ['Apagado em', D.quando]] },
      { p: 'Até essa data, nada se perde. Para acordá-lo, basta voltar a bancá-lo. O grupo também pode baixar a cópia cifrada e hospedar o servidor no computador de um membro: como o servidor é cego, nada do que está nele se perde na mudança.' },
      { p: 'Depois dessa data, o servidor e a cópia cifrada são apagados da VPS do SEELE.' },
    ],
    motivo: MOTIVO_CONTA,
  },
]

// ---------- HTML ----------
// Escapa o que vem de fora (o nome do aparelho é escrito por quem entra, até 64
// caracteres: pode ser hostil). Os textos fixos acima usam <b> de propósito.
export function esc(s) {
  return String(s)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}

const P = `margin:0 0 16px 0;font-family:${FONTE};font-size:16px;line-height:26px;color:${C.tinta};`

function blocoHtml(b) {
  if (b.p) return `<p class="tinta" style="${P}">${b.p}</p>`
  if (b.nota) return `<p class="apagado" style="${P}color:${C.apagado};font-size:14px;line-height:22px;">${b.nota}</p>`
  if (b.botao) return botao(b.botao)
  if (b.copiar) return copiar(b.copiar)
  if (b.dados) return dados(b.dados)
  if (b.foi) return caso('Foi você?', b.foi, false)
  if (b.naoFoi) return caso('Não foi você?', b.naoFoi, true)
  throw new Error('bloco desconhecido: ' + JSON.stringify(b))
}

// Botão à prova de Outlook: VML para o Word do Outlook no Windows; tabela com
// fundo + link com borda grossa da mesma cor para os demais (a área toda clica).
function botao({ texto, href }) {
  const h = esc(href)
  return `<table role="presentation" class="botao" border="0" cellpadding="0" cellspacing="0" style="margin:8px 0 24px 0;">
<tr><td align="left">
<!--[if mso]>
<v:roundrect xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w="urn:schemas-microsoft-com:office:word" href="${h}" style="height:52px;v-text-anchor:middle;width:280px;" arcsize="24%" stroke="f" fillcolor="${C.acento}">
<w:anchorlock/>
<center style="color:${C.sobreAcento};font-family:'Segoe UI',Arial,sans-serif;font-size:17px;font-weight:bold;">${texto}</center>
</v:roundrect>
<![endif]-->
<!--[if !mso]><!-->
<a href="${h}" target="_blank" rel="noopener" class="botao-a" style="display:inline-block;background:${C.acento};background-color:${C.acento};border:14px solid ${C.acento};border-left-width:28px;border-right-width:28px;border-radius:12px;color:${C.sobreAcento};font-family:${FONTE};font-size:17px;line-height:24px;font-weight:700;text-decoration:none;mso-hide:all;">${texto}</a>
<!--<![endif]-->
</td></tr>
</table>`
}

function copiar({ antes, href }) {
  const h = esc(href)
  return `<p class="apagado" style="${P}color:${C.apagado};font-size:14px;line-height:22px;margin-bottom:8px;">${antes}</p>
<table role="presentation" width="100%" border="0" cellpadding="0" cellspacing="0" style="margin:0 0 16px 0;border-collapse:separate;">
<tr><td class="fundo" style="background:${C.fundo};background-color:${C.fundo};border:1px solid ${C.linha};border-radius:8px;padding:12px 14px;font-family:${FONTE_MONO};font-size:13px;line-height:20px;word-break:break-all;">
<a href="${h}" target="_blank" rel="noopener" class="acento" style="color:${C.acento};text-decoration:underline;word-break:break-all;">${h}</a>
</td></tr>
</table>`
}

function dados(linhas) {
  const tr = linhas
    .map(
      ([rotulo, valor], i) => `<tr><td class="fundo" style="background:${C.fundo};background-color:${C.fundo};padding:${i ? '4px' : '14px'} 16px ${i === linhas.length - 1 ? '14px' : '4px'} 16px;">
<span class="apagado" style="display:block;font-family:${FONTE_MONO};font-size:12px;line-height:18px;color:${C.apagado};">${esc(rotulo)}</span>
<span class="tinta" style="display:block;font-family:${FONTE};font-size:16px;line-height:24px;font-weight:600;color:${C.tinta};word-break:break-word;">${esc(valor)}</span>
</td></tr>`,
    )
    .join('\n')
  return `<table role="presentation" width="100%" border="0" cellpadding="0" cellspacing="0" style="margin:0 0 20px 0;border:1px solid ${C.linha};border-radius:8px;border-collapse:separate;overflow:hidden;">
${tr}
</table>`
}

function caso(pergunta, texto, destaque) {
  const borda = destaque ? C.acento : C.linha
  return `<table role="presentation" width="100%" border="0" cellpadding="0" cellspacing="0" style="margin:0 0 12px 0;">
<tr><td style="border-left:3px solid ${borda};padding:2px 0 2px 16px;">
<p class="tinta" style="${P}margin:0;"><b style="font-weight:700;color:${destaque ? C.acento : C.tinta};" class="${destaque ? 'acento' : 'tinta'}">${pergunta}</b> ${texto}</p>
</td></tr>
</table>`
}

const preEnchimento = '&#847;&zwnj;&nbsp;'.repeat(60)

export function html(e) {
  const corpo = e.blocos.map(blocoHtml).join('\n')
  return `<!DOCTYPE html>
<html lang="pt-BR" dir="ltr" xmlns="http://www.w3.org/1999/xhtml" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="X-UA-Compatible" content="IE=edge">
<meta name="x-apple-disable-message-reformatting">
<meta name="format-detection" content="telephone=no, date=no, address=no, email=no, url=no">
<meta name="color-scheme" content="light dark">
<meta name="supported-color-schemes" content="light dark">
<title>${esc(e.assunto)}</title>
<!--[if mso]>
<noscript><xml><o:OfficeDocumentSettings><o:AllowPNG/><o:PixelsPerInch>96</o:PixelsPerInch></o:OfficeDocumentSettings></xml></noscript>
<style>body,table,td,p,a,span,b{font-family:'Segoe UI',Arial,sans-serif !important;}</style>
<![endif]-->
<style>
:root{color-scheme:light dark;supported-color-schemes:light dark;}
html,body{margin:0 !important;padding:0 !important;width:100% !important;}
body{-webkit-text-size-adjust:100%;-ms-text-size-adjust:100%;}
table,td{border-collapse:collapse;mso-table-lspace:0pt;mso-table-rspace:0pt;}
img{border:0;outline:none;text-decoration:none;-ms-interpolation-mode:bicubic;}
a[x-apple-data-detectors]{color:inherit !important;text-decoration:none !important;font-size:inherit !important;font-family:inherit !important;font-weight:inherit !important;line-height:inherit !important;}
u + #corpo .tinta a, #MessageViewBody .tinta a{color:inherit !important;text-decoration:none !important;}
/* O design é o mesmo nos dois modos: grafite. Os blocos abaixo só reafirmam as
   cores para os leitores que reescrevem cores no escuro (Apple Mail, Outlook.com). */
@media (prefers-color-scheme: dark){
  .fundo{background-color:${C.fundo} !important;}
  .cartao{background-color:${C.cartao} !important;}
  .tinta{color:${C.tinta} !important;}
  .apagado{color:${C.apagado} !important;}
  .acento{color:${C.acento} !important;}
  .botao-a{background-color:${C.acento} !important;border-color:${C.acento} !important;color:${C.sobreAcento} !important;}
}
[data-ogsb] .fundo{background-color:${C.fundo} !important;}
[data-ogsb] .cartao{background-color:${C.cartao} !important;}
[data-ogsc] .tinta{color:${C.tinta} !important;}
[data-ogsc] .apagado{color:${C.apagado} !important;}
[data-ogsc] .acento{color:${C.acento} !important;}
[data-ogsb] .botao-a{background-color:${C.acento} !important;border-color:${C.acento} !important;}
[data-ogsc] .botao-a{color:${C.sobreAcento} !important;}
@media only screen and (max-width:620px){
  .moldura{padding:24px 12px 32px 12px !important;}
  .cartao{padding:28px 20px 20px 20px !important;}
  .titulo{font-size:24px !important;line-height:30px !important;}
  .botao{width:100% !important;}
  .botao-a{display:block !important;text-align:center !important;}
}
</style>
</head>
<body id="corpo" class="fundo" style="margin:0;padding:0;width:100%;background:${C.fundo};background-color:${C.fundo};">
<div role="article" aria-roledescription="email" aria-label="${esc(e.assunto)}" lang="pt-BR" dir="ltr" style="font-size:16px;">
<div style="display:none;font-size:1px;line-height:1px;max-height:0;max-width:0;opacity:0;overflow:hidden;mso-hide:all;color:${C.fundo};">${esc(e.preCabecalho)}${preEnchimento}</div>
<table role="presentation" class="fundo" width="100%" border="0" cellpadding="0" cellspacing="0" bgcolor="${C.fundo}" style="width:100%;background:${C.fundo};background-color:${C.fundo};">
<tr><td align="center" class="moldura" style="padding:40px 16px 48px 16px;">
<!--[if mso]><table role="presentation" width="600" border="0" cellpadding="0" cellspacing="0" align="center"><tr><td><![endif]-->
<table role="presentation" width="100%" border="0" cellpadding="0" cellspacing="0" style="max-width:600px;margin:0 auto;border-collapse:separate;">

<!-- A Chama no topo, com o nome em texto: sem imagem, o nome continua lá. -->
<tr><td align="center" style="padding:0 0 24px 0;">
<img src="${IMAGEM_CHAMA}" width="64" height="64" alt="Chama do SEELE" style="display:block;width:64px;height:64px;margin:0 auto;border:0;color:${C.acento};font-family:${FONTE};font-size:12px;line-height:16px;font-weight:700;text-align:center;">
<p class="tinta" style="margin:12px 0 0 0;font-family:${FONTE_TITULO};font-size:20px;line-height:24px;letter-spacing:1px;color:${C.tinta};"><span style="font-weight:800;">SEE</span><span style="font-weight:500;">LE</span></p>
</td></tr>

<tr><td class="cartao" bgcolor="${C.cartao}" style="background:${C.cartao};background-color:${C.cartao};border:1px solid ${C.linha};border-radius:12px;padding:36px 36px 24px 36px;">
<p class="acento" style="margin:0 0 8px 0;font-family:${FONTE_MONO};font-size:12px;line-height:18px;letter-spacing:0.5px;color:${C.acento};">${esc(e.rotulo)}</p>
<h1 class="tinta titulo" style="margin:0 0 20px 0;font-family:${FONTE_TITULO};font-size:28px;line-height:34px;font-weight:700;letter-spacing:-0.3px;color:${C.tinta};">${esc(e.titulo)}</h1>
${corpo}
</td></tr>

<tr><td style="padding:24px 8px 0 8px;">
<p class="apagado" style="margin:0 0 8px 0;font-family:${FONTE};font-size:13px;line-height:20px;color:${C.apagado};">${esc(e.motivo)} É um aviso da sua conta, por isso não tem opção de descadastro.</p>
<p class="apagado" style="margin:0 0 8px 0;font-family:${FONTE};font-size:13px;line-height:20px;color:${C.apagado};">Dúvidas? Responda a este e-mail.</p>
<p class="apagado" style="margin:0;font-family:${FONTE};font-size:13px;line-height:20px;color:${C.apagado};"><span style="font-weight:700;">SEELE</span> · <a href="https://seele.sh" target="_blank" rel="noopener" class="apagado" style="color:${C.apagado};text-decoration:underline;">seele.sh</a></p>
</td></tr>

</table>
<!--[if mso]></td></tr></table><![endif]-->
</td></tr>
</table>
</div>
</body>
</html>
`
}

// ---------- Texto puro (a parte text/plain do multipart/alternative) ----------
const semTags = s =>
  s.replace(/<b>(.*?)<\/b>/g, '«$1»').replace(/<[^>]+>/g, '').replaceAll('&amp;', '&')

export function texto(e) {
  const partes = [`${e.titulo}`, '']
  for (const b of e.blocos) {
    if (b.p) partes.push(semTags(b.p), '')
    else if (b.nota) partes.push(semTags(b.nota), '')
    else if (b.botao) partes.push(`${b.botao.texto}:`, b.botao.href, '')
    else if (b.copiar) {
      /* o link já saiu com o botão */
    } else if (b.dados) {
      if (b.dados.length === 1) partes.push(b.dados[0][1])
      else for (const [r, v] of b.dados) partes.push(`${r}: ${v}`)
      partes.push('')
    } else if (b.foi) partes.push(`Foi você? ${semTags(b.foi)}`, '')
    else if (b.naoFoi) partes.push(`Não foi você? ${semTags(b.naoFoi)}`, '')
  }
  partes.push(
    '--',
    `${e.motivo} É um aviso da sua conta, por isso não tem opção de descadastro.`,
    'Dúvidas? Responda a este e-mail.',
    'SEELE · https://seele.sh',
    '',
  )
  return partes.join('\n')
}

// ---------- .eml de exemplo (multipart/alternative), sem mandar nada ----------
const b64 = s => Buffer.from(s, 'utf8').toString('base64').replace(/.{76}/g, '$&\r\n')
export function eml(e, h, t) {
  const fronteira = `seele-${e.id}-0000000000000000`
  return [
    'Date: Thu, 03 Dec 2026 17:32:00 +0000',
    `From: ${REMETENTE}`,
    'To: voce@exemplo.com.br',
    `Reply-To: ${RESPONDER_PARA}`,
    `Subject: =?UTF-8?B?${Buffer.from(e.assunto).toString('base64')}?=`,
    'Message-ID: <0000000000000000000000000000000@seele.sh>',
    'Auto-Submitted: auto-generated',
    'MIME-Version: 1.0',
    `Content-Type: multipart/alternative; boundary="${fronteira}"`,
    '',
    `--${fronteira}`,
    'Content-Type: text/plain; charset=utf-8',
    'Content-Transfer-Encoding: base64',
    '',
    b64(t.replaceAll('\n', '\r\n')),
    `--${fronteira}`,
    'Content-Type: text/html; charset=utf-8',
    'Content-Transfer-Encoding: base64',
    '',
    b64(h.replaceAll('\n', '\r\n')),
    `--${fronteira}--`,
    '',
  ].join('\r\n')
}

// ---------- Escrever ----------
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const pasta = MODELO ? join(RAIZ, 'modelos') : RAIZ
  for (const sub of ['html', 'texto', ...(MODELO ? [] : ['eml'])]) mkdirSync(join(pasta, sub), { recursive: true })
  const resumo = []
  for (const e of EMAILS) {
    const h = html(e)
    const t = texto(e)
    writeFileSync(join(pasta, 'html', `${e.id}.html`), h)
    writeFileSync(join(pasta, 'texto', `${e.id}.txt`), `Assunto: ${e.assunto}\n\n${t}`)
    if (!MODELO) writeFileSync(join(pasta, 'eml', `${e.id}.eml`), eml(e, h, t))
    resumo.push({ id: e.id, assunto: e.assunto, preCabecalho: e.preCabecalho, bytesHtml: Buffer.byteLength(h) })
  }
  if (!MODELO) writeFileSync(join(RAIZ, 'emails.json'), JSON.stringify(resumo, null, 2) + '\n')
  console.table(resumo)
}
