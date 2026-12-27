import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import Database from 'better-sqlite3'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { type ServerProcess, startServerProcess } from '../server-process.js'

/**
 * O que só aparece com os DOIS servidores: trocar um pelo outro no mesmo banco,
 * e o que cada um responde ao mesmo pedido.
 */
const root = process.cwd()
const startNode = (dir: string) => startServerProcess(dir, root, null)
const startRust = (dir: string) => startServerProcess(dir)

const ACCOUNT = { username: 'ana', password: 'senha-inventada' }

const post = (url: string, body: unknown, headers = {}) =>
  fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...headers },
    body: JSON.stringify(body),
  })

const cookieOf = (response: Response) =>
  response.headers.get('set-cookie')?.split(';')[0] ?? ''

let dir: string
let running: ServerProcess[]

async function start(kind: typeof startNode, at = dir) {
  const server = await kind(at)
  running.push(server)
  return server
}

beforeEach(() => {
  running = []
  dir = mkdtempSync(join(tmpdir(), 'watchpile-handover-'))
})

afterEach(async () => {
  await Promise.all(running.map((server) => server.stop('SIGKILL')))
  rmSync(dir, { recursive: true, force: true })
})

describe('trocar de servidor no mesmo banco', () => {
  it.each([
    ['do Node para o Rust', startNode, startRust],
    ['do Rust para o Node', startRust, startNode],
  ])(
    '%s, a sessão e a senha continuam valendo',
    async (_, from, to) => {
      const before = await start(from)
      const created = await post(`${before.url}/api/setup/account`, ACCOUNT)
      expect(created.status).toBe(201)
      const cookie = cookieOf(created)
      await before.stop('SIGTERM')

      const after = await start(to)
      const me = await fetch(`${after.url}/api/auth/me`, {
        headers: { cookie },
      })
      expect(await me.json()).toMatchObject({ username: 'ana', isAdmin: true })
      const login = await post(`${after.url}/api/auth/login`, ACCOUNT)
      expect(login.status).toBe(200)
    },
    20_000,
  )

  it('os dois criam o mesmo banco do zero', async () => {
    const schemas = await Promise.all(
      [startNode, startRust].map(async (kind, index) => {
        const at = join(dir, String(index))
        mkdirSync(at)
        await (await start(kind, at)).stop('SIGTERM')
        const db = new Database(join(at, 'watchpile.db'), { readonly: true })
        const read = (sql: string) => db.prepare(sql).all()
        const result = {
          schema: read(
            'SELECT type, name, sql FROM sqlite_master ORDER BY name',
          ),
          migrations: read('SELECT * FROM __drizzle_migrations'),
          types: read('SELECT slug, icon FROM media_types ORDER BY slug'),
          recipes: read('SELECT * FROM media_type_providers ORDER BY 1, 2'),
        }
        db.close()
        return result
      }),
    )
    expect(schemas[1]).toEqual(schemas[0])
  }, 20_000)
})

/**
 * As diferenças de propósito não estão aqui. Elas moram em `rust/README.md`.
 */
it('responde o mesmo que o Node, do cabeçalho ao corpo', async () => {
  const dist = join(dir, 'client')
  mkdirSync(join(dist, 'assets'), { recursive: true })
  writeFileSync(join(dist, 'index.html'), '<title>Watchpile</title>')
  writeFileSync(join(dist, 'assets', 'app.js'), `/*${'x'.repeat(1100)}*/`)
  process.env.WATCHPILE_CLIENT_DIST_PATH = dist

  const answers = await Promise.all(
    [startNode, startRust].map(async (kind, index) => {
      const at = join(dir, String(index))
      mkdirSync(at)
      const { url } = await start(kind, at)
      const seen: unknown[] = []
      const see = async (path: string, response: Response) => {
        const body = await response.text()
        seen.push({
          path,
          status: response.status,
          type: response.headers.get('content-type')?.toLowerCase() ?? null,
          // O Node comprime até resposta de quarenta bytes, e o Rust não.
          encoding:
            body.length > 1024 && response.headers.get('content-encoding'),
          cookie: response.headers
            .get('set-cookie')
            ?.replace(/session=[^;]+/, 'session=…'),
          body,
        })
      }
      const get = async (path: string, headers = {}) =>
        see(path, await fetch(`${url}${path}`, { headers }))

      for (const path of [
        '/health',
        '/health/',
        '/',
        '/library',
        '/library/12?x=1',
        '/assets/app.js',
        '/api/nope',
        '/api/setup/account',
        '/api/meta',
        '/api/meta/',
        '/api/setup/status',
      ]) {
        await get(path, { 'accept-encoding': 'gzip' })
      }
      const created = await post(`${url}/api/setup/account`, ACCOUNT)
      const headers = { cookie: cookieOf(created) }
      await see('account', created)
      await see('account', await post(`${url}/api/setup/account`, ACCOUNT))
      await see(
        'login',
        await post(`${url}/api/auth/login`, { ...ACCOUNT, username: 'eva' }),
      )
      await get('/api/auth/me', headers)
      await get('/api/meta', headers)
      await get('/api/auth/me', { cookie: `${headers.cookie}x` })
      const setup = { language: 'pt-BR', keep: ['anime', 'nope'] }
      const instance = `${url}/api/setup/instance`
      await see('instance', await post(instance, setup))
      await see('instance', await post(instance, setup, headers))
      setup.keep = ['anime']
      await see('instance', await post(instance, setup, headers))
      await see('instance', await post(instance, setup, headers))
      await see('logout', await post(`${url}/api/auth/logout`, {}, headers))
      await see('logout', await post(`${url}/api/auth/logout`, {}, headers))
      return seen
    }),
  )
  expect(answers[1]).toEqual(answers[0])
}, 20_000)

