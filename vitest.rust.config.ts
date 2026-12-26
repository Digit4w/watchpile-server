import { join } from 'node:path'
import { defineConfig } from 'vitest/config'

/**
 * Os testes de HTTP do servidor Node, sem uma linha mudada, rodando contra o
 * servidor em Rust. É o que diz que a API continua sendo a mesma.
 *
 * `../app.js` vira `test/rust/app.ts`, que sobe o binário num processo e manda
 * as requisições para ele. O `db` que os testes usam para preparar e conferir
 * continua sendo o do Node, aberto no MESMO arquivo.
 *
 * `include` cresce uma feature por vez, e a reescrita termina quando ele for
 * igual ao do `vitest.config.ts`.
 */
/** O que não roda contra o binário, e quem prova a mesma coisa. */
const NOT_HERE = [
  // Leem rota que ainda não foi portada.
  'continua servindo a biblioteca pela API',
  'exporta e importa de volta sem mudar nada',
  // Espia o `fetch` do próprio processo. O aquecimento de arte entra junto com
  // os provedores, com teste em Rust.
  'cria dispara a busca sem segurar o 201',
  // Mexem na memória do processo do Node. `test/rust/network.test.ts` reinicia o
  // servidor de verdade.
  'reports a closed default where the control IS offered',
  'says the environment is what fixed the address',
  'saves, and says the change is waiting for a restart',
  'keeps the choice for the next read',
]

const exe = process.platform === 'win32' ? '.exe' : ''

export default defineConfig({
  plugins: [
    {
      name: 'rust-server',
      enforce: 'pre',
      resolveId: (id) =>
        /^\.\.?\/.*\bapp\.js$/.test(id)
          ? join(import.meta.dirname, 'test/rust/app.ts')
          : null,
    },
  ],
  test: {
    environment: 'node',
    include: [
      'test/rust/**/*.test.ts',
      'test/health.test.ts',
      'test/shutdown.test.ts',
      'test/upgrade.test.ts',
      'src/routes/meta.test.ts',
      'src/features/auth/**/*.test.ts',
      'src/features/setup/**/*.test.ts',
      'src/features/piles/**/*.test.ts',
      'src/features/entries/entries.test.ts',
      'src/features/home-widgets/**/*.test.ts',
      'src/features/media-types/**/*.test.ts',
      'src/features/preferences/**/*.test.ts',
      'src/features/notifications/**/*.test.ts',
      'src/features/network/**/*.test.ts',
      'src/features/logs/**/*.test.ts',
      'src/features/storage/**/*.test.ts',
      'src/features/export/**/*.test.ts',
    ],
    testNamePattern: new RegExp(`^(?!.*(${NOT_HERE.join('|')}))`),
    env: {
      WATCHPILE_SERVER_BIN: join(
        import.meta.dirname,
        `rust/target/debug/watchpile-server${exe}`,
      ),
    },
    setupFiles: ['./test/rust/setup.ts'],
  },
})
