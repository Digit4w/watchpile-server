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
import { artCache } from '../../src/db/schema/art-cache.js'
import { providerCache, providers } from '../../src/db/schema/providers.js'
import { titleSnapshots } from '../../src/db/schema/title-snapshots.js'
import app from './app.js'

/**
 * O que o servidor Node prova chamando as funções dele por dentro, provado aqui
 * pela API: o pedido que chega ao provedor e o que se faz com cada resposta.
 */
type Call = { url: string; method: string; headers: Headers; body: string }

let cookie: string
let calls: Call[]

const json = (value: unknown, status = 200) =>
  new Response(JSON.stringify(value), { status })

/** Troca a rede. Toda ida fica em `calls`. */
function network(answer: (call: Call) => Response | Promise<Response>) {
  vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
    const call = {
      url: String(url),
      method: init?.method ?? 'GET',
      headers: new Headers(init?.headers),
      body: String(init?.body ?? ''),
    }
    calls.push(call)
    return answer(call)
  })
}

async function search(query: Record<string, string>) {
  const response = await app.request(
    `/api/search?${new URLSearchParams(query)}`,
    { headers: { cookie } },
  )
  return { status: response.status, body: await response.json() }
}

const change = (slug: string, values: Partial<typeof providers.$inferInsert>) =>
  db.update(providers).set(values).where(eq(providers.slug, slug)).run()

beforeAll(async () => {
  const response = await app.request('/api/setup/account', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ username: 'ana', password: 'senha-inventada' }),
  })
  cookie = response.headers.get('set-cookie')?.split(';')[0] ?? ''
})

beforeEach(() => {
  calls = []
  db.delete(providerCache).run()
})

afterEach(() => vi.restoreAllMocks())

describe('o provedor que fala por POST', () => {
  const anilist = (term: string, type = 'anime') =>
    search({ q: term, type, provider: 'anilist' })
  const page = (title: string) =>
    json({
      data: {
        Page: {
          media: [
            {
              id: 1,
              title: { romaji: title },
              startDate: { year: 2023 },
              description: 'linha um<br>linha dois',
            },
          ],
        },
      },
    })

  it('leva o corpo do par, e o termo só nele', async () => {
    network(() => page('Berserk'))
    const { status, body } = await anilist('berserk', 'manga')

    expect(status).toBe(200)
    expect(body.results[0]).toMatchObject({
      title: 'Berserk',
      year: 2023,
      synopsis: 'linha um\nlinha dois',
    })
    expect(calls).toHaveLength(1)
    expect(calls[0]).toMatchObject({
      url: 'https://graphql.anilist.co/',
      method: 'POST',
    })
    expect(calls[0]?.headers.get('content-type')).toBe('application/json')
    expect(JSON.parse(calls[0]?.body ?? '').variables).toEqual({
      search: 'berserk',
      type: 'MANGA',
    })
  })

  it('guarda cada consulta em separado, com a mesma URL', async () => {
    network((call) => page(JSON.parse(call.body).variables.search))
    const titles = []
    for (const term of ['frieren', 'berserk', 'frieren']) {
      titles.push((await anilist(term)).body.results[0].title)
    }
    expect(titles).toEqual(['frieren', 'berserk', 'frieren'])
    expect(calls).toHaveLength(2)
  })

  it('não manda arrumar a chave de quem não pede chave', async () => {
    network(() => json({ errors: [{ message: 'disabled' }] }, 403))
    const { status, body } = await anilist('frieren')
    expect(status).toBe(503)
    expect(body).toMatchObject({
      reason: 'provider-down',
      message: expect.stringContaining('(403)'),
      providerMessage: null,
    })
  })
})

