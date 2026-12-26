import { dirname } from 'node:path'
import { afterAll } from 'vitest'
import { env } from '../../src/env.js'
import { startServerProcess } from '../server-process.js'

/**
 * O lugar do `app` do Hono, com o servidor em Rust atrás: `app.request()` vira
 * uma requisição de verdade.
 */
const server = await startServerProcess(dirname(env.WATCHPILE_DB_PATH))
afterAll(() => server.stop('SIGTERM'))

export default {
  request: (path: string, init?: RequestInit) =>
    fetch(`${server.url}${path}`, { redirect: 'manual', ...init }),
}
