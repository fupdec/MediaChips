#!/usr/bin/env node
// Opens the Tauri shell in dev with the same platform configs as `tauri:build`.
import {spawn} from 'child_process'
import {dirname, join} from 'path'
import {fileURLToPath} from 'url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const args = ['tauri', 'dev']

if (process.platform === 'darwin') {
  args.push('--config', 'src-tauri/tauri.macos.conf.json')
}

const child = spawn('npx', args, {cwd: root, stdio: 'inherit', shell: true})
child.on('exit', (code) => process.exit(code ?? 0))