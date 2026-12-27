// @vitest-environment node
import Database from 'better-sqlite3'
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {createLibraryPathCheck} from './libraryPathCheck'

const root = path.resolve('/library')
const p = (...parts: string[]) => path.join(root, ...parts)

function createDb(): ApiDb {
  const sqlite = new Database(':memory:')
  sqlite.exec(`
    CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, trashOriginalPath TEXT);
    CREATE TABLE verifiedMediaCopies (id INTEGER PRIMARY KEY, mediaId INTEGER, path TEXT NOT NULL);
    CREATE TABLE watchedFolders (id INTEGER PRIMARY KEY, path TEXT);
  `)
  return {sqlite} as unknown as ApiDb
}

describe('createLibraryPathCheck', () => {
  let db: ApiDb
  let clock = 0

  beforeEach(() => {
    db = createDb()
    clock = 0
    db.sqlite.prepare('INSERT INTO media (path, trashOriginalPath) VALUES (?, ?)').run(p('books', 'novel.pdf'), null)
    db.sqlite.prepare('INSERT INTO media (path, trashOriginalPath) VALUES (?, ?)').run(p('.trash', '1-notes.txt'), p('notes.txt'))
    db.sqlite.prepare('INSERT INTO verifiedMediaCopies (mediaId, path) VALUES (1, ?)').run(p('backup', 'novel.pdf'))
    db.sqlite.prepare('INSERT INTO watchedFolders (path) VALUES (?)').run(p('inbox'))
  })

  afterEach(() => {
    db.sqlite.close()
  })

  const check = () => createLibraryPathCheck(db, {now: () => clock, includeMediaRoots: false})

  it('knows media rows, their pre-trash path and verified copies', () => {
    const isLibraryPath = check()
    expect(isLibraryPath(p('books', 'novel.pdf'))).toBe(true)
    expect(isLibraryPath(p('notes.txt'))).toBe(true)
    expect(isLibraryPath(p('backup', 'novel.pdf'))).toBe(true)
  })

  it('accepts pending files under a watched folder', () => {
    expect(check()(p('inbox', 'sub', 'draft.md'))).toBe(true)
  })

  it('refuses files outside the library, including look-alike siblings', () => {
    const isLibraryPath = check()
    expect(isLibraryPath(path.resolve('/home/me/passwords.txt'))).toBe(false)
    expect(isLibraryPath(p('inbox-other', 'x.txt'))).toBe(false)
    expect(isLibraryPath(p('inbox', '..', 'secret.txt'))).toBe(false)
    expect(isLibraryPath('')).toBe(false)
  })

  it('picks up a new watched folder after the cache expires', () => {
    const isLibraryPath = check()
    expect(isLibraryPath(p('new', 'a.txt'))).toBe(false)
    db.sqlite.prepare('INSERT INTO watchedFolders (path) VALUES (?)').run(p('new'))
    expect(isLibraryPath(p('new', 'a.txt'))).toBe(false)
    clock += 11_000
    expect(isLibraryPath(p('new', 'a.txt'))).toBe(true)
  })

  it('follows a library switch to a new connection', () => {
    const isLibraryPath = check()
    expect(isLibraryPath(p('books', 'novel.pdf'))).toBe(true)
    const previous = db.sqlite
    const next = createDb().sqlite
    ;(db as {sqlite: unknown}).sqlite = next
    expect(isLibraryPath(p('books', 'novel.pdf'))).toBe(false)
    previous.close()
  })

  it('judges a media-root symlink by its real target', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-lib-link-'))
    const previous = process.env.MEDIA_CHIPS_MEDIA_ROOTS
    process.env.MEDIA_CHIPS_MEDIA_ROOTS = dir
    const outside = path.join(os.tmpdir(), `mc-outside-${path.basename(dir)}.jpg`)
    try {
      fs.writeFileSync(path.join(dir, 'kept.jpg'), 'x')
      fs.writeFileSync(outside, 'x')
      const link = path.join(dir, 'escape.jpg')
      fs.symlinkSync(outside, link)
      const isLibraryPath = createLibraryPathCheck(db, {includeMediaRoots: true})
      expect(isLibraryPath(path.join(dir, 'kept.jpg'))).toBe(true)
      expect(isLibraryPath(link)).toBe(false)
    } finally {
      if (previous === undefined) delete process.env.MEDIA_CHIPS_MEDIA_ROOTS
      else process.env.MEDIA_CHIPS_MEDIA_ROOTS = previous
      fs.rmSync(outside, {force: true})
      fs.rmSync(dir, {recursive: true, force: true})
    }
  })

  it('fails closed when the lookup breaks', () => {
    const isLibraryPath = check()
    db.sqlite.exec('DROP TABLE verifiedMediaCopies')
    const quiet = console.warn
    console.warn = () => {}
    try {
      expect(createLibraryPathCheck(db, {includeMediaRoots: false})(p('books', 'novel.pdf'))).toBe(false)
    } finally {
      console.warn = quiet
    }
    expect(typeof isLibraryPath).toBe('function')
  })
})
