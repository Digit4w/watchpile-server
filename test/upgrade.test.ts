import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import Database from 'better-sqlite3'
import { readMigrationFiles } from 'drizzle-orm/migrator'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import openapi from '../openapi.json' with { type: 'json' }
import packageJson from '../package.json' with { type: 'json' }
import { db } from '../src/db/client.js'
import { type ServerProcess, startServerProcess } from './server-process.js'

/**
 * **Quem já tem biblioteca consegue abrir a versão nova sem perder nada.**
 *
 * Cada arquivo de `test/upgrade/` é o banco que uma versão publicada deixou,
 * gravado pelo código DAQUELA versão (`scripts/upgrade-fixture.ts`). O teste
 * entrega esse banco ao servidor de hoje, num processo de verdade, e confere o
 * que sobrou. Pular uma release é o caso normal aqui, não o especial: todo
 * banco vai direto da versão dele para a atual.
 *
 * Se uma migration nova derrubar uma asserção daqui DE PROPÓSITO (coluna que
 * saiu, valor que mudou), a exceção se escreve neste arquivo, com o motivo. O
 * banco congelado não se mexe.
 */
type Row = Record<string, unknown>

const FIXTURES = join(import.meta.dirname, 'upgrade')
const versions = readdirSync(FIXTURES)
  .map((file) => file.replace(/^v|\.sql$/g, ''))
  .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
const latest = versions.at(-1) ?? ''

const migrations = readMigrationFiles({
  migrationsFolder: './src/db/migrations',
}).map((migration) => migration.hash)

/** O banco de quem instala hoje: a suíte já migrou um do zero. */
const fresh = db.$client

/**
 * Vocabulário e receitas de provedor: nascem de migration e são corrigidos por
 * migration, então o certo é acompanhar o banco novo, e não ficar parado.
 */
const CATALOG = [
  'providers',
  'media_types',
  'media_type_names',
  'media_type_providers',
]
/** Menos estes, que o admin do banco congelado editou, ou criou. */
const EDITED_TYPES = "('anime', 'game', 'podcast')"

const read = (source: Database.Database, sql: string) =>
  source.prepare(sql).all() as Row[]

function load(version: string, path = ':memory:') {
  const database = new Database(path)
  database.exec(readFileSync(join(FIXTURES, `v${version}.sql`), 'utf8'))
  return database
}

const applied = (source: Database.Database) =>
  source
    .prepare('SELECT hash FROM __drizzle_migrations ORDER BY created_at')
    .pluck()
    .all()

const schemaOf = (source: Database.Database) =>
  read(
    source,
    `SELECT type, name, sql FROM sqlite_master
      WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name`,
  )

/** As linhas de `table`, só com as colunas que ela já tinha na versão antiga. */
function rowsOf(
  source: Database.Database,
  before: Database.Database,
  table: string,
  where = '1',
) {
  const columns = (before.pragma(`table_info(${table})`) as { name: string }[])
    .map((column) => `"${column.name}"`)
    .join(', ')
  return read(
    source,
    `SELECT ${columns} FROM ${table} WHERE ${where} ORDER BY rowid`,
  )
}

/**
 * O catálogo que ninguém editou, sem o que é legítimo variar entre duas
 * instalações: id, data, e a chave e as opções que são do admin.
 */
function untouchedCatalog(source: Database.Database) {
  const omit = (rows: Row[], ...keys: string[]) =>
    rows.map((row) =>
      Object.fromEntries(
        Object.entries(row).filter(([key]) => !keys.includes(key)),
      ),
    )
  return {
    providers: omit(
      read(source, 'SELECT * FROM providers ORDER BY slug'),
      'id',
      'created_at',
      'updated_at',
      'credential_values',
      'option_values',
    ),
    types: omit(
      read(
        source,
        `SELECT * FROM media_types
          WHERE slug NOT IN ${EDITED_TYPES} ORDER BY slug`,
      ),
      'id',
      'created_at',
      'updated_at',
    ),
    names: read(
      source,
      `SELECT t.slug, n.locale, n.name, n.plural, n.progress_unit
         FROM media_type_names n JOIN media_types t ON t.id = n.media_type_id
        WHERE t.slug NOT IN ${EDITED_TYPES} ORDER BY t.slug, n.locale`,
    ),
    // A receita de `anime` e `game` continua sendo nossa: o admin editou o
    // tipo, não ela. Só a do tipo que ele criou é dele.
    recipes: read(
      source,
      `SELECT * FROM media_type_providers WHERE media_type_slug <> 'podcast'
        ORDER BY media_type_slug, provider_slug`,
    ),
  }
}

let dir: string
let server: ServerProcess | undefined
const dbPath = () => join(dir, 'watchpile.db')

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'watchpile-upgrade-'))
})

afterEach(async () => {
  await server?.stop('SIGKILL')
  server = undefined
  rmSync(dir, { recursive: true, force: true })
})

