/** @vitest-environment node */
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {installChangeHistory} from '../db/changeHistory'
import {closeTestDb, createTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {LibraryActionPreviewRequestSchema, type LibraryActionPreviewRequest} from '../../shared/libraryActions'
import {listHistory, restoreHistory} from './changeHistory'
import {applyLibraryAction, previewLibraryAction} from './libraryActions'

let db: TestDb
let dir: string
const at = "'2026-01-01','2026-01-01'"
const preview = (scope: Partial<LibraryActionPreviewRequest['scope']>, steps: LibraryActionPreviewRequest['steps'] = []) => {
  const body = LibraryActionPreviewRequestSchema.parse({scope: {mediaTypeId: 1, ...scope}, steps})
  return previewLibraryAction(db, body.scope, body.steps)
}
const row = (id: number) => db.sqlite.prepare('SELECT rating, favorite FROM media WHERE id=?').get(id)
const tagsOf = (id: number) => (db.sqlite.prepare('SELECT tagId FROM tagsInMedia WHERE mediaId=? ORDER BY tagId').all(id) as Array<{tagId: number}>).map((link) => link.tagId)

beforeEach(() => {
  db = createTestDb('library-actions')
  installChangeHistory(db.sqlite)
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-actions-'))
  fs.mkdirSync(path.join(dir, 'Ada Stone'))
  db.sqlite.exec(`
    INSERT INTO mediaTypes (id, name, type, createdAt, updatedAt) VALUES (1, 'Videos', 'video', ${at}), (2, 'Images', 'image', ${at});
    INSERT INTO meta (id, name, type, createdAt, updatedAt) VALUES (1, 'People', 'array', ${at}), (2, 'Note', 'string', ${at});
    INSERT INTO tags (id, name, synonyms, metaId, createdAt, updatedAt) VALUES
      (1, 'Ada Stone', 'Addie', 1, ${at}), (2, 'Bob', NULL, 1, ${at});
  `)
  const insert = db.sqlite.prepare(`INSERT INTO media (id, path, name, rating, favorite, mediaTypeId, mediaCreatedAt, createdAt, updatedAt)
    VALUES (?, ?, ?, ?, 0, ?, '2024-05-06', ${at})`)
  const file = (name: string) => { const target = path.join(dir, name); fs.writeFileSync(target, name); return target }
  insert.run(1, file('Ada Stone/one.mp4'), 'one', 0, 1)
  insert.run(2, file('two with Bob.mp4'), 'two with Bob', 4.5, 1)
  insert.run(3, 'nas://box/Ada%20Stone/three.mp4', 'three', 5, 1)
  insert.run(4, file('photo.jpg'), 'photo', 0, 2)
  db.sqlite.exec('INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (3, 1, 1)')
})
afterEach(() => { closeTestDb(db); fs.rmSync(dir, {recursive: true, force: true}) })

describe('scope', () => {
  it('combines conditions, text and a selection within one media type', async () => {
    expect(await preview({})).toMatchObject({matched: 3, total: 3})
    expect(await preview({filters: [{param: 'rating', type: 'number', cond: '>=', val: 4}]})).toMatchObject({matched: 2})
    expect(await preview({filters: [{param: 1, type: 'array', cond: 'is null', val: null}], ids: [1, 3]})).toMatchObject({matched: 1})
    expect(await preview({text: 'ада стон'})).toMatchObject({matched: 1, searchedFor: 'Ada Stone', items: [{id: 3}]})
    expect(await preview({text: 'nobody'})).toMatchObject({matched: 0, id: null})
  })
  it('hands the found cards over for showing, a playlist or Trash', async () => {
    const shown = await preview({text: 'bob'})
    expect(await applyLibraryAction(db, shown.id!)).toEqual({kind: 'cards', action: 'show', ids: [2]})
    const trash = await preview({text: 'bob'}, [{kind: 'trash'}])
    expect(await applyLibraryAction(db, trash.id!)).toEqual({kind: 'cards', action: 'trash', ids: [2]})
    await expect(preview({}, [{kind: 'trash'}])).rejects.toThrow('at least one condition')
  })
})

describe('card data', () => {
  it('applies several steps once, as one undoable change', async () => {
    const result = await preview({}, [
      {kind: 'field', field: 'favorite', editType: 2, value: true},
      {kind: 'rating_shift', delta: 0.5},
      {kind: 'meta', metaId: 1, editType: 3, value: [2]},
      {kind: 'meta', metaId: 2, editType: 2, value: 'seen'},
    ])
    expect(result).toMatchObject({matched: 3, total: 3})
    expect(row(1)).toEqual({rating: 0, favorite: 0})
    expect(await applyLibraryAction(db, result.id!)).toEqual({kind: 'applied', updated: 3})
    expect([row(1), row(2), row(3)]).toEqual([{rating: 0.5, favorite: 1}, {rating: 5, favorite: 1}, {rating: 5, favorite: 1}])
    expect([tagsOf(1), tagsOf(3)]).toEqual([[2], [1, 2]])
    await expect(applyLibraryAction(db, result.id!)).rejects.toMatchObject({status: 409})

    const history = listHistory(db.sqlite, 10, 0).items
    restoreHistory(db.sqlite, history[0].id)
    expect(row(2)).toEqual({rating: 4.5, favorite: 0})
    expect(tagsOf(3)).toEqual([1])
  })
  it('counts only the cards that change', async () => {
    expect(await preview({}, [{kind: 'meta', metaId: 1, editType: 3, value: [1]}])).toMatchObject({total: 2, skipped: {unchanged: 1}})
    expect(await preview({}, [{kind: 'meta', metaId: 1, editType: 1}])).toMatchObject({total: 1})
    expect(await preview({}, [{kind: 'field', field: 'favorite', editType: 1}])).toMatchObject({id: null, total: 0})
  })
  it('takes tags from the file name and from folders, also remote ones', async () => {
    expect(await preview({}, [{kind: 'tags_from', source: 'name'}])).toMatchObject({total: 1, items: [{id: 2, to: 'Bob'}]})
    const folders = await preview({}, [{kind: 'tags_from', source: 'folder', metaId: 1}])
    expect(folders).toMatchObject({total: 1, items: [{id: 1, to: 'Ada Stone'}]})
    await applyLibraryAction(db, folders.id!)
    expect(tagsOf(1)).toEqual([1])
  })
  it('rejects values that make no sense', async () => {
    await expect(preview({}, [{kind: 'meta', metaId: 1, editType: 3, value: []}])).rejects.toThrow('at least one tag')
    await expect(preview({}, [{kind: 'meta', metaId: 1, editType: 3, value: [99]}])).rejects.toMatchObject({status: 409})
    await expect(preview({}, [{kind: 'meta', metaId: 9, editType: 1}])).rejects.toMatchObject({status: 404})
    await expect(preview({}, [{kind: 'trash'}, {kind: 'rating_shift', delta: 1}])).rejects.toThrow('cannot be combined')
  })
})

describe('files', () => {
  it('renames by a template and skips remote files and taken names', async () => {
    const result = await preview({}, [{kind: 'rename', mode: 'template', template: '{year} {name}'}])
    expect(result).toMatchObject({matched: 3, total: 2, skipped: {remote: 1}})
    expect(result.items.map((item) => item.to).sort()).toEqual(['2024 one.mp4', '2024 two with Bob.mp4'])
    expect(await applyLibraryAction(db, result.id!)).toMatchObject({kind: 'files', operations: [{kind: 'rename', conflict: 'fail'}, {kind: 'rename'}]})

    fs.writeFileSync(path.join(dir, 'taken.mp4'), '')
    expect(await preview({text: 'bob'}, [{kind: 'rename', mode: 'template', template: 'taken'}])).toMatchObject({id: null, skipped: {exists: 1}})
  })
  it('moves into subfolders made of card data and stays inside the chosen folder', async () => {
    db.sqlite.exec('INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (2, 2, 1)')
    const result = await preview({text: 'bob'}, [{kind: 'move', folder: dir, subfolders: '{tags:People}/../{year}'}])
    const target = path.join(dir, 'Bob', '2024', 'two with Bob.mp4')
    expect(result.items).toEqual([{id: 2, name: 'two with Bob.mp4', to: target}])
    expect(await applyLibraryAction(db, result.id!)).toMatchObject({operations: [
      {kind: 'move', target: {key: target}, organize: {root: dir, source: path.join(dir, 'two with Bob.mp4')}},
    ]})
    await expect(preview({}, [{kind: 'move', folder: path.join(dir, 'none')}])).rejects.toThrow('does not exist')
  })
})
