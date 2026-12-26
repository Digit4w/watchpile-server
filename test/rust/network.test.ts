import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { type ServerProcess, startServerProcess } from '../server-process.js'

/**
 * O endereço em que o servidor ouve só muda quando ele reinicia. Os testes do
 * Node simulam isso na memória do processo, e aqui ele reinicia de verdade.
 */
let dir: string
let server: ServerProcess | undefined
let cookie: string

async function start(env: Record<string, string>) {
  await server?.stop('SIGTERM')
  Object.assign(process.env, env)
  server = await startServerProcess(dir)
}

async function network(allowRemote?: boolean) {
  const response = await fetch(`${server?.url}/api/network`, {
    method: allowRemote === undefined ? 'GET' : 'PUT',
    headers: { cookie, 'content-type': 'application/json' },
    body:
      allowRemote === undefined ? undefined : JSON.stringify({ allowRemote }),
  })
  return { status: response.status, body: await response.json() }
}

beforeEach(async () => {
  dir = mkdtempSync(join(tmpdir(), 'watchpile-network-'))
  await start({ WATCHPILE_HOST_CONTROL: 'ui' })
  const response = await fetch(`${server?.url}/api/setup/account`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ username: 'ana', password: 'senha-inventada' }),
  })
  cookie = response.headers.get('set-cookie')?.split(';')[0] ?? ''
})

afterEach(async () => {
  await server?.stop('SIGKILL')
  server = undefined
  delete process.env.WATCHPILE_HOST_CONTROL
  delete process.env.WATCHPILE_HOST
  rmSync(dir, { recursive: true, force: true })
})

it('nasce fechado, e a escolha só vale depois de reiniciar', async () => {
  expect((await network()).body).toEqual({
    host: '127.0.0.1',
    allowsRemote: false,
    intendedAllowsRemote: false,
    restartPending: false,
    lock: null,
  })

  const pending = {
    host: '127.0.0.1',
    allowsRemote: false,
    intendedAllowsRemote: true,
    restartPending: true,
    lock: null,
  }
  expect(await network(true)).toEqual({ status: 200, body: pending })
  expect((await network()).body).toEqual(pending)

  await start({})
  expect((await network()).body).toEqual({
    host: '0.0.0.0',
    allowsRemote: true,
    intendedAllowsRemote: true,
    restartPending: false,
    lock: null,
  })
})

it('o ambiente trava o endereço', async () => {
  await start({ WATCHPILE_HOST: '127.0.0.1' })
  expect((await network()).body).toMatchObject({
    allowsRemote: false,
    lock: 'set-by-environment',
  })
  expect((await network(true)).status).toBe(409)
})