/**
 * O que os testes de cada feature não perguntam, e onde os dois já discordaram
 * enquanto o Rust era escrito. A frase do 400 é diferente de propósito.
 */
it('lê e recusa as mesmas obras, pilhas e widgets que o Node', async () => {
  const requests: [method: string, path: string, body?: unknown][] = [
    ['POST', 'entries', { mediaType: 'anime', title: 'Árvore', rating: 8.7 }],
    ['POST', 'entries', { mediaType: 'book', title: '100% a_b\\c', total: 3 }],
    ['POST', 'entries', { mediaType: 'anime', title: 'nulo', source: null }],
    ['POST', 'entries', { mediaType: 'anime', title: 'nulo', status: null }],
    ['PATCH', 'entries/1', []],
    ['PATCH', 'entries/1', { rating: null, timeSpent: 90 }],
    ['PATCH', 'entries/1', { title: null }],
    // Pelo título: a ordem padrão é a última alteração, gravada em segundos, e
    // os dois servidores podem editar a obra em segundos diferentes.
    ['GET', 'entries?sort=title&mediaType='],
    ['GET', 'entries?mediaType=%20anime'],
    ['GET', 'entries?q=%20100%25%20'],
    ['GET', 'entries?q=a_b%5C'],
    ['GET', 'entries?q=%C3%A1rvore'],
    ['GET', 'entries?sort='],
    [
      'POST',
      'entries/2/progress',
      { delta: 2, occurredAt: '2020-02-03T04:05Z' },
    ],
    ['POST', 'entries/2/progress', { delta: -1, occurredAt: 1600000000123 }],
    ['GET', 'entries/2/history'],
    ['POST', 'piles', { name: 'a', description: '  ' }],
    ['POST', 'piles', { name: 'b', removeWhenCompleted: null }],
    ['PATCH', 'piles/1', { pinned: null }],
    ['POST', 'piles/1/entries', { entryId: 2 }],
    ['PATCH', 'piles/1/entries/2', {}],
    ['GET', 'piles'],
    ['POST', 'home-widgets', { type: 'grid', title: ' ', pileIds: [1, 1] }],
    ['POST', 'home-widgets', { type: 'grid', filter: { mediaType: null } }],
    ['POST', 'home-widgets', { type: 'grid', filter: { status: ['planned'] } }],
    ['PATCH', 'home-widgets/1', { filter: null }],
    ['GET', 'home-widgets'],
    ['GET', 'home-widgets/1/entries'],
    ['GET', 'home-widgets/2/entries'],
  ]
  const answers = await Promise.all(
    [startNode, startRust].map(async (kind, index) => {
      const at = join(dir, String(index))
      mkdirSync(at)
      const { url } = await start(kind, at)
      const cookie = cookieOf(await post(`${url}/api/setup/account`, ACCOUNT))
      const seen: unknown[] = []
      for (const [method, path, body] of requests) {
        const response = await fetch(`${url}/api/${path}`, {
          method,
          headers: { cookie, 'content-type': 'application/json' },
          body: body && JSON.stringify(body),
        })
        const text = await response.text()
        seen.push({
          request: `${method} ${path} ${JSON.stringify(body)}`,
          status: response.status,
          body:
            response.status === 400
              ? null
              : JSON.parse(text, (key, value) =>
                  /^(created|updated)At$/.test(key) ? null : value,
                ),
        })
      }
      return seen
    }),
  )
  expect(answers[1]).toEqual(answers[0])
}, 20_000)
