import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import Database from 'better-sqlite3'
import { asc, eq } from 'drizzle-orm'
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
import { entries } from '../../src/db/schema/entries.js'
import { eventLog } from '../../src/db/schema/event-log.js'
import { externalIds } from '../../src/db/schema/external-ids.js'
import { importJobs } from '../../src/db/schema/import-jobs.js'
import { notifications } from '../../src/db/schema/notifications.js'
import { providerCache, providers } from '../../src/db/schema/providers.js'
import { titleSnapshots } from '../../src/db/schema/title-snapshots.js'
import { startServerProcess } from '../server-process.js'
import app from './app.js'

/**
 * O que o servidor Node prova do import chamando as funções dele por dentro,
 * provado aqui pela API: ler cada fonte, conciliar, parar, retomar e buscar a arte.
 */
const HEADER =
  'media_type,title,status,progress,total,source,external_id,updated_at'

const ACCOUNT = JSON.stringify({ username: 'ana', password: 'senha-inventada' })
const JSON_TYPE = { 'content-type': 'application/json' }

let cookie: string
let calls: { url: string; headers: Headers; body: string }[]

const json = (value: unknown, status = 200) =>
  new Response(JSON.stringify(value), { status })

function network(answer: (url: URL, body: string) => Response) {
  vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
    const body = String(init?.body ?? '')
    calls.push({ url: String(url), headers: new Headers(init?.headers), body })
    return answer(new URL(String(url)), body)
  })
}

const send = (method: string, path: string, body?: string, type = JSON_TYPE) =>
  app.request(path, { method, headers: { cookie, ...type }, body })

const post = (path: string, body?: string) => send('POST', path, body)

const sendCsv = (rows: string[], mode = 'skip') =>
  send('POST', `/api/import/csv?mode=${mode}`, [HEADER, ...rows].join('\n'), {
    'content-type': 'text/csv',
  })

const status = async () =>
  (await send('GET', '/api/import/status')).json() as Promise<
    Record<'running' | 'latest' | 'enriching' | 'refreshing', Job | null> & {
      pending: number
    }
  >
type Job = Record<string, unknown> & { id: number; processed: number }

/** Espera acabar tudo o que estiver rodando, e devolve o status. */
const settled = () =>
  vi.waitFor(
    async () => {
      const busy = db
        .select()
        .from(importJobs)
        .where(eq(importJobs.status, 'running'))
        .all()
      expect(busy).toEqual([])
      return status()
    },
    { timeout: 5_000 },
  )

const library = () => db.select().from(entries).orderBy(asc(entries.id)).all()
const linksOf = (entryId: number) =>
  db
    .select()
    .from(externalIds)
    .where(eq(externalIds.entryId, entryId))
    .orderBy(asc(externalIds.id))
    .all()
    .map((link) => `${link.provider}:${link.externalId}`)
const deltas = () => db.select().from(eventLog).orderBy(asc(eventLog.id)).all()

beforeAll(async () => {
  const response = await app.request('/api/setup/account', {
    method: 'POST',
    headers: JSON_TYPE,
    body: ACCOUNT,
  })
  cookie = response.headers.get('set-cookie')?.split(';')[0] ?? ''
})

beforeEach(() => {
  calls = []
  for (const table of [
    importJobs,
    notifications,
    entries,
    artCache,
    titleSnapshots,
    providerCache,
  ]) {
    db.delete(table).run()
  }
  db.update(providers)
    .set({ credentialValues: { client_id: 'inventado' } })
    .where(eq(providers.slug, 'mal'))
    .run()
  // Sem rede, a menos que o teste diga o que ela responde.
  network(() => json({}, 503))
})

afterEach(async () => {
  await settled()
  vi.restoreAllMocks()
})

