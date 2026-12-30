/**
 * Abre o app empacotado e confere que ele responde e que levou o client web.
 * Recebe o caminho do executável e o que passar a ele.
 */
import { spawn } from 'node:child_process'
import { mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'

const [exe, ...args] = process.argv.slice(2)
const port = '43210'
const app = spawn(exe, args, {
  stdio: 'inherit',
  env: {
    ...process.env,
    PORT: port,
    WATCHPILE_DB_PATH: join(
      mkdtempSync(join(tmpdir(), 'watchpile-smoke-')),
      'watchpile.db',
    ),
  },
})
let left = null
app.on('exit', (code, signal) => {
  left = `it left with ${code ?? signal}`
})
app.on('error', (error) => {
  left = `it did not start: ${error.message}`
})

const text = async (path) => {
  const answer = await fetch(`http://127.0.0.1:${port}${path}`)
  return `${answer.status} ${await answer.text()}`
}

try {
  let page
  for (let tries = 0; tries < 60 && !page && !left; tries++) {
    await wait(500)
    page = await text('/library').catch(() => undefined)
  }
  if (!page?.startsWith('200') || !page.includes('<div id="root">')) {
    throw new Error(left ?? `no web client: ${page?.slice(0, 200)}`)
  }
  // A janela abre depois do servidor, e é ela que quebra sem placa de vídeo.
  await wait(3000)
  if (left) throw new Error(left)
  console.log('the packaged app is up')
} finally {
  app.kill()
}
