/**
 * Congela o banco que ESTA versão deixaria na mão de quem a usa, para que
 * `test/upgrade.test.ts` prove que as versões seguintes conseguem abri-lo.
 *
 *   bun run db:fixture                 # a versão deste repositório
 *   bun run db:fixture ../checkout     # o checkout de outra versão
 *
 * Roda ao cortar uma versão que trouxe migration nova; o teste acusa quando
 * falta. O arquivo gerado nunca se edita nem se regenera depois de publicado:
 * ele é o passado, e regenerá-lo com código novo apagaria justamente o que o
 * teste existe para guardar.
 *
 * O preenchimento passa pela API da própria versão, e não por `insert`, porque
 * o que interessa é o dado na forma em que AQUELE código o grava. `insert`
 * direto só onde não há rota (segunda conta) ou onde a rota precisaria da rede
 * (arte, ficha e resposta guardadas).
 *
 * Tudo aqui é inventado. O repositório é público: nada de banco de verdade.
 */
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import Database from 'better-sqlite3'
import { startServerProcess } from '../test/server-process.js'

const root = resolve(process.argv[2] ?? '.')
const readJson = (path: string) =>
  JSON.parse(readFileSync(join(root, path), 'utf8'))
const { version } = readJson('package.json')
const { paths } = readJson('openapi.json')

const file = `test/upgrade/v${version}.sql`
if (existsSync(file)) {
  console.error(`${file} já existe, e banco congelado não se regenera.`)
  process.exit(1)
}

const dir = mkdtempSync(join(tmpdir(), 'watchpile-fixture-'))
const server = await startServerProcess(dir, root)
let cookie = ''

async function call(
  method: string,
  path: string,
  body?: unknown,
  contentType = 'application/json',
): Promise<{ id: number }> {
  const res = await fetch(`${server.url}${path}`, {
    method,
    headers: { cookie, 'content-type': contentType },
    body:
      contentType === 'application/json'
        ? JSON.stringify(body)
        : (body as BodyInit),
  })
  const text = await res.text()
  if (!res.ok) throw new Error(`${method} ${path}: ${res.status} ${text}`)
  cookie = res.headers.get('set-cookie')?.split(';')[0] ?? cookie
  return JSON.parse(text || 'null')
}

try {
  await fill()
} finally {
  await server.stop('SIGKILL')
}

const db = new Database(join(dir, 'watchpile.db'))
fillWithoutRoute(db)
writeFileSync(file, dump(db))
db.close()
rmSync(dir, { recursive: true, force: true })
console.log(file)

async function fill() {
  await call('POST', '/api/setup/account', {
    username: 'ana',
    password: 'senha-inventada',
  })
  await call('POST', '/api/setup/instance', {
    language: 'pt-BR',
    keep: ['movie', 'tv', 'anime', 'manga', 'game', 'book'],
  })

  // As escolhas do admin, que migration nenhuma pode desfazer.
  await call('PATCH', '/api/providers/tmdb', {
    credentials: { api_key: 'chave-inventada' },
    options: { nsfw: true },
  })
  await call('PATCH', '/api/media-types/anime', {
    icon: 'sparkles',
    names: {
      en: { name: 'Cartoon', plural: 'Cartoons', progressUnit: 'Parts' },
      'pt-BR': { name: 'Desenho', plural: 'Desenhos', progressUnit: 'Partes' },
    },
    defaultProvider: 'kitsu',
  })
  await call('PATCH', '/api/media-types/game', { countsProgress: true })
  await call('POST', '/api/media-types', {
    icon: 'mic',
    names: {
      en: { name: 'Podcast', plural: 'Podcasts', progressUnit: 'Episodes' },
    },
  })
  if (paths['/api/media-types/{slug}/providers/{provider}']) {
    await call('PUT', '/api/media-types/podcast/providers/kitsu', {
      copyFrom: 'anime',
    })
  }

  await call('PUT', '/api/preferences/media-types', { hidden: ['book'] })
  if (paths['/api/preferences/search-sources/{mediaType}']) {
    await call('PUT', '/api/preferences/search-sources/manga', {
      provider: 'mal',
    })
  }

  const evening = await call('POST', '/api/piles', {
    name: 'Para a noite',
    description: 'Curtas,\ncom "aspas" e d\'água',
  })
  const queue = await call('POST', '/api/piles', {
    name: 'Fila',
    removeWhenCompleted: true,
  })
  await call('PATCH', `/api/piles/${queue.id}`, { pinned: true })
  const pixel = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
    'base64',
  )
  await call('PUT', `/api/piles/${evening.id}/cover`, pixel, 'image/png')

  const add = (body: Record<string, unknown>) =>
    call('POST', '/api/entries', body)
  const progress = (id: number, delta: number) =>
    call('POST', `/api/entries/${id}/progress`, { delta })

  // `tv` e `movie` com o MESMO id no mesmo provedor: o id só é único dentro
  // do tipo, e confundi-los já custou obra uma vez (07/09/2026).
  const series = await add({
    mediaType: 'tv',
    title: 'Faróis do Sul',
    status: 'watching',
    total: 24,
    source: { provider: 'tmdb', externalId: '1396' },
    pileIds: [evening.id, queue.id],
  })
  await progress(series.id, 12)
  await progress(series.id, -2)
  await add({
    mediaType: 'movie',
    title: 'Um Trem às Seis',
    status: 'completed',
    rating: 8.5,
    notes: 'Rever.\nA cena do "túnel" 🚂',
    source: { provider: 'tmdb', externalId: '1396' },
    pileIds: [evening.id],
  })
  const anime = await add({
    mediaType: 'anime',
    title: 'Vento de Papel',
    status: 'on-hold',
    source: { provider: 'anilist', externalId: '21' },
    pileIds: [evening.id],
  })
  await call('POST', `/api/entries/${anime.id}/links`, {
    provider: 'mal',
    externalId: '21',
  })
  await call('PUT', `/api/entries/${anime.id}/links/mal/primary`)
  const book = await add({
    mediaType: 'book',
    title: 'O Relojoeiro',
    total: 300,
  })
  await progress(book.id, 120)
  const game = await add({ mediaType: 'game', title: 'Porto Baixo' })
  if (JSON.stringify(paths['/api/entries/{id}']).includes('timeSpent')) {
    await call('PATCH', `/api/entries/${game.id}`, { timeSpent: 150 })
  }
  await add({ mediaType: 'podcast', title: 'Rádio Quintal', status: 'dropped' })
  await call('PATCH', `/api/piles/${evening.id}/entries/${anime.id}`, {
    after: null,
  })

  const grid = await call('POST', '/api/home-widgets', {
    type: 'grid',
    title: 'Agora',
    filter: { mediaType: ['tv', 'anime'], status: ['watching', 'on-hold'] },
    pileIds: [evening.id],
    itemCount: 6,
  })
  await call('POST', '/api/home-widgets', { type: 'stats', y: 4 })
  await call('PATCH', `/api/home-widgets/${grid.id}/entries/${anime.id}`, {
    after: null,
  })

  // Import de verdade: dá a obra com histórico importado, o job terminado e a
  // notificação do fim.
  await call(
    'POST',
    '/api/import/csv',
    'media_type,title,status,progress,total,source,external_id\n' +
      'manga,Casa de Sal,watching,40,,mal,21\n' +
      'manga,Sem Fonte,planned,0,,,\n',
    'text/csv',
  )
  while (
    JSON.stringify(await call('GET', '/api/import/status')).includes(
      '"status":"running"',
    )
  ) {
    await new Promise((done) => setTimeout(done, 100))
  }
  // Ler o sino é o que faz nascerem os avisos da instância.
  await call('GET', '/api/notifications')
}

