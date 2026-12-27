import { type ChildProcess, spawn } from 'node:child_process'
import { createServer } from 'node:net'
import { join } from 'node:path'

/**
 * O servidor de verdade, num processo de verdade, para o que só se prova assim:
 * o que sobra no disco depois que ele termina (`shutdown.test.ts`) e o que ele
 * faz com um banco que outra versão deixou (`upgrade.test.ts`).
 *
 * `root` é de qual CÓDIGO ele sobe. O padrão é este repositório; o gerador de
 * bancos de upgrade passa o checkout de uma versão antiga.
 *
 * `bin` troca o Node por um executável já compilado, que é o servidor em Rust
 * (`vitest.rust.config.ts`). `null` é o Node, sempre.
 */
export type ServerProcess = {
  url: string
  /** Manda o sinal e espera o processo terminar. Devolve o código de saída. */
  stop: (signal: NodeJS.Signals) => Promise<number | null>
}

/**
 * O processo filho não passa pelo `test/setup.ts`, então a rede é cortada aqui
 * de novo, pelo mesmo motivo de lá.
 */
const NO_NETWORK = `data:text/javascript,${encodeURIComponent(
  "globalThis.fetch = async () => { throw new Error('sem rede') }",
)}`

function freePort() {
  return new Promise<number>((resolve, reject) => {
    const probe = createServer()
    probe.once('error', reject)
    probe.listen(0, () => {
      const address = probe.address()
      const port = typeof address === 'object' && address ? address.port : 0
      probe.close(() => resolve(port))
    })
  })
}

export async function startServerProcess(
  dataDir: string,
  root = process.cwd(),
  bin: string | null = process.env.WATCHPILE_SERVER_BIN ?? null,
): Promise<ServerProcess> {
  const port = await freePort()
  const child: ChildProcess = spawn(
    bin ?? process.execPath,
    bin ? [] : ['--import', 'tsx', '--import', NO_NETWORK, 'src/index.ts'],
    {
      cwd: root,
      env: {
        ...process.env,
        NODE_ENV: 'production',
        PORT: String(port),
        WATCHPILE_DB_PATH: join(dataDir, 'watchpile.db'),
        WATCHPILE_ART_CACHE_PATH: join(dataDir, 'art'),
        WATCHPILE_LOG_PATH: join(dataDir, 'logs'),
      },
    },
  )
  const exited = new Promise<number | null>((resolve) =>
    child.once('exit', (code) => resolve(code)),
  )

  await new Promise<void>((resolve, reject) => {
    let output = ''
    const read = (chunk: Buffer) => {
      output += chunk
      if (output.includes('server listening')) resolve()
    }
    child.stdout?.on('data', read)
    child.stderr?.on('data', read)
    // `close` e não `exit`: ele espera a saída terminar de chegar, e é ela que
    // diz por que o servidor não subiu.
    child.once('close', () => reject(new Error(`não subiu:\n${output}`)))
  })

  return {
    url: `http://127.0.0.1:${port}`,
    stop: (signal) => {
      child.kill(signal)
      return exited
    },
  }
}
