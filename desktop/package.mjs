/**
 * O pacote do desktop em Rust para o sistema em que roda: `.dmg`, instalador do
 * Windows ou AppImage, em `desktop/target/package/`. Como usar está no README.
 *
 * Os nomes são os que o app em Electron já publicava. O `updates.asset.ts` de quem
 * tem ele instalado procura por eles, e é assim que essa pessoa chega a este app.
 */
import { spawnSync } from 'node:child_process'
import {
  chmodSync,
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { homedir } from 'node:os'
import { isAbsolute, join } from 'node:path'

const here = import.meta.dirname
const read = (path) => readFileSync(join(here, path), 'utf8')
const { version } = JSON.parse(read('../package.json'))
const out = join(here, 'target/package')

const kinds = {
  darwin: { format: 'dmg', name: `Watchpile-${version}-arm64.dmg` },
  win32: { format: 'nsis', name: `Watchpile.Setup.${version}.exe` },
  linux: { format: 'appimage', name: `Watchpile-${version}.AppImage` },
}
const made = {
  darwin: `Watchpile_${version}_aarch64.dmg`,
  win32: `Watchpile_${version}_x64-setup.exe`,
  linux: `watchpile_${version}_x86_64.AppImage`,
}
const kind = kinds[process.platform]
const arch = process.platform === 'darwin' ? 'arm64' : 'x64'
if (!kind || process.arch !== arch) {
  throw new Error(`no package for ${process.platform} ${process.arch}`)
}

const config = {
  name: 'watchpile',
  productName: 'Watchpile',
  version,
  identifier: 'com.digit4w.watchpile',
  publisher: 'Watchpile',
  description: 'Self-hosted media tracker',
  category: 'Utility',
  copyright: 'AGPL-3.0-only',
  formats: [kind.format],
  outDir: out,
  binariesDir: join(here, 'target/release'),
  binaries: [{ path: 'watchpile', main: true }],
  icons: ['icon.icns', 'icon.ico', 'icons/*.png'].map((icon) =>
    join(here, '../build', icon),
  ),
  // O client web viaja junto, para quem abre de outro aparelho.
  resources: [{ src: join(here, '../../client/dist'), target: 'client-dist' }],
  macos: {
    minimumSystemVersion: '11.0',
    // Sem conta de desenvolvedor. O `-` só faz o sistema aceitar o binário.
    signingIdentity: '-',
  },
  nsis: {
    installMode: 'currentUser',
    preinstallSection: read('installer.nsi'),
  },
}

function run(command, args, cwd = here) {
  console.log(`$ ${command} ${args[0]}`)
  // Fora do CI o `.dmg` pediria ao Finder para arrumar a janela, e trava sem alguém
  // para permitir.
  const env = { ...process.env, CI: 'true' }
  const { status, error } = spawnSync(command, args, {
    cwd,
    env,
    stdio: 'inherit',
  })
  if (error) throw error
  if (status !== 0) process.exit(status ?? 1)
}

// O `cargo-packager` 0.11.8 grava o `AppRun` no cache com modo 0764, que vira 0744 ao
// copiar, e o `appimagetool` atual recusa empacotar sem permissão de execução para todos.
// Baixar antes com 0755 faz ele reaproveitar o arquivo pronto.
async function ensureAppRun() {
  const xdg = process.env.XDG_CACHE_HOME
  const cache = xdg && isAbsolute(xdg) ? xdg : join(homedir(), '.cache')
  const dir = join(cache, '.cargo-packager', 'AppImage')
  const file = join(dir, 'AppRun-x86_64')
  if (!existsSync(file)) {
    const url =
      'https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64'
    const res = await fetch(url)
    if (!res.ok) {
      throw new Error(`failed to download AppRun (${res.status})`)
    }
    mkdirSync(dir, { recursive: true })
    const part = `${file}.part`
    writeFileSync(part, Buffer.from(await res.arrayBuffer()))
    chmodSync(part, 0o755)
    renameSync(part, file)
  } else {
    chmodSync(file, 0o755)
  }
}

run('bun', ['run', 'build'], join(here, '../../client'))
run('cargo', ['build', '--release', '--locked'])
rmSync(out, { recursive: true, force: true })
if (process.platform === 'linux') {
  await ensureAppRun()
}
run('cargo', ['packager', '--config', JSON.stringify(config)])
renameSync(join(out, made[process.platform]), join(out, kind.name))
console.log(join(out, kind.name))
