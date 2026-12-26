import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll } from 'vitest'

/**
 * Um banco em disco por arquivo de teste, porque dois processos não dividem um
 * `:memory:`. Precisa estar no ambiente ANTES de o `db/client` ser carregado, e
 * é por isso que o `setup` de sempre entra por `import()`.
 */
const dir = mkdtempSync(join(tmpdir(), 'watchpile-rust-'))
process.env.WATCHPILE_DB_PATH = join(dir, 'watchpile.db')

await import('../setup.js')
const { db } = await import('../../src/db/client.js')

afterAll(() => {
  db.$client.close()
  rmSync(dir, { recursive: true, force: true })
})