function fillWithoutRoute(db: Database.Database) {
  db.exec(`
    INSERT INTO users (username, password_hash) VALUES ('bia', 'sem-login');
    INSERT INTO entries (user_id, media_type, title, progress)
      VALUES (2, 'tv', 'Da Outra Conta', 3);
    INSERT INTO external_ids (entry_id, provider, external_id, media_type)
      SELECT id, 'tmdb', '1396', 'tv' FROM entries WHERE user_id = 2;
    INSERT INTO art_cache (provider, external_id, media_type, file_name, content_type, bytes)
      VALUES ('tmdb', '1396', 'tv', 'a1', 'image/jpeg', 10),
             ('tmdb', '1396', 'movie', 'b2', 'image/jpeg', 20);
    INSERT INTO provider_cache (provider_slug, request_key, body, expires_at)
      VALUES ('tmdb', '/movie/1396', '{}', 4102444800);
    INSERT INTO title_snapshots (provider, external_id, media_type, title, year, synopsis, score, votes)
      VALUES ('tmdb', '1396', 'tv', 'Faróis do Sul', 2019, 'Três faroleiros.', 7.9, 120),
             ('mal', '21', 'manga', 'Casa de Sal', NULL, NULL, NULL, NULL);
  `)
}

/** O `.dump` do sqlite3, sem depender do binário estar na máquina. */
function dump(db: Database.Database) {
  const id = (name: string) => `"${name}"`
  const objects = db
    .prepare(
      `SELECT type, name, sql FROM sqlite_master
        WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY rowid`,
    )
    .all() as { type: string; name: string; sql: string }[]
  const tables = objects.filter((object) => object.type === 'table')

  const rows = [...tables.map((table) => table.name), 'sqlite_sequence']
    .flatMap((table) => {
      const columns = db.pragma(`table_info(${id(table)})`) as {
        name: string
      }[]
      const values = columns.map((c) => `quote(${id(c.name)})`).join(`||','||`)
      return db
        .prepare(
          `SELECT 'INSERT INTO ${id(table)} VALUES(' || ${values} || ');'
             FROM ${id(table)}`,
        )
        .pluck()
        .all()
    })
    .join('\n')

  return [
    `-- Banco deixado pela v${version}, com dado inventado.`,
    '-- Gerado por `bun run db:fixture`. Não editar nem regenerar.',
    'PRAGMA foreign_keys=OFF;',
    'BEGIN;',
    ...tables.map((table) => `${table.sql};`),
    rows,
    ...objects.filter((o) => o.type !== 'table').map((o) => `${o.sql};`),
    'COMMIT;',
    '',
  ].join('\n')
}
