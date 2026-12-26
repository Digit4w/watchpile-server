import { type ChildProcess, spawn } from 'node:child_process'
import { copyFileSync, existsSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import Database from 'better-sqlite3'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

/**
 * O servidor de verdade, num processo de verdade: o que se prova aqui é o que
 * sobra no DISCO depois que ele termina, e nem o `app.request` nem o
 * `:memory:` do resto da suíte chegam perto disso.
 */
let dir: string
let child: ChildProcess

const dbPath = () => join(dir, 'watchpile.db')

async function boot() {
  child = spawn(process.execPath, ['--import', 'tsx', 'src/index.ts'], {
    env: {
      ...process.env,
      NODE_ENV: 'production',
      PORT: '0',
      WATCHPILE_DB_PATH: dbPath(),
      WATCHPILE_ART_CACHE_PATH: join(dir, 'art'),
      WATCHPILE_LOG_PATH: join(dir, 'logs'),
    },
  })

  await new Promise<void>((resolve, reject) => {
    let output = ''
    const read = (chunk: Buffer) => {
      output += chunk
      if (output.includes('server listening')) resolve()
    }
    child.stdout?.on('data', read)
    child.stderr?.on('data', read)
    child.once('exit', () => reject(new Error(`não subiu:\n${output}`)))
  })
}

function stop(signal: NodeJS.Signals) {
  const exited = new Promise<number | null>((resolve) =>
    child.once('exit', (code) => resolve(code)),
  )
  child.kill(signal)
  return exited
}

/**
 * O gesto de quem faz backup: copia o `.db` e só ele, e lê os usuários da cópia.
 * Sem a tabela a consulta estoura, que é como um backup vazio se apresenta.
 */
function usersInBackup() {
  const backup = join(dir, 'backup.db')
  copyFileSync(dbPath(), backup)
  const db = new Database(backup, { readonly: true })
  const rows = db.prepare('select username from users').pluck().all()
  db.close()
  return rows
}

// `child.kill` não entrega sinal no Windows: ele encerra o processo direto.
describe.skipIf(process.platform === 'win32')('desligar o servidor', () => {
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'watchpile-shutdown-'))
  })

  afterEach(() => {
    child.kill('SIGKILL')
    rmSync(dir, { recursive: true, force: true })
  })

  it.each(['SIGTERM', 'SIGINT'] as const)(
    '%s fecha o banco, e o `.db` sozinho é um backup inteiro',
    async (signal) => {
      await boot()
      // Escrito por outra conexão DEPOIS do checkpoint do boot, então a linha
      // só chega ao `.db` se a saída fechar o banco.
      const other = new Database(dbPath())
      other.exec(
        "insert into users (username, password_hash) values ('ana', 'x')",
      )
      expect(existsSync(`${dbPath()}-wal`)).toBe(true)
      other.close()

      expect(await stop(signal)).toBe(0)

      expect(existsSync(`${dbPath()}-wal`)).toBe(false)
      expect(usersInBackup()).toEqual(['ana'])
    },
    20_000,
  )

  it('morto sem aviso, o `.db` já tem o que as migrations escreveram', async () => {
    await boot()
    await stop('SIGKILL')

    expect(usersInBackup()).toEqual([])
  }, 20_000)
})
