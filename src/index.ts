import { serve } from '@hono/node-server'
import app from './app.js'
import { env } from './env.js'
import {
  intendedBind,
  rememberBound,
} from './features/network/network.store.js'
import { logger } from './lib/logger.js'

export type Listening = {
  port: number
  host: string
}

/**
 * Sobe o servidor, **dizendo em qual interface**.
 *
 * Sem `hostname` o Node escuta em todas, que é o padrão do self-hosted e segue
 * sendo o nosso — a mudança é que agora isso é escolha e não omissão. Quem
 * resolve o endereço é `features/network`, porque a resposta depende de três
 * coisas que se sobrepõem: a variável de ambiente, o que o admin gravou e o
 * padrão da instalação.
 *
 * O endereço fica guardado no processo (`rememberBound`) e é o que permite a
 * tela dizer "precisa reiniciar" sem chutar: trocar o controle escreve no
 * banco, e o que está valendo continua sendo o que subiu aqui.
 */
export function startServer(): Promise<Listening> {
  const { host } = intendedBind()

  return new Promise((resolve) => {
    serve({ fetch: app.fetch, port: env.PORT, hostname: host }, (info) => {
      rememberBound(host)
      resolve({ port: info.port, host })
    })
  })
}

const isMainModule = import.meta.url === `file://${process.argv[1]}`

if (isMainModule) {
  /**
   * **Sem isto o processo não SAI, ele é morto** — e aí o banco não fecha
   * (`db/client.ts`).
   *
   * No Docker é pior que um atalho perdido: o Node é o PID 1 do container, e o
   * kernel não aplica a ação padrão de um sinal ao PID 1. O `SIGTERM` do
   * `docker stop` era ignorado, e o container só caía no `SIGKILL`, dez
   * segundos depois.
   *
   * Só aqui dentro, e não em `startServer()`: quem é dono do processo é quem
   * decide como ele termina, e no Electron o dono é o Electron. Requisição em
   * voo é cortada, como já era — esperar uma chamada a provedor seguraria a
   * saída pelo prazo do provedor.
   */
  for (const signal of ['SIGTERM', 'SIGINT'] as const) {
    process.once(signal, () => {
      logger.info({ signal }, 'Watchpile server shutting down')
      process.exit(0)
    })
  }

  const { port, host } = await startServer()
  // Pelo logger e não por `console.log`: é a primeira linha de cada boot, e é
  // ela que separa um restart do outro quando alguém lê o arquivo.
  logger.info({ host, port }, 'Watchpile server listening')
}
