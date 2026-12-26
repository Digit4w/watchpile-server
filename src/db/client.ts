import { existsSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import Database from 'better-sqlite3'
import { drizzle } from 'drizzle-orm/better-sqlite3'
import { migrate } from 'drizzle-orm/better-sqlite3/migrator'
import { env } from '../env.js'

const dbDir = dirname(env.WATCHPILE_DB_PATH)
if (!existsSync(dbDir)) {
  mkdirSync(dbDir, { recursive: true })
}

const sqlite = new Database(env.WATCHPILE_DB_PATH)
sqlite.pragma('journal_mode = WAL')

export const db = drizzle(sqlite)

// relativo ao próprio arquivo, não ao cwd do processo — cwd é previsível no
// Docker (WORKDIR fixo) mas não num app empacotado do Electron.
migrate(db, { migrationsFolder: join(import.meta.dirname, 'migrations') })

/**
 * **O `.db` tem que valer sozinho** — 25/12/2026.
 *
 * Em WAL, o que se escreve mora no `-wal` até alguém fazer checkpoint, e o
 * automático do SQLite só vem a cada mil páginas (~4 MB). Numa instalação
 * pequena ele nunca chega: medido no homelab, um `.db` de 4 KB sem tabela
 * nenhuma ao lado de um `-wal` de 2,7 MB com a biblioteca inteira. Quem parava
 * o servidor e copiava o `.db` — que é o que o README chama de backup — levava
 * um banco vazio, sem erro nenhum.
 *
 * São duas metades, e uma não cobre a outra:
 *
 * - **no boot**, logo depois das migrations, porque é o que recolhe o `-wal`
 *   deixado por um processo que foi MORTO e não teve chance de fechar
 * - **na saída**, porque fechar a última conexão faz o checkpoint e apaga o
 *   `-wal`
 */
sqlite.pragma('wal_checkpoint(TRUNCATE)')

/**
 * No evento `exit` e não nos sinais: ele é do processo, então vale igual para o
 * Node puro, para o Electron e para os scripts, sem este módulo saber em qual
 * está (brief, 3.4). O que ele NÃO cobre é sinal sem handler — esse mata o
 * processo sem emitir `exit`, e quem o trata é `src/index.ts`.
 *
 * `close()` é síncrono, que é a única coisa que cabe num handler de `exit`.
 */
process.once('exit', () => sqlite.close())
