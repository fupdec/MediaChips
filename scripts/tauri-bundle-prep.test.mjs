import assert from 'node:assert/strict'
import {mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import path from 'node:path'
import {test} from 'node:test'
import {isBundledMpvResource, stageMpvBundle} from './tauri-bundle-prep.mjs'

test('isBundledMpvResource keeps dylibs/dlls and drops Electron addon + README', () => {
  assert.equal(isBundledMpvResource('libmpv.2.dylib'), true)
  assert.equal(isBundledMpvResource('libavcodec.61.dylib'), true)
  assert.equal(isBundledMpvResource('libmpv-2.dll'), true)
  assert.equal(isBundledMpvResource('mpvview.node'), false)
  assert.equal(isBundledMpvResource('README.txt'), false)
  assert.equal(isBundledMpvResource(''), false)
})

test('stageMpvBundle copies eligible files only', () => {
  const root = mkdtempSync(path.join(tmpdir(), 'tauri-mpv-stage-'))
  const src = path.join(root, 'src')
  const dest = path.join(root, 'dest')
  mkdirSync(src)
  writeFileSync(path.join(src, 'libmpv.2.dylib'), 'dylib')
  writeFileSync(path.join(src, 'libfoo.dylib'), 'dep')
  writeFileSync(path.join(src, 'mpvview.node'), 'addon')
  writeFileSync(path.join(src, 'README.txt'), 'skip')
  mkdirSync(path.join(src, 'nested'))

  try {
    assert.equal(stageMpvBundle(src, dest), 2)
    assert.equal(readFileSync(path.join(dest, 'libmpv.2.dylib'), 'utf8'), 'dylib')
    assert.equal(readFileSync(path.join(dest, 'libfoo.dylib'), 'utf8'), 'dep')
    assert.throws(() => readFileSync(path.join(dest, 'mpvview.node')))
    assert.throws(() => readFileSync(path.join(dest, 'README.txt')))
  } finally {
    rmSync(root, {recursive: true, force: true})
  }
})
