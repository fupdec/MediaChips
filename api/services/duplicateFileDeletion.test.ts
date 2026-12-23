// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {access, link, mkdtemp, readdir, rm, symlink, writeFile} from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import {deleteDuplicateFile} from './duplicateFileDeletion'

let db: TestDb
let folder: string
const bytes = Buffer.alloc(2_500_000, 7)
const allow = () => true

beforeEach(async () => {
  db = createTestDb('duplicate-deletion')
  folder = await mkdtemp(path.join(os.tmpdir(), 'mediachips-duplicates-'))
})
afterEach(async () => {
  closeTestDb(db)
  await rm(folder, {recursive: true, force: true})
})

async function file(name: string, content: Buffer = bytes) {
  const filePath = path.join(folder, name)
  await writeFile(filePath, content)
  return filePath
}
const exists = (filePath: string) => access(filePath).then(() => true, () => false)
const addCard = (filePath: string) => createMediaRepository(db.drizzle)
  .create({path: filePath, name: 'Custom title', filesize: bytes.length})

describe('deleting a duplicate file', () => {
  it('deletes only the named copy', async () => {
    const [extra, kept] = [await file('extra.mp4'), await file('kept.mp4')]
    await deleteDuplicateFile(db, {path: extra, keepPath: kept}, allow)
    expect(await readdir(folder)).toEqual(['kept.mp4'])
  })

  it('never deletes both copies when requests name each other', async () => {
    const [a, b] = [await file('a.mp4'), await file('b.mp4')]
    const results = await Promise.allSettled([
      deleteDuplicateFile(db, {path: a, keepPath: b}, allow),
      deleteDuplicateFile(db, {path: b, keepPath: a}, allow),
    ])
    expect(results.map((result) => result.status)).toEqual(['fulfilled', 'rejected'])
    expect(await readdir(folder)).toEqual(['b.mp4'])
  })

  it('keeps a file that differs only in the middle', async () => {
    const changed = Buffer.from(bytes)
    changed[1_300_000] = 8
    const [extra, kept] = [await file('extra.mp4', changed), await file('kept.mp4')]
    await expect(deleteDuplicateFile(db, {path: extra, keepPath: kept}, allow))
      .rejects.toMatchObject({status: 409, body: {code: 'different'}})
    expect(await exists(extra)).toBe(true)
  })

  it.each([['hard link', link], ['symlink', symlink]])('keeps the only file behind a %s', async (_name, connect) => {
    const only = await file('only.mp4')
    const alias = path.join(folder, 'alias.mp4')
    await connect(only, alias)
    await expect(deleteDuplicateFile(db, {path: only, keepPath: alias}, allow))
      .rejects.toMatchObject({body: {code: 'same_file'}})
    expect(await exists(only)).toBe(true)
  })

  it('keeps a file when the copy that has to stay is gone', async () => {
    const extra = await file('extra.mp4')
    await expect(deleteDuplicateFile(db, {path: extra, keepPath: path.join(folder, 'gone.mp4')}, allow))
      .rejects.toMatchObject({status: 404, body: {code: 'missing'}})
    expect(await exists(extra)).toBe(true)
  })

  it('keeps a file used by a card and files outside the allowed folders', async () => {
    const [used, kept] = [await file('used.mp4'), await file('kept.mp4')]
    const isDeletable = vi.fn(() => false)
    await expect(deleteDuplicateFile(db, {path: kept, keepPath: used}, isDeletable))
      .rejects.toMatchObject({body: {code: 'protected'}})
    addCard(used)
    await expect(deleteDuplicateFile(db, {path: used, keepPath: kept}, allow))
      .rejects.toMatchObject({body: {code: 'in_library'}})
    expect((await readdir(folder)).sort()).toEqual(['kept.mp4', 'used.mp4'])
  })

  it('switches the card to the copy that stays before deleting its file', async () => {
    const [old, incoming] = [await file('old.mp4'), await file('incoming.mp4')]
    const card = addCard(old)
    await deleteDuplicateFile(db, {path: old, keepPath: incoming, mediaId: card.id}, allow)
    expect(createMediaRepository(db.drizzle).findById(card.id)).toMatchObject({path: incoming, name: 'Custom title'})
    expect(await readdir(folder)).toEqual(['incoming.mp4'])
  })

  it('keeps both files when the other copy already has its own card', async () => {
    const [first, second] = [await file('first.mp4'), await file('second.mp4')]
    const card = addCard(first)
    addCard(second)
    await expect(deleteDuplicateFile(db, {path: first, keepPath: second, mediaId: card.id}, allow)).rejects.toThrow()
    expect((await readdir(folder)).sort()).toEqual(['first.mp4', 'second.mp4'])
    expect(createMediaRepository(db.drizzle).findById(card.id)?.path).toBe(first)
  })
})
