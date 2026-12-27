/** @vitest-environment node */
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {ModuleKind, ScriptTarget, transpileModule} from 'typescript'
import {afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi} from 'vitest'
import type {ApiDb} from '../types/db'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {
  png, rar4Archive, rar5Archive, sevenZipArchive, tarArchive, zipArchive, type FixtureFile,
} from '../db/testUtils/comicFixtures'
import {createComicService} from './comics'
import {createComicUnpackRunner} from './comicUnpackRunner'
import {searchMediaByContent} from './globalSearch'

const red = png(255, 0, 0)
const green = png(0, 255, 0)
const blue = png(0, 0, 255)
const info = (body: string): FixtureFile => ({name: 'ComicInfo.xml', data: Buffer.from(`<ComicInfo>${body}</ComicInfo>`)})
const pages: FixtureFile[] = [
  {name: 'ch10/1.png', data: blue},
  {name: 'ch2/10.png', data: green},
  {name: 'ch2/2.png', data: red},
  {name: '__MACOSX/ch2/._2.png', data: Buffer.from('junk')},
  {name: 'readme.txt', data: Buffer.from('hello')},
]

let workerRoot: string
let runner: ReturnType<typeof createComicUnpackRunner>
let root: string
let fixture: TestDb
let db: ApiDb
let service: ReturnType<typeof createComicService>

beforeAll(() => {
  // A clean checkout has no emitted JS, so the real worker is compiled into a temp tree.
  workerRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-comic-worker-'))
  for (const file of ['workers/comicArchiveWorker', 'services/comicUnpack', 'services/comicPages', 'services/comicInfo']) {
    const output = path.join(workerRoot, `${file}.js`)
    fs.mkdirSync(path.dirname(output), {recursive: true})
    fs.writeFileSync(output, transpileModule(fs.readFileSync(path.join(process.cwd(), 'api', `${file}.ts`), 'utf8'), {
      compilerOptions: {module: ModuleKind.CommonJS, target: ScriptTarget.ES2022, esModuleInterop: true},
    }).outputText)
  }
  fs.symlinkSync(path.join(process.cwd(), 'node_modules'), path.join(workerRoot, 'node_modules'), 'junction')
  runner = createComicUnpackRunner({scriptPath: path.join(workerRoot, 'workers/comicArchiveWorker.js')})
})
afterAll(() => fs.rmSync(workerRoot, {recursive: true, force: true}))

beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-comics-'))
  fixture = createTestDb('comics')
  db = {sqlite: fixture.sqlite, drizzle: fixture.drizzle, path: path.join(root, 'library')} as ApiDb
  service = createComicService({runner})
})
afterEach(() => {
  closeTestDb(fixture)
  fs.rmSync(root, {recursive: true, force: true})
})

function addComic(id: number, name: string, data: Buffer) {
  const file = path.join(root, name)
  fs.writeFileSync(file, data)
  fixture.sqlite.prepare("INSERT INTO media(id,path,name,createdAt,updatedAt) VALUES (?,?,?,'2026','2026')").run(id, file, name)
  return file
}

const cover = (id: number) => path.join(root, 'library/media/comics/thumbs', `${id}.jpg`)

async function readAll(id: number, count: number) {
  const result: Buffer[] = []
  for (let page = 0; page < count; page += 1) result.push((await service.page(db, id, page)).data)
  return result
}

