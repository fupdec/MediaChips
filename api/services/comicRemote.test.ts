/** @vitest-environment node */
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {ModuleKind, ScriptTarget, transpileModule} from 'typescript'
import {afterAll, afterEach, beforeAll, beforeEach, describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {png, rar5Archive, tarArchive, zipArchive, type FixtureFile} from '../db/testUtils/comicFixtures'
import {nasMediaPath} from '../../shared/remoteMedia'
import {createComicService} from './comics'
import {createComicUnpackRunner} from './comicUnpackRunner'
import {createRemoteComicBytes} from './comicBytes'
import {openZipBytes} from './comicZip'
import type {SourceReadAdapter} from './mediaSources/adapter'
import {READ_SOURCE_CAPABILITIES} from '../../shared/mediaSources'
import zlib from 'node:zlib'

const red = png(255, 0, 0)
const green = png(0, 255, 0)
const pages: FixtureFile[] = [
  {name: '2.png', data: green},
  {name: '1.png', data: red},
]
const CONNECTION = '11111111-1111-4111-8111-111111111111'

function bufferAdapter(data: Buffer, reads: string[], version = `${data.length}:1`): SourceReadAdapter {
  return {
    provider: 'nas',
    capabilities: READ_SOURCE_CAPABILITIES,
    async list() { return {entries: []} },
    async stat() {
      return {
        resourceKey: 'book.cbz', name: 'book.cbz', size: data.length, isDirectory: false,
        contentType: 'application/octet-stream', version,
      }
    },
    async read(_key, range) {
      reads.push(range ?? '')
      if (!range) return {status: 200, headers: {}, body: data}
      const match = /^bytes=(\d+)-(\d+)$/.exec(range)
      if (!match) throw new Error('bad range')
      const start = Number(match[1])
      const end = Number(match[2])
      return {status: 206, headers: {'content-range': `bytes ${start}-${end}/${data.length}`}, body: data.subarray(start, end + 1)}
    },
    close() {},
  }
}

function deflatedZip(files: FixtureFile[]): Buffer {
  const parts: Buffer[] = []
  const central: Buffer[] = []
  let offset = 0
  const u16 = (value: number) => Buffer.from([value & 255, (value >> 8) & 255])
  const u32 = (value: number) => {
    const buffer = Buffer.alloc(4)
    buffer.writeUInt32LE(value >>> 0)
    return buffer
  }
  const crc32 = (data: Buffer) => {
    let crc = ~0
    for (const byte of data) {
      crc ^= byte
      for (let bit = 0; bit < 8; bit += 1) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0)
    }
    return ~crc >>> 0
  }
  for (const {name, data} of files) {
    const encoded = Buffer.from(name)
    const packed = zlib.deflateRawSync(data)
    const common = Buffer.concat([
      u16(20), u16(0), u16(8), u16(0), u16(0x21), u32(crc32(data)), u32(packed.length), u32(data.length),
      u16(encoded.length), u16(0),
    ])
    const local = Buffer.concat([u32(0x04034b50), common, encoded, packed])
    central.push(Buffer.concat([
      u32(0x02014b50), u16(20), common, u16(0), u16(0), u16(0), u32(0), u32(offset), encoded,
    ]))
    parts.push(local)
    offset += local.length
  }
  const directory = Buffer.concat(central)
  return Buffer.concat([
    ...parts, directory,
    u32(0x06054b50), u16(0), u16(0), u16(files.length), u16(files.length), u32(directory.length), u32(offset), u16(0),
  ])
}

let workerRoot: string
let runner: ReturnType<typeof createComicUnpackRunner>
let root: string
let fixture: TestDb
let db: ApiDb

beforeAll(() => {
  workerRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-comic-remote-worker-'))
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
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-comic-remote-'))
  fixture = createTestDb('comic-remote')
  db = {sqlite: fixture.sqlite, drizzle: fixture.drizzle, path: path.join(root, 'library')} as ApiDb
  fixture.sqlite.prepare(
    "INSERT INTO sourceConnections(id,provider,config,credentialRef,createdAt) VALUES (?,'nas','{}','cred','2026')",
  ).run(CONNECTION)
})
afterEach(() => {
  closeTestDb(fixture)
  fs.rmSync(root, {recursive: true, force: true})
})

