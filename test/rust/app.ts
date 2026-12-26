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
  request: (path: string, init?: RequestInit) => {
    // Alguns testes mandam `Content-Length: 0` junto de um corpo. Em memória
    // ninguém olha, e numa conexão de verdade a requisição não termina nunca.
    const headers = new Headers(init?.headers)
    headers.delete('content-length')
    return fetch(`${server.url}${path}`, {
      redirect: 'manual',
      ...init,
      headers,
    })
  },
}