describe('comics', () => {
  it.each([
    ['zip', 'book.cbz', zipArchive],
    ['zip', 'renamed.cbr', zipArchive],
    ['tar', 'book.cbt', tarArchive],
    ['rar', 'four.cbr', rar4Archive],
    ['rar', 'five.cbr', rar5Archive],
  ])('reads %s comics (%s) in reading order', async (format, name, build) => {
    addComic(1, name, build([...pages, info('<Series>Saga</Series><Number>3</Number><Manga>YesAndRightToLeft</Manga>')]))
    const details = await service.details(db, 1)
    expect(details).toMatchObject({format, pageCount: 3, series: 'Saga', number: '3', direction: 'rtl', currentPage: 0})
    expect(fs.existsSync(cover(1))).toBe(true)
    expect(await readAll(1, 3)).toEqual([red, green, blue])
    expect((await service.page(db, 1, 0)).mime).toBe('image/png')
    await expect(service.page(db, 1, 3)).rejects.toMatchObject({code: 'comic_page_missing'})
  })

  it('reads compressed 7z comics', async () => {
    addComic(1, 'book.cb7', sevenZipArchive)
    expect(await service.details(db, 1)).toMatchObject({format: '7z', pageCount: 3, series: 'Seven', number: '7'})
    const read = await readAll(1, 3)
    // 1.png, 2.png, 10.png are different images: natural order, not "1, 10, 2".
    expect(new Set(read.map((page) => page.toString('hex'))).size).toBe(3)
    expect(fs.readdirSync(path.join(root, 'library/comic_cache'))).toHaveLength(1)
  })

  it('uses the page marked as the front cover', async () => {
    addComic(1, 'a.cbz', zipArchive([...pages, info('<Pages><Page Image="2" Type="FrontCover"/></Pages>')]))
    addComic(2, 'b.cbr', rar5Archive([...pages, info('<Pages><Page Image="99" Type="FrontCover"/></Pages>')]))
    expect((await service.details(db, 1)).coverPage).toBe(2)
    expect((await service.details(db, 2)).coverPage).toBe(0)
  })

  it('keeps names in unknown encodings apart and long TAR names whole', async () => {
    const long = `${'д'.repeat(80)}/`
    for (const [id, build] of [[1, zipArchive], [2, tarArchive]] as const) {
      addComic(id, `${id}.cbz`, build([{name: `${long}б.png`, data: green}, {name: `${long}а.png`, data: red}]))
      expect((await service.details(db, id)).pageCount).toBe(2)
      expect(await readAll(id, 2)).toEqual([red, green])
    }
  })

  it('reads RAR comics with non-Latin names in archive order', async () => {
    addComic(1, 'a.cbr', rar5Archive([{name: 'глава/а.png', data: red}, {name: 'глава/б.png', data: green}, {name: 'глава/о.txt', data: Buffer.from('x')}]))
    expect((await service.details(db, 1)).pageCount).toBe(2)
    expect(await readAll(1, 2)).toEqual([red, green])
  })

  it.each([
    ['comic_unsupported', Buffer.from('%PDF-1.7 not an archive')],
    ['comic_empty', zipArchive([{name: 'readme.txt', data: Buffer.from('x')}])],
    ['comic_empty', rar5Archive([{name: 'readme.txt', data: Buffer.from('x')}])],
    ['comic_encrypted', zipArchive([{name: '1.png', data: red, encrypted: true}])],
    ['comic_encrypted', rar4Archive([{name: '1.png', data: red, encrypted: true}])],
    ['comic_damaged', zipArchive(pages).subarray(0, 200)],
    ['comic_damaged', rar5Archive(pages).subarray(0, 120)],
  ])('explains why a file cannot be opened: %s', async (code, data) => {
    addComic(1, 'bad.cbz', data)
    await expect(service.details(db, 1)).rejects.toMatchObject({code})
    expect(fs.existsSync(cover(1))).toBe(false)
  })

  it('keeps progress and view choices when the file changes', async () => {
    const file = addComic(1, 'a.cbz', zipArchive(pages))
    const before = await service.details(db, 1)
    service.saveView(db, 1, {direction: 'rtl', layout: 'double'})
    expect(service.saveProgress(db, 1, {page: 1})).toMatchObject({currentPage: 1, finished: false})
    fs.writeFileSync(file, zipArchive([...pages, {name: 'ch11/1.png', data: red}, info('<Series>New</Series>')]))
    const after = await service.details(db, 1)
    expect(after).toMatchObject({pageCount: 4, series: 'New', currentPage: 1, direction: 'rtl', layout: 'double'})
    expect(after.version).not.toBe(before.version)
  })

  it('clamps the page, finishes and starts over', async () => {
    addComic(1, 'a.cbz', zipArchive(pages))
    await service.details(db, 1)
    expect(service.saveProgress(db, 1, {page: 500, finished: true})).toMatchObject({currentPage: 2, finished: true})
    expect(service.saveProgress(db, 1, {page: 0, finished: false})).toMatchObject({currentPage: 0, finished: false, readAt: null})
    expect(() => service.saveProgress(db, 9, {page: 1})).toThrow('Comic not found')
  })

  it('finds a comic by the text of its ComicInfo', async () => {
    addComic(1, 'a.cbz', zipArchive([...pages, info('<Writer>Neil Gaiman</Writer>')]))
    await service.details(db, 1)
    expect(await searchMediaByContent(db, 'gaiman', 10)).toMatchObject([{id: 1}])
  })

  it('unpacks once for simultaneous readers and drops the oldest comics over the limit', async () => {
    const unpack = vi.fn(runner.unpack)
    service = createComicService({runner: {...runner, unpack}, cacheLimitBytes: red.length * 4})
    addComic(1, 'a.cbr', rar5Archive(pages))
    addComic(2, 'b.cbr', rar4Archive(pages))
    await Promise.all([service.page(db, 1, 0), service.page(db, 1, 1), service.page(db, 1, 2)])
    expect(unpack).toHaveBeenCalledTimes(1)
    const cache = path.join(root, 'library/comic_cache')
    const [first] = fs.readdirSync(cache)
    await service.page(db, 2, 0)
    const left = fs.readdirSync(cache)
    expect(left).toHaveLength(1)
    expect(left).not.toContain(first)
    // The dropped comic is simply unpacked again.
    expect((await service.page(db, 1, 0)).data).toEqual(red)
  })

  it('refuses unsupported remote sources and missing files', async () => {
    fixture.sqlite.prepare("INSERT INTO media(id,path,createdAt,updatedAt) VALUES (1,'https://example.com/a.cbz','2026','2026'),(2,'/nope/a.cbz','2026','2026')").run()
    await expect(service.details(db, 1)).rejects.toMatchObject({code: 'comic_remote'})
    await expect(service.details(db, 2)).rejects.toMatchObject({code: 'comic_not_found'})
  })
})