describe('o provedor que troca as credenciais por um token', () => {
  const game = (term: string) => search({ q: term, type: 'game' })
  // Uma credencial por teste, porque o token fica guardado por credencial.
  const configure = (id: string) =>
    change('igdb', { credentialValues: { client_id: id, client_secret: 's' } })
  const isToken = (call: Call) => call.url.includes('id.twitch.tv')
  const granted = () => json({ access_token: 'tok-abc', expires_in: 5_327_537 })

  it('manda o token e o client id, e reusa o token', async () => {
    configure('um')
    network((call) =>
      isToken(call)
        ? granted()
        : json([{ id: 1, name: 'Celeste', first_release_date: 1_431_993_600 }]),
    )
    const { body } = await game('hollow "knight"')
    await game('celeste')

    expect(body.results[0]).toMatchObject({ title: 'Celeste', year: 2015 })
    expect(calls.map(isToken)).toEqual([true, false, false])
    const query = calls[1]
    expect(query?.headers.get('authorization')).toBe('Bearer tok-abc')
    expect(query?.headers.get('client-id')).toBe('um')
    expect(query?.headers.get('content-type')).toBe('text/plain')
    expect(query?.body).toContain('search "hollow \\"knight\\"";')
  })

  it('não inventa o ano do jogo sem data', async () => {
    configure('sem-data')
    network((call) =>
      isToken(call) ? granted() : json([{ id: 1, name: 'Anunciado' }]),
    )
    const { body } = await game('anunciado')
    expect(body.results[0]).toMatchObject({ title: 'Anunciado', year: null })
  })

  it('nem tenta sem as duas credenciais', async () => {
    change('igdb', { credentialValues: { client_id: 'um' } })
    network(() => json([]))
    const { status, body } = await game('x')
    expect(status).toBe(503)
    expect(body.reason).toBe('not-configured')
    expect(calls).toHaveLength(0)
  })

  it('separa a troca recusada de falta de credencial', async () => {
    configure('errado')
    network(() => json({ message: 'invalid client' }, 400))
    expect((await game('x')).body).toMatchObject({
      reason: 'provider-refused',
      message: expect.stringContaining('(400)'),
      providerMessage: null,
    })
  })

  it('repete a frase do provedor quando ele recusa, e não quando ele caiu', async () => {
    configure('frase')
    let status = 403
    network((call) =>
      isToken(call) ? granted() : json({ message: 'Send Client-ID' }, status),
    )
    expect((await game('x')).body).toMatchObject({
      reason: 'provider-refused',
      message: expect.stringContaining('(403)'),
      providerMessage: 'Send Client-ID',
    })
    status = 504
    expect((await game('x')).body).toMatchObject({
      reason: 'provider-down',
      message: expect.stringContaining('(504)'),
      providerMessage: null,
    })
  })

  it('joga fora o token que a consulta recusou', async () => {
    configure('revogado')
    let refuse = true
    network((call) => {
      if (isToken(call)) return granted()
      const status = refuse ? 401 : 200
      refuse = false
      return json([], status)
    })
    await game('um')
    expect((await game('dois')).status).toBe(200)
    expect(calls.map(isToken)).toEqual([true, false, true, false])
  })
})

describe('a rede e o que é nosso', () => {
  const book = (term: string) => search({ q: term, type: 'book' })

  it('espera só o prazo que o provedor declara', async () => {
    const before = db
      .select()
      .from(providers)
      .where(eq(providers.slug, 'openlibrary'))
      .get()
    change('openlibrary', { timeoutMs: 100 })
    try {
      network(async () => {
        await new Promise((resolve) => setTimeout(resolve, 1_500))
        return json({ docs: [] })
      })
      const start = Date.now()
      const { status, body } = await book('lento')
      expect(Date.now() - start).toBeLessThan(1_200)
      expect(status).toBe(503)
      expect(body.reason).toBe('unreachable')
    } finally {
      change('openlibrary', { timeoutMs: before?.timeoutMs })
    }
  })

  it('respeita o teto, e o que está guardado passa por cima dele', async () => {
    // O balde é de quem já pediu, e o de `tmdb` ainda não foi tocado neste arquivo.
    change('tmdb', {
      credentialValues: { api_key: 'inventada' },
      rateLimit: { perSecond: 0.01, burst: 1 },
    })
    network(() => json({ results: [{ id: 1, title: 'Obra' }] }))
    const movie = (term: string) => search({ q: term, type: 'movie' })
    expect((await movie('um')).status).toBe(200)
    expect((await movie('dois')).body.reason).toBe('rate-limited')
    expect((await movie('um')).body.results[0].title).toBe('Obra')
    expect(calls).toHaveLength(1)
  })

  it('não culpa o provedor quando o defeito é do nosso banco', async () => {
    db.$client.exec(
      `CREATE TRIGGER broken BEFORE INSERT ON provider_cache
       BEGIN SELECT RAISE(ABORT, 'broken'); END`,
    )
    try {
      network(() => json({ docs: [] }))
      expect((await book('qualquer')).status).toBe(500)
    } finally {
      db.$client.exec('DROP TRIGGER broken')
    }
  })
})

describe('a obra que acabou de entrar', () => {
  const add = (id: string) =>
    app.request('/api/entries', {
      method: 'POST',
      headers: { cookie, 'content-type': 'application/json' },
      body: JSON.stringify({
        title: 'Livro',
        mediaType: 'book',
        source: { provider: 'openlibrary', externalId: id },
      }),
    })

  it('ganha a arte e a cópia do detalhe sem ninguém abrir a carta', async () => {
    network((call) =>
      call.url.includes('covers')
        ? new Response('bytes', { headers: { 'content-type': 'image/jpeg' } })
        : json({ title: 'Livro', covers: [7] }),
    )
    expect((await add('OL1W')).status).toBe(201)
    await vi.waitFor(() => {
      expect(db.select().from(titleSnapshots).all()).toHaveLength(1)
      expect(db.select().from(artCache).all()).toMatchObject([
        { provider: 'openlibrary', externalId: 'OL1W', bytes: 5 },
      ])
    })
  })

  it('entra mesmo com o provedor fora do ar', async () => {
    network(() => json({}, 503))
    expect((await add('OL2W')).status).toBe(201)
    await vi.waitFor(() => expect(calls).not.toHaveLength(0))
    expect((await app.request('/health')).status).toBe(200)
  })
})
