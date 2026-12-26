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
  // Mexem na memória do processo do Node. `test/rust/network.test.ts` reinicia o
  // servidor de verdade.
  'reports a closed default where the control IS offered',
  'says the environment is what fixed the address',
  'saves, and says the change is waiting for a restart',
  'keeps the choice for the next read',
  // Fingem um servidor que caiu, ou param o import no meio, contando com o tempo
  // de um processo só. `test/rust/import.test.ts` faz as duas coisas de verdade.
  'fecha o ZUMBI na leitura',
  'pede a parada, e o job termina como',
  // Mudam o ambiente do processo do Node. O `credentials.rs` prova a mesma ordem.
  'env vence o que está no banco',
  // Contam as consultas do Node ao banco.
  'resolves the whole list without asking once per row',
  // Chamam as funções do Node direto, sem passar pela API. `cargo test` e
  // `test/rust/providers.test.ts` provam o mesmo do lado de cá.
  'respeita o limitador, e o cache passa por cima dele',
  'a CREDENCIAL não entra na chave',
  'a mesma consulta em outra ordem é a MESMA entrada',
  'a chave guardada vence a embutida',
  'literal embutido vazio degrada',
  'deriva o nome da env var',
  'o prazo de resposta',
  'o corpo do pedido',
  'a auth por client-credentials',
  'o alcance do catch de rede',
  'a semeadura',
  // Chamam a consulta do Node direto. `test/rust/updates.test.ts` faz a daqui.
  'picks the newest by VERSION, not the first in the list',
  'ignores drafts',
  'stamps the date even when the network fails',
  // Instala a atualização, que é do desktop. Ele ainda não existe em Rust.
  'says whether this install can apply one, so the screen does not guess',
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
      // Os testes esperam o import dando voltas no event loop, que é onde ele roda
      // no Node. Aqui ele roda em outro processo, e uma volta precisa durar alguma
      // coisa. Só no arquivo do teste: o `fetch` do Node usa a mesma função.
      transform: (code, id) =>
        /\/src\/.*\.test\.ts$/.test(id)
          ? `const setImmediate = (next) => setTimeout(next, 20);${code}`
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
      'src/features/entries/**/*.test.ts',
      'src/features/home-widgets/**/*.test.ts',
      'src/features/media-types/**/*.test.ts',
      'src/features/preferences/**/*.test.ts',
      'src/features/providers/**/*.test.ts',
      'src/features/search/**/*.test.ts',
      'src/features/titles/**/*.test.ts',
      'src/features/updates/**/*.test.ts',
      'src/features/art/art.test.ts',
      'src/features/notifications/**/*.test.ts',
      'src/features/network/**/*.test.ts',
      'src/features/logs/**/*.test.ts',
      'src/features/storage/**/*.test.ts',
      'src/features/export/**/*.test.ts',
      'src/features/import/import.test.ts',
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
