import { eq } from 'drizzle-orm'
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest'
import { db } from '../../src/db/client.js'
import { notifications } from '../../src/db/schema/notifications.js'
import { settings } from '../../src/db/schema/settings.js'
import app from './app.js'

/** A consulta de versão nova, que o servidor Node prova chamando a função. */
let cookie: string
let calls: { url: string; headers: Headers }[]

const send = (method: string, path: string, body?: unknown) =>
  app.request(path, {
    method,
    headers: { cookie, 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })

function github(answer: () => Response | Promise<Response>) {
  calls = []
  vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
    calls.push({ url: String(url), headers: new Headers(init?.headers) })
    return answer()
  })
}

const release = (tag: unknown, rest: object = {}) => ({
  tag_name: tag,
  html_url: `https://example.test/${tag}`,
  draft: false,
  prerelease: true,
  ...rest,
})
const releases = (...list: unknown[]) => new Response(JSON.stringify(list))

const known = (values: Partial<typeof settings.$inferInsert>) =>
  db.update(settings).set(values).where(eq(settings.id, 1)).run()
const stored = () => db.select().from(settings).where(eq(settings.id, 1)).get()

const daysAgo = (days: number) =>
  new Date(Math.floor(Date.now() / 1000 - days * 86_400) * 1000)

beforeAll(async () => {
  const response = await app.request('/api/setup/account', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ username: 'ana', password: 'senha-inventada' }),
  })
  cookie = response.headers.get('set-cookie')?.split(';')[0] ?? ''
})

beforeEach(() => {
  db.delete(notifications).run()
  known({
    updateCheckEnabled: true,
    updateCheckedAt: null,
    updateLatestVersion: null,
    updateLatestUrl: null,
  })
})

afterEach(() => vi.restoreAllMocks())

describe('a consulta pedida', () => {
  it('fica com a mais nova pela versão, e não conta qual está instalada', async () => {
    github(() =>
      releases(
        null,
        release('nightly'),
        release('v0.9.0'),
        release('v0.10.0'),
        release('v99.0.0', { draft: true }),
        release(7),
        { tag_name: 'v98.0.0' },
      ),
    )
    const answer = await send('POST', '/api/updates/check')
    expect(answer.status).toBe(200)
    expect(await answer.json()).toEqual({
      current: expect.stringMatching(/^\d+\.\d+\.\d+$/),
      enabled: true,
      latest: 'v0.10.0',
      latestUrl: 'https://example.test/v0.10.0',
      checkedAt: expect.stringMatching(/^\d{4}-.*\.000Z$/),
      updateAvailable: true,
      canInstall: false,
      installHint: null,
      download: {
        state: 'idle',
        version: null,
        received: null,
        total: null,
        reason: null,
      },
    })
    expect(calls).toHaveLength(1)
    expect(calls[0]?.url).toBe(
      'https://api.github.com/repos/Digit4w/watchpile-server/releases?per_page=10',
    )
    expect(calls[0]?.headers.get('user-agent')).toBe('Watchpile')
    expect(calls[0]?.headers.get('cookie')).toBeNull()
  })

  it.each([
    ['rede fora', () => Promise.reject(new Error('caiu'))],
    ['recusa', () => new Response('{}', { status: 403 })],
    ['resposta que não é uma lista', () => new Response('{"message":"m"}')],
    ['resposta que não é JSON', () => new Response('<html>')],
  ])('%s: anda a data, e fica o que já se sabia', async (_, answer) => {
    known({ updateLatestVersion: 'v9.9.9', updateCheckedAt: daysAgo(3) })
    github(answer)
    expect((await send('POST', '/api/updates/check')).status).toBe(200)
    expect(stored()?.updateLatestVersion).toBe('v9.9.9')
    expect(stored()?.updateCheckedAt?.getTime()).toBeGreaterThan(
      daysAgo(1).getTime(),
    )
  })

  it('sem release nenhuma, esquece a que sabia', async () => {
    known({ updateLatestVersion: 'v9.9.9' })
    github(() => releases())
    await send('POST', '/api/updates/check')
    expect(stored()?.updateLatestVersion).toBeNull()
  })

  it('desligada no meio do caminho, a resposta não volta', async () => {
    let answer = (_: Response) => {}
    github(
      () =>
        new Promise((resolve) => {
          answer = resolve
        }),
    )
    const checking = send('POST', '/api/updates/check')
    await vi.waitFor(() => expect(calls).toHaveLength(1))
    await send('PUT', '/api/updates/check', { enabled: false })
    answer(releases(release('v9.9.9')))
    expect(await (await checking).json()).toMatchObject({
      enabled: false,
      latest: null,
    })
  })
})

describe('a consulta de um dia em um dia', () => {
  const bell = () => send('GET', '/api/notifications')

  it('nasce do sino, sem ele esperar, e uma vez só', async () => {
    let answer = (_: Response) => {}
    github(
      () =>
        new Promise((resolve) => {
          answer = resolve
        }),
    )
    known({ updateCheckedAt: daysAgo(2) })
    const both = [bell(), send('GET', '/api/notifications/unread-count')]
    for (const reply of await Promise.all(both)) {
      expect(reply.status).toBe(200)
    }
    await vi.waitFor(() => expect(calls).toHaveLength(1))
    answer(releases(release('v9.9.9')))
    await vi.waitFor(() => expect(stored()?.updateLatestVersion).toBe('v9.9.9'))

    const { notifications: open } = await (await bell()).json()
    expect(open).toContainEqual(
      expect.objectContaining({
        kind: 'update-available',
        severity: 'info',
        audience: 'instance',
        params: { version: 'v9.9.9', url: 'https://example.test/v9.9.9' },
      }),
    )
    expect(calls).toHaveLength(1)
  })

  it.each([
    ['foi há pouco', { updateCheckedAt: daysAgo(0.9) }],
    ['está desligada', { updateCheckEnabled: false }],
  ])('não acontece quando %s', async (_, values) => {
    github(() => releases())
    known(values)
    await bell()
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(calls).toEqual([])
  })
})