describe.each(versions)('banco deixado pela v%s', (version) => {
  it('foi feito com migrations que ninguém reescreveu depois', () => {
    const hashes = applied(load(version))
    // Migration publicada não roda de novo em quem já a aplicou: editá-la dá
    // um esquema para quem instala e outro para quem atualiza.
    expect(hashes).toEqual(migrations.slice(0, hashes.length))
  })

  it('abre na versão atual sem perder nada', async () => {
    const before = load(version)
    load(version, dbPath()).close()
    server = await startServerProcess(dir)
    const after = new Database(dbPath(), { readonly: true })

    expect(applied(after)).toEqual(migrations)
    expect(after.pragma('integrity_check', { simple: true })).toBe('ok')
    expect(after.pragma('foreign_key_check')).toEqual([])
    expect(schemaOf(after)).toEqual(schemaOf(fresh))

    const content = schemaOf(before)
      .filter((object) => object.type === 'table')
      .map((object) => String(object.name))
      .filter((name) => name !== '__drizzle_migrations')
      .filter((name) => !CATALOG.includes(name))
    for (const table of content) {
      const rows = rowsOf(before, before, table)
      expect(rows, `${table} vazia não prova nada`).not.toEqual([])
      expect(rowsOf(after, before, table), table).toEqual(rows)
    }

    const choices = [
      ['media_types', `slug IN ${EDITED_TYPES}`],
      [
        'media_type_names',
        `media_type_id IN (SELECT id FROM media_types WHERE slug IN ${EDITED_TYPES})`,
      ],
      ['media_type_providers', "media_type_slug = 'podcast'"],
    ] as const
    for (const [table, where] of choices) {
      expect(rowsOf(after, before, table, where), table).toEqual(
        rowsOf(before, before, table, where),
      )
    }
    const credentials =
      'SELECT slug, credential_values, option_values FROM providers ORDER BY slug'
    expect(read(after, credentials)).toEqual(read(before, credentials))

    expect(untouchedCatalog(after)).toEqual(untouchedCatalog(fresh))
    before.close()
    after.close()
  }, 20_000)

  it('continua servindo a biblioteca pela API', async () => {
    load(version, dbPath()).close()
    server = await startServerProcess(dir)
    const url = server.url

    const login = await fetch(`${url}/api/auth/login`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ username: 'ana', password: 'senha-inventada' }),
    })
    expect(login.status).toBe(200)
    const headers = {
      cookie: login.headers.get('set-cookie')?.split(';')[0] ?? '',
      'content-type': 'application/json',
    }

    // Toda leitura que não pede parâmetro. É o que acha o JSON gravado por uma
    // versão antiga num formato que a de hoje não sabe mais ler.
    const reads = Object.entries(openapi.paths)
      .filter(([path, methods]) => 'get' in methods && !path.includes('{'))
      .map(([path]) => path)
      // A busca pede o termo, e responderia da rede.
      .filter((path) => path !== '/api/search')
    const statuses: Record<string, number> = {}
    for (const path of reads) {
      statuses[path] = (await fetch(`${url}${path}`, { headers })).status
    }
    expect(
      Object.entries(statuses).filter(([, status]) => status !== 200),
    ).toEqual([])

    const library = await fetch(`${url}/api/entries?sort=title`, { headers })
    const entries = (await library.json()) as { title: string }[]
    expect(entries.map((entry) => entry.title)).toEqual([
      'Casa de Sal',
      'Faróis do Sul',
      'O Relojoeiro',
      'Porto Baixo',
      'Rádio Quintal',
      'Sem Fonte',
      'Um Trem às Seis',
      'Vento de Papel',
    ])

    // E continua escrevendo: 10 da versão antiga, mais 1 de agora.
    const progress = await fetch(`${url}/api/entries/1/progress`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ delta: 1 }),
    })
    expect(await progress.json()).toMatchObject({ id: 1, progress: 11 })
  }, 20_000)

  /**
   * O wizard deixa apagar os tipos que a pessoa não quer, e migration que
   * escreve num tipo que não está lá esbarra na chave estrangeira. O servidor
   * não sobe, que é a pior forma de falhar.
   */
  it('abre numa instalação que só manteve um tipo', async () => {
    const before = load(version, dbPath())
    before.exec(`
      PRAGMA foreign_keys = ON;
      DELETE FROM entries;
      DELETE FROM art_cache;
      DELETE FROM title_snapshots;
      DELETE FROM media_types WHERE slug <> 'manga';
    `)
    before.close()

    server = await startServerProcess(dir)

    const after = new Database(dbPath(), { readonly: true })
    expect(applied(after)).toEqual(migrations)
    expect(after.pragma('foreign_key_check')).toEqual([])
    expect(read(after, 'SELECT slug FROM media_types')).toEqual([
      { slug: 'manga' },
    ])
    after.close()
  }, 20_000)
})

/**
 * O que obriga a congelar o próximo: ao cortar uma versão com migration nova,
 * o `package.json` sobe e isto fica vermelho até alguém rodar
 * `bun run db:fixture`. Versão sem migration nova não precisa de arquivo.
 */
it('a versão atual está coberta por um banco congelado', () => {
  if (latest === packageJson.version) return

  expect(
    applied(load(latest)),
    `rode \`bun run db:fixture\` para congelar a v${packageJson.version}`,
  ).toEqual(migrations)
})
