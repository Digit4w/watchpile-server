import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    environment: 'node',
    // Estes sobem o servidor em Rust, e têm a configuração deles.
    exclude: [...configDefaults.exclude, 'test/rust/**'],
    env: {
      WATCHPILE_DB_PATH: ':memory:',
      // O cache de arte escreve em disco de verdade — não há ':memory:' pra
      // sistema de arquivos. Diretório próprio pra que o teste não encoste no
      // cache de quem está rodando o servidor na mesma máquina.
      WATCHPILE_ART_CACHE_PATH: './data/art-test',
      // O log também vai pra disco. Sem isto ele derivaria do banco, e
      // `dirname(':memory:')` é `.` — a suíte escreveria `./logs` na raiz do
      // repositório.
      WATCHPILE_LOG_PATH: './data/logs-test',
    },
    setupFiles: ['./test/setup.ts'],
  },
})
