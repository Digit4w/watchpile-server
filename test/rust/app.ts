import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { dirname } from 'node:path'
import { afterAll } from 'vitest'
import { db } from '../../src/db/client.js'
import { providers } from '../../src/db/schema/providers.js'
import { env } from '../../src/env.js'
import { startServerProcess } from '../server-process.js'

/**
 * O lugar do `app` do Hono, com o servidor em Rust atrás: `app.request()` vira
 * uma requisição de verdade.
 */
const outbound = await outboundThroughTheTest()
process.env.WATCHPILE_TEST_FETCH = outbound.url
const server = await startServerProcess(dirname(env.WATCHPILE_DB_PATH))
// Entre um teste e outro o `resetLimiter()` zera a memória do Node, e não a do
// servidor em Rust. Com folga, o teto não entra no meio. Quem o prova é o
// `providers.test.ts` daqui do lado.
db.update(providers)
  .set({ rateLimit: { perSecond: 1_000, burst: 1_000 } })
  .run()

// Os testes esperam o import dando voltas no event loop, que é onde ele roda no
// Node. Aqui ele roda em outro processo, e uma volta precisa durar alguma coisa.
globalThis.setImmediate = ((next: () => void) =>
  setTimeout(next, 20)) as unknown as typeof setImmediate

// O de agora, e não o dublê que um teste vai pôr no lugar.
const fetch = globalThis.fetch
afterAll(async () => {
  await server.stop('SIGTERM')
  outbound.close()
})

/**
 * Os testes trocam o `fetch` DESTE processo por um dublê, e quem chama o provedor
 * é outro. O servidor em Rust, só na compilação de teste, manda para cá cada
 * pedido que sairia, e quem responde é o `fetch` que estiver valendo.
 */
async function outboundThroughTheTest() {
  const relay = createServer(async (request, response) => {
    try {
      const chunks: Buffer[] = []
      for await (const chunk of request) chunks.push(chunk)
      const { url, ...init } = JSON.parse(Buffer.concat(chunks).toString())
      const double = await globalThis.fetch(url, {
        ...init,
        body: init.body ?? undefined,
      })
      // O dublê costuma devolver sempre a MESMA resposta, e um corpo só se lê uma
      // vez. O aquecimento da arte e a tela pedem juntos.
      const answer = double.clone()
      const type = answer.headers.get('content-type')
      response.writeHead(answer.status, type ? { 'content-type': type } : {})
      response.end(Buffer.from(await answer.arrayBuffer()))
    } catch {
      // O dublê recusou: para quem pediu, a rede caiu.
      response.destroy()
    }
  })
  await new Promise<void>((resolve) => relay.listen(0, '127.0.0.1', resolve))
  const { port } = relay.address() as AddressInfo
  return {
    url: `http://127.0.0.1:${port}`,
    close: () => relay.close(),
  }
}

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
