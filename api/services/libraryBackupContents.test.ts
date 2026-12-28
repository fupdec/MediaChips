import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import archiver from 'archiver'
import {afterEach, expect, it} from 'vitest'
import {isDatabaseOnlyBackup} from './libraryBackupContents'

const dirs: string[] = []
afterEach(() => { for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true}) })

async function makeArchive(entries: string[], options: {forceZip64?: boolean; comment?: string} = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-backup-contents-'))
  dirs.push(dir)
  const file = path.join(dir, 'backup.zip')
  await new Promise<void>((resolve, reject) => {
    const output = fs.createWriteStream(file)
    const archive = archiver('zip', options)
    output.on('close', resolve)
    output.on('error', reject)
    archive.on('error', reject)
    archive.pipe(output)
    for (const name of entries) archive.append('content', {name})
    void archive.finalize()
  })
  return file
}

it.each([
  {},
  {forceZip64: true},
  {comment: 'saved library'},
  {forceZip64: true, comment: 'saved library'},
])('detects database-only archives with options %j', async (options) => {
  expect(isDatabaseOnlyBackup(await makeArchive(['db.sqlite'], options))).toBe(true)
  expect(isDatabaseOnlyBackup(await makeArchive(['db.sqlite', 'meta/image'], options))).toBe(false)
})

it('does not mark other or unreadable archives as database-only', async () => {
  expect(isDatabaseOnlyBackup(await makeArchive(['dbs.json']))).toBe(false)
  expect(isDatabaseOnlyBackup(await makeArchive([]))).toBe(false)
  const file = await makeArchive(['db.sqlite'])
  fs.writeFileSync(file, 'broken')
  expect(isDatabaseOnlyBackup(file)).toBe(false)
  expect(isDatabaseOnlyBackup(path.dirname(file))).toBe(false)
  expect(isDatabaseOnlyBackup(file + '.missing')).toBe(false)
})
