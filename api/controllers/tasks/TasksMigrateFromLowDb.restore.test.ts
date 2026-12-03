import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import archiver from 'archiver'
import type {Readable} from 'node:stream'
import {pipeline} from 'node:stream/promises'
import {afterEach, beforeEach, expect, it} from 'vitest'
import type {ApiDb} from '../../types/db'
import controller, {assertLowDbBackupReadable} from './TasksMigrateFromLowDb.controller'

let root = ''
let previousAppFolder: string | undefined
beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-lowdb-restore-'))
  previousAppFolder = process.app_folder
  process.app_folder = root
})
afterEach(() => {
  process.app_folder = previousAppFolder
  fs.rmSync(root, {recursive: true, force: true})
})

async function zip(file: string, entries: Record<string, string>) {
  const archive = archiver('zip')
  const done = pipeline(archive as unknown as Readable, fs.createWriteStream(file))
  for (const [name, content] of Object.entries(entries)) archive.append(content, {name})
  await Promise.all([archive.finalize(), done])
}

it('stops before touching the library when the old backup is incomplete', async () => {
  const library = path.join(root, 'library')
  fs.mkdirSync(path.join(library, 'meta'), {recursive: true})
  fs.writeFileSync(path.join(library, 'meta', 'tag.jpg'), 'tag picture')
  const archive = path.join(root, 'old.zip')
  await zip(archive, {'dbs.json': '{}', 'databases/dbv.json': '{"videos": [', 'databases/meta.json': '{}'})

  await expect(controller({path: library} as ApiDb).migrateFromLowDb(archive)).rejects.toThrow('databases/dbv.json')
  expect(fs.readFileSync(path.join(library, 'meta', 'tag.jpg'), 'utf8')).toBe('tag picture')
  expect(fs.existsSync(path.join(library, 'temp'))).toBe(false)
})

it('accepts an extracted backup only with every file the import reads', () => {
  const dir = path.join(root, 'extracted')
  fs.mkdirSync(path.join(dir, 'databases'), {recursive: true})
  for (const name of ['dbv', 'dbpl', 'dbm', 'meta']) fs.writeFileSync(path.join(dir, 'databases', `${name}.json`), '{}')
  expect(() => assertLowDbBackupReadable(dir)).toThrow('dbs.json')
  fs.writeFileSync(path.join(dir, 'dbs.json'), '{}')
  expect(() => assertLowDbBackupReadable(dir)).not.toThrow()
})
