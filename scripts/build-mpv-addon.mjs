// Builds native/mpv-view (the libmpv addon) with node-gyp on macOS and Windows.
// The addon uses N-API, so it does not have to be rebuilt per Electron version.
// On macOS it is built for arm64 and x64 and merged with lipo, so both app architectures get a
// working addon whatever the build machine is (the Apple Silicon CI runner builds the Intel app too).
import {spawnSync} from 'node:child_process'
import {copyFileSync, mkdtempSync, rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const addonFile = path.join(root, 'native', 'mpv-view', 'build', 'Release', 'mpvview.node')

function rebuild(arch) {
  const args = ['rebuild', '-C', 'native/mpv-view']
  // Reuse the headers of the installed Node instead of downloading them (not available on Windows,
  // where node-gyp fetches the matching node.lib itself).
  if (process.platform !== 'win32') args.push(`--nodedir=${path.dirname(path.dirname(process.execPath))}`)
  if (arch) args.push(`--arch=${arch}`)
  return spawnSync('node-gyp', args, {cwd: root, stdio: 'inherit', shell: true}).status ?? 1
}

if (process.platform !== 'darwin') process.exit(rebuild(null))

const tmp = mkdtempSync(path.join(tmpdir(), 'mpvview-'))
let code = 0
try {
  const slices = []
  for (const arch of ['arm64', 'x64']) {
    code = rebuild(arch)
    if (code !== 0) break
    const slice = path.join(tmp, `mpvview-${arch}.node`)
    copyFileSync(addonFile, slice)
    slices.push(slice)
  }
  if (code === 0) code = spawnSync('lipo', ['-create', ...slices, '-output', addonFile], {stdio: 'inherit'}).status ?? 1
} finally {
  rmSync(tmp, {recursive: true, force: true})
}
process.exit(code)
