/**
 * @vitest-environment node
 */
import {afterEach, describe, expect, it, vi} from 'vitest'
import {logMissingFileOnce} from './getFileRoutes'

describe('logMissingFileOnce', () => {
  afterEach(() => vi.restoreAllMocks())

  it('logs a missing file once per minute and keeps files independent', () => {
    const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
    expect(logMissingFileOnce('/db/media/videos/thumbs/1.jpg', 1_000)).toBe(true)
    expect(logMissingFileOnce('/db/media/videos/thumbs/1.jpg', 20_000)).toBe(false)
    expect(logMissingFileOnce('/db/media/videos/thumbs/2.jpg', 20_000)).toBe(true)
    expect(logMissingFileOnce('/db/media/videos/thumbs/1.jpg', 62_000)).toBe(true)
    expect(spy).toHaveBeenCalledTimes(3)
  })

  it('caps a burst of distinct missing files and reports the rest in one summary line', () => {
    const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
    const base = 10_000_000
    for (let i = 0; i < 20; i++) logMissingFileOnce(`/db/meta/17/${i}_avatar.jpg`, base + i)
    expect(spy).toHaveBeenCalledTimes(5)

    logMissingFileOnce('/db/meta/17/next.jpg', base + 61_000)
    expect(spy).toHaveBeenCalledTimes(7)
    expect(String(spy.mock.calls[5][0])).toContain('15 more missing files')
  })
})

describe('/api/get-file library rule', () => {
  it('serves library and watched files and refuses paths outside those roots', async () => {
    const fs = await import('fs')
    const os = await import('os')
    const path = await import('path')
    const express = (await import('express')).default
    const Database = (await import('better-sqlite3')).default
    const {registerGetFileRoutes} = await import('./getFileRoutes')

    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-get-file-'))
    const previousRoots = process.env.MEDIA_CHIPS_MEDIA_ROOTS
    const previousDataDir = process.env.MEDIA_CHIPS_DATA_DIR
    process.env.MEDIA_CHIPS_MEDIA_ROOTS = path.join(dir, 'library')
    process.env.MEDIA_CHIPS_DATA_DIR = dir
    const sqlite = new Database(':memory:')
    sqlite.exec(`
      CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, trashOriginalPath TEXT);
      CREATE TABLE verifiedMediaCopies (id INTEGER PRIMARY KEY, mediaId INTEGER, path TEXT NOT NULL);
      CREATE TABLE watchedFolders (id INTEGER PRIMARY KEY, path TEXT);
    `)
    const write = (name: string, body = 'x'.repeat(64)) => {
      const file = path.join(dir, name)
      fs.mkdirSync(path.dirname(file), {recursive: true})
      fs.writeFileSync(file, body)
      return file
    }
    const libraryDoc = write('library/book.pdf')
    const strayDoc = write('documents/passwords.txt')
    const strayClip = write('downloads/clip.mp4')
    const pending = write('inbox/new-notes.md')
    const linked = path.join(dir, 'inbox', 'notes.txt')
    fs.symlinkSync(strayDoc, linked)
    sqlite.prepare('INSERT INTO media (path) VALUES (?)').run(libraryDoc)
    sqlite.prepare('INSERT INTO watchedFolders (path) VALUES (?)').run(path.join(dir, 'inbox'))

    const app = express()
    registerGetFileRoutes({
      app,
      db: {sqlite} as never,
      resolveFilePath: (target) => (fs.existsSync(target) ? target : null),
    })
    const server = app.listen(0, '127.0.0.1')
    await new Promise((resolve) => server.once('listening', resolve))
    const {port} = server.address() as {port: number}
    const status = async (target: string) =>
      (await fetch(`http://127.0.0.1:${port}/api/get-file?url=${encodeURIComponent(target)}`)).status

    vi.spyOn(console, 'warn').mockImplementation(() => {})
    try {
      expect(await status(libraryDoc)).toBe(200)
      expect(await status(pending)).toBe(200)
      expect(await status(strayClip)).toBe(403)
      expect(await status(strayDoc)).toBe(403)
      expect(await status(linked)).toBe(403)
      const mediaLink = path.join(dir, 'library', 'escape.pdf')
      fs.symlinkSync(strayDoc, mediaLink)
      expect(await status(mediaLink)).toBe(403)
    } finally {
      if (previousRoots === undefined) delete process.env.MEDIA_CHIPS_MEDIA_ROOTS
      else process.env.MEDIA_CHIPS_MEDIA_ROOTS = previousRoots
      if (previousDataDir === undefined) delete process.env.MEDIA_CHIPS_DATA_DIR
      else process.env.MEDIA_CHIPS_DATA_DIR = previousDataDir
      await new Promise((resolve) => server.close(resolve))
      sqlite.close()
      fs.rmSync(dir, {recursive: true, force: true})
    }
  })
})
