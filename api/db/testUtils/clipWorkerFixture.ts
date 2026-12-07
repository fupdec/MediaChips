import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {transpileModule, ModuleKind, ScriptTarget} from 'typescript'

/** Minimal real worker build; clean-checkout tests do not depend on gitignored JS twins. */
export function createClipWorkerFixture() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-clip-worker-'))
  fs.symlinkSync(path.join(process.cwd(), 'node_modules'), path.join(root, 'node_modules'), 'junction')
  for (const file of ['workers/clipSearchWorker', 'services/clipEmbeddingMath']) {
    const output = path.join(root, `${file}.js`)
    fs.mkdirSync(path.dirname(output), {recursive: true})
    fs.writeFileSync(output, transpileModule(fs.readFileSync(path.join(process.cwd(), 'api', `${file}.ts`), 'utf8'), {
      compilerOptions: {module: ModuleKind.CommonJS, target: ScriptTarget.ES2022, esModuleInterop: true},
    }).outputText)
  }
  return {root, scriptPath: path.join(root, 'workers/clipSearchWorker.js'), dispose: () => fs.rmSync(root, {recursive: true, force: true})}
}