describe('a conciliação', () => {
  it('não mexe no que a pessoa já tem, a não ser que ela peça', async () => {
    await sendCsv([
      'anime,Frieren,watching,4,28,anilist,154587,2024-01-02T03:04:05.000Z',
      'anime,À mão,watching,2,,,,',
    ])
    await settled()
    await sendCsv(['anime,Outro nome,completed,28,28,anilist,154587,'])
    expect((await settled()).latest).toMatchObject({ skipped: 1, added: 0 })
    expect(library()[0]).toMatchObject({ progress: 4, status: 'watching' })

    await sendCsv(
      [
        'anime,Outro nome,on-hold,3,24,anilist,154587,',
        // Título igual não é a mesma obra.
        'anime,À mão,watching,2,,,,',
      ],
      'overwrite',
    )
    expect((await settled()).latest).toMatchObject({ updated: 1, added: 1 })
    expect(library()).toMatchObject([
      { title: 'Frieren', progress: 3, total: 24, status: 'on-hold' },
      { title: 'À mão' },
      { title: 'À mão' },
    ])
    expect(deltas()).toMatchObject([
      { delta: 4, occurredAt: new Date('2024-01-02T03:04:05Z') },
      { delta: 2 },
      { delta: -1, origin: 'import' },
      { delta: 2 },
    ])
  })

  it('o mesmo id em outro tipo é outra obra', async () => {
    await sendCsv([
      'anime,One Piece,watching,1,,mal,21,',
      'manga,Death Note,watching,1,,mal,21,',
    ])
    expect((await settled()).latest).toMatchObject({ added: 2, skipped: 0 })
  })

  it('o que não serve vira problema, e guarda só os primeiros', async () => {
    await sendCsv([
      'podcast,A,watching,,,,,',
      'anime,B,watching,,,trakt,5,',
      ...Array.from({ length: 120 }, () => 'anime,C,rewatching,,,,,'),
      'anime,Boa,watching,,,,,',
    ])
    const { latest } = await settled()
    expect(latest).toMatchObject({
      status: 'done',
      added: 1,
      problemCount: 122,
    })
    expect(latest?.problems).toHaveLength(100)
    expect(latest?.problems).toContainEqual({
      kind: 'invalid-status',
      row: 4,
      params: { value: 'rewatching' },
    })

    await sendCsv(['podcast,A,watching,,,,,', 'anime,B,watching,,,trakt,5,'])
    expect((await settled()).latest?.problems).toEqual([
      { kind: 'unknown-media-type', row: 2, params: { value: 'podcast' } },
      { kind: 'unknown-source', row: 3, params: { value: 'trakt' } },
    ])
  })
})

describe('parar e cair', () => {
  const many = Array.from(
    { length: 3_000 },
    (_, i) => `anime,${i},watching,,,,,`,
  )

  it('para no fim do lote, e o que entrou fica', async () => {
    const { id } = await (await sendCsv(many)).json()
    await vi.waitFor(
      async () =>
        expect((await status()).running?.processed).toBeGreaterThan(0),
      { interval: 1 },
    )
    const answer = await post(`/api/import/${id}/cancel`)
    expect(await answer.json()).toMatchObject({
      status: 'running',
      cancelRequestedAt: expect.any(String),
    })

    const { latest } = await settled()
    expect(latest).toMatchObject({ status: 'cancelled', total: 3_000 })
    expect(latest?.added).toBeGreaterThan(0)
    expect(latest?.added).toBeLessThan(3_000)
    expect(library()).toHaveLength(Number(latest?.added))
    // Quem parou está olhando a tela.
    expect(db.select().from(notifications).all()).toEqual([])
    expect((await post(`/api/import/${id}/cancel`)).status).toBe(409)
  })

  it('o trabalho que o servidor deixou no meio não tranca o próximo', async () => {
    // Aqui o `fetch` fala com o servidor de verdade, e não com a rede dublada.
    vi.restoreAllMocks()
    const dir = mkdtempSync(join(tmpdir(), 'watchpile-import-'))
    let server = await startServerProcess(dir)
    try {
      const account = await fetch(`${server.url}/api/setup/account`, {
        method: 'POST',
        headers: JSON_TYPE,
        body: ACCOUNT,
      })
      const session = account.headers.get('set-cookie')?.split(';')[0] ?? ''
      const start = (rows: string[]) =>
        fetch(`${server.url}/api/import/csv`, {
          method: 'POST',
          headers: { cookie: session },
          body: [HEADER, ...rows].join('\n'),
        })
      expect((await start(many)).status).toBe(202)
      await server.stop('SIGKILL')

      server = await startServerProcess(dir)
      const answer = await fetch(`${server.url}/api/import/status`, {
        headers: { cookie: session },
      })
      expect(await answer.json()).toMatchObject({
        running: null,
        latest: { status: 'failed', errorKind: 'interrupted' },
      })
      expect((await start(['anime,A,watching,,,,,'])).status).toBe(202)
    } finally {
      await server.stop('SIGTERM')
      // O encerramento pedido passa tudo para o arquivo do banco.
      const file = new Database(join(dir, 'watchpile.db'), { readonly: true })
      expect(file.pragma('integrity_check', { simple: true })).toBe('ok')
      file.close()
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('dispensa o aviso do que caiu, e limpa o histórico', async () => {
    await send('POST', '/api/import/csv', 'title\nA', {
      'content-type': 'text/csv',
    })
    const { latest } = await settled()
    expect(latest).toMatchObject({ status: 'failed', dismissedAt: null })
    expect(db.select().from(notifications).all()).toMatchObject([
      { kind: 'import-failed', audience: 'user', severity: 'warning' },
    ])
    const path = `/api/import/${latest?.id}/dismiss`
    expect(await (await post(path)).json()).toMatchObject({
      dismissedAt: expect.any(String),
    })
    expect((await post(path)).status).toBe(404)
    const cleared = await send('DELETE', '/api/import/history')
    expect(await cleared.json()).toEqual({ deleted: 1 })
    expect((await status()).latest).toBeNull()
  })
})

describe('MyAnimeList', () => {
  const row = (id: number, title: string, state: object, node = {}) => ({
    node: { id, title, ...node },
    list_status: state,
  })
  const start = (username = 'ana') =>
    post('/api/import/mal', JSON.stringify({ username }))

  it('lê as duas listas, seguindo as páginas', async () => {
    const next = 'https://api.myanimelist.net/v2/users/a/animelist?offset=1'
    network((url) => {
      if (url.href === next) {
        return json({
          data: [row(2, 'B', { status: 'on_hold' }, { num_episodes: 0 })],
          paging: {},
        })
      }
      if (url.pathname.endsWith('/animelist')) {
        const state = {
          status: 'watching',
          num_episodes_watched: 5,
          updated_at: '2023-05-06T07:08:09+00:00',
        }
        return json({
          data: [
            row(1, 'A', state, { num_episodes: 12 }),
            row(9, 'Status novo', { status: 'paused' }),
          ],
          paging: { next },
        })
      }
      if (url.pathname.endsWith('/mangalist')) {
        const state = { status: 'plan_to_read', num_chapters_read: 7 }
        return json({ data: [row(1, 'C', state, { num_chapters: 30 })] })
      }
      return json({}, 503)
    })
    expect((await start('a/b ç')).status).toBe(202)
    expect((await settled()).latest).toMatchObject({
      source: 'mal',
      status: 'done',
      added: 3,
      unmatched: 3,
    })
    expect(library()).toMatchObject([
      { title: 'A', mediaType: 'anime', progress: 5, total: 12 },
      { title: 'B', status: 'on-hold', progress: 0, total: null },
      {
        title: 'C',
        mediaType: 'manga',
        progress: 7,
        total: 30,
        status: 'planned',
      },
    ])
    expect(deltas()[0]?.occurredAt).toEqual(new Date('2023-05-06T07:08:09Z'))
    expect(calls[0]?.url).toBe(
      'https://api.myanimelist.net/v2/users/a%2Fb%20%C3%A7/animelist?limit=1000&fields=list_status,num_episodes',
    )
    expect(calls[0]?.headers.get('x-mal-client-id')).toBe('inventado')
    expect(calls[1]?.url).toBe(next)
  })

  it.each([
    [404, {}, 'user-not-found', {}],
    [403, { error: 'not_permitted' }, 'private-profile', { list: 'anime' }],
    [403, { error: 'forbidden' }, 'source-refused', {}],
    [400, { message: 'Invalid client id' }, 'source-refused', {}],
    [502, {}, 'source-down', {}],
  ])('%i %j vira %s', async (code, body, errorKind, errorParams) => {
    network(() => json(body, code))
    await start()
    expect((await settled()).latest).toMatchObject({
      status: 'failed',
      errorKind,
      errorParams,
    })
  })

  it('resposta que não é JSON é `unexpected`, e rede fora é `source-down`', async () => {
    network(() => new Response('<html>'))
    await start()
    expect((await settled()).latest?.errorKind).toBe('unexpected')
    vi.spyOn(globalThis, 'fetch').mockRejectedValue(new Error('caiu'))
    await start()
    expect((await settled()).latest?.errorKind).toBe('source-down')
  })

  it('recusa sem a chave da instalação, e nome em branco', async () => {
    expect((await start('  ')).status).toBe(400)
    db.update(providers).set({ credentialValues: {} }).run()
    expect((await start()).status).toBe(503)
  })
})

describe('AniList', () => {
  const start = () =>
    post('/api/import/anilist', JSON.stringify({ username: ' ana ' }))
  const entry = (id: number, state: object, media = {}) => ({
    status: 'CURRENT',
    progress: 1,
    ...state,
    media: { id, title: { userPreferred: `T${id}` }, ...media },
  })
  const lists = (anime: object[], manga: object[] = []) => ({
    data: {
      anime: {
        lists: [
          { isCustomList: false, entries: anime },
          // A mesma obra, na lista que a pessoa criou.
          { isCustomList: true, entries: anime },
        ],
      },
      manga: { lists: [{ entries: manga }] },
    },
  })

  it('entra com os dois vínculos quando ele sabe o outro', async () => {
    network((_, body) =>
      body.includes('MediaListCollection')
        ? json(
            lists(
              [
                entry(
                  1,
                  { updatedAt: 1_700_000_000 },
                  { idMal: 11, episodes: 28 },
                ),
                entry(2, { status: 'REPEATING', updatedAt: 0 }, { idMal: 0 }),
                entry(3, { status: 'NOVO' }),
              ],
              [entry(1, { status: 'PAUSED' }, { chapters: 9 })],
            ),
          )
        : json({}, 503),
    )
    await start()
    expect((await settled()).latest).toMatchObject({
      added: 3,
      unmatched: 2,
      skipped: 0,
    })
    const [first, second, manga] = library()
    expect(first).toMatchObject({ total: 28, status: 'watching' })
    expect(second).toMatchObject({ status: 'watching' })
    expect(manga).toMatchObject({ mediaType: 'manga', total: 9 })
    expect(linksOf(first?.id ?? 0)).toEqual(['anilist:1', 'mal:11'])
    expect(linksOf(second?.id ?? 0)).toEqual(['anilist:2'])
    expect(deltas()[0]?.occurredAt).toEqual(new Date(1_700_000_000_000))
    expect(JSON.parse(calls[0]?.body ?? '').variables).toEqual({
      userName: 'ana',
    })
  })

  it.each([
    ['User not found', 200, 'user-not-found'],
    ['Private User', 404, 'private-profile'],
    ['disabled', 403, 'source-down'],
    ['', 500, 'source-down'],
  ])('"%s" com %i vira %s', async (message, code, errorKind) => {
    network(() => json({ errors: [{ message }] }, code))
    await start()
    expect((await settled()).latest?.errorKind).toBe(errorKind)
  })
})

describe('a arte e o detalhe, depois do import', () => {
  /** A Open Library sabe a obra e a capa. O total é o que o teste quiser. */
  const answering = (total: () => number) =>
    network((url) =>
      url.hostname.startsWith('covers')
        ? new Response('bytes', { headers: { 'content-type': 'image/jpeg' } })
        : json({
            id: 1,
            title: 'Obra',
            covers: [1],
            number_of_pages: total(),
            num_episodes: total(),
          }),
    )

  it('é outro trabalho, que não segura o import nem repete obra', async () => {
    answering(() => 0)
    await sendCsv([
      'book,A,watching,1,,openlibrary,OL1W,',
      'book,B,watching,1,,openlibrary,OL2W,',
      'book,C,watching,1,,,,',
      // Repetida no arquivo, e a arte dela é buscada uma vez.
      'book,A,watching,1,,openlibrary,OL1W,',
    ])
    await vi.waitFor(async () =>
      expect((await status()).enriching).not.toBeNull(),
    )
    const during = await status()
    expect(during.latest).toMatchObject({ status: 'done', processed: 4 })
    expect(during.enriching).toMatchObject({ kind: 'enrich', source: 'csv' })

    const after = await settled()
    const sweeps = db
      .select()
      .from(importJobs)
      .where(eq(importJobs.kind, 'enrich'))
      .all()
    expect(sweeps).toMatchObject([{ status: 'done', total: 2, processed: 2 }])
    expect(after.enriching).toBeNull()
    expect(after.pending).toBe(0)
    expect(db.select().from(artCache).all()).toHaveLength(2)
    expect(db.select().from(titleSnapshots).all()).toHaveLength(2)
    // Só o import avisa.
    expect(db.select().from(notifications).all()).toHaveLength(1)
  })

  it('completa o que faltou, e só o que faltou', async () => {
    await sendCsv(['book,A,watching,1,,openlibrary,OL1W,'])
    expect((await settled()).pending).toBe(1)

    answering(() => 0)
    const answer = await post('/api/entries/fill')
    expect(answer.status).toBe(202)
    expect(await answer.json()).toMatchObject({ total: 1 })
    expect((await settled()).pending).toBe(0)
    expect((await post('/api/entries/fill')).status).toBe(422)
  })

  it('relê a biblioteca, um de cada vez, e conta o que mudou', async () => {
    let total = 12
    answering(() => total)
    const rows = Array.from(
      { length: 5 },
      (_, i) => `anime,${i},watching,1,12,mal,${i + 1},`,
    )
    await sendCsv(rows)
    await settled()

    total = 24
    const answer = await post('/api/entries/refresh')
    expect(answer.status).toBe(202)
    expect(await answer.json()).toMatchObject({ total: 5 })
    expect((await post('/api/entries/refresh')).status).toBe(409)
    expect((await settled()).refreshing).toMatchObject({
      kind: 'refresh',
      source: null,
      status: 'done',
      processed: 5,
      updated: 5,
    })
    expect(library().map((entry) => entry.total)).toEqual([24, 24, 24, 24, 24])
  })
})