function addRemoteComic(id: number, name: string, data: Buffer) {
  const mediaPath = nasMediaPath(CONNECTION, name)
  fixture.sqlite.prepare("INSERT INTO media(id,path,name,createdAt,updatedAt) VALUES (?,?,?,'2026','2026')")
    .run(id, mediaPath, name)
  fixture.sqlite.prepare(
    "INSERT INTO mediaLocations(id,mediaId,connectionId,resourceKey,version,availability) VALUES (?,?,?,?,?,'available')",
  ).run(`loc-${id}`, id, CONNECTION, name, `${data.length}:1`)
  return mediaPath
}

describe('remote comics', () => {
  it('reads ZIP pages from a NAS source without downloading the whole archive', async () => {
    const data = zipArchive([...pages, {name: 'pad.bin', data: Buffer.alloc(70_000, 7)}])
    const reads: string[] = []
    addRemoteComic(1, 'book.cbz', data)
    const service = createComicService({
      runner,
      openRemote: async () => ({adapter: bufferAdapter(data, reads), key: 'book.cbz'}),
    })
    expect(await service.details(db, 1)).toMatchObject({format: 'zip', pageCount: 2})
    expect((await service.page(db, 1, 0)).data).toEqual(red)
    expect((await service.page(db, 1, 1)).data).toEqual(green)
    expect(reads.some((range) => range === '')).toBe(false)
    expect(fs.existsSync(path.join(root, 'library/comic_cache/archives'))).toBe(false)
  })

  it('reads a deflated CBZ and a TAR comic through Range requests', async () => {
    const zip = deflatedZip(pages)
    const tar = tarArchive(pages)
    addRemoteComic(1, 'deflate.cbz', zip)
    addRemoteComic(2, 'book.cbt', tar)
    const service = createComicService({
      runner,
      openRemote: async (_db, mediaPath) => {
        const data = mediaPath.includes('deflate') ? zip : tar
        return {adapter: bufferAdapter(data, []), key: mediaPath.includes('deflate') ? 'deflate.cbz' : 'book.cbt'}
      },
    })
    expect((await service.page(db, 1, 0)).data).toEqual(red)
    expect((await service.page(db, 2, 1)).data).toEqual(green)
  })

  it('downloads a RAR comic into the library cache and then unpacks pages', async () => {
    const data = rar5Archive(pages)
    const reads: string[] = []
    addRemoteComic(1, 'book.cbr', data)
    const service = createComicService({
      runner,
      openRemote: async () => ({adapter: bufferAdapter(data, reads), key: 'book.cbr'}),
    })
    expect(await service.details(db, 1)).toMatchObject({format: 'rar', pageCount: 2})
    expect((await service.page(db, 1, 0)).data).toEqual(red)
    expect(reads).toContain('')
    expect(fs.readdirSync(path.join(root, 'library/comic_cache/archives'))).toHaveLength(1)
  })

  it('still refuses a password-protected remote archive', async () => {
    const data = zipArchive([{name: '1.png', data: red, encrypted: true}])
    addRemoteComic(1, 'locked.cbz', data)
    const service = createComicService({
      runner,
      openRemote: async () => ({adapter: bufferAdapter(data, []), key: 'locked.cbz'}),
    })
    await expect(service.details(db, 1)).rejects.toMatchObject({code: 'comic_encrypted'})
  })

  it('reads a ZIP entry from a byte source', async () => {
    const data = zipArchive(pages)
    const source = createRemoteComicBytes(bufferAdapter(data, []), 'book.cbz', data.length)
    const comic = await openZipBytes(source)
    expect(comic.pages.sort()).toEqual(['1.png', '2.png'])
    expect(await comic.read('1.png')).toEqual(red)
  })
})
