import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import Database from 'better-sqlite3'
import {afterEach, describe, expect, it} from 'vitest'
import {recoverMisplacedTagAssets} from './categoryAssetMoves'

const roots: string[] = []
afterEach(() => { for (const root of roots.splice(0)) fs.rmSync(root, {recursive: true, force: true}) })

function setup() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-tag-assets-'))
  roots.push(root)
  const sqlite = new Database(':memory:')
  sqlite.exec('CREATE TABLE meta (id INTEGER PRIMARY KEY); CREATE TABLE tags (id INTEGER PRIMARY KEY, metaId INTEGER); INSERT INTO meta VALUES (1), (2); INSERT INTO tags VALUES (10, 1), (11, 1), (12, 2)')
  const write = (folder: string, name: string, content: string) => {
    fs.mkdirSync(path.join(root, 'meta', folder), {recursive: true})
    fs.writeFileSync(path.join(root, 'meta', folder, name), content)
  }
  const read = (...parts: string[]) => fs.readFileSync(path.join(root, 'meta', ...parts), 'utf8')
  return {root, sqlite, write, read}
}

describe('finishing interrupted tag image moves', () => {
  it('moves images of existing tags to their category and keeps clashing ones aside', () => {
    const {root, sqlite, write, read} = setup()
    write('9', '10_main.jpg', 'left behind by a merge')
    write('9', '11_avatar.png', 'clashes')
    write('1', '11_avatar.png', 'already there')
    write('2', '10_header.jpg', 'left behind by a move')
    expect(recoverMisplacedTagAssets(root, sqlite)).toBe(3)
    expect(read('1', '10_main.jpg')).toBe('left behind by a merge')
    expect(read('1', '10_header.jpg')).toBe('left behind by a move')
    expect(read('1', '11_avatar.png')).toBe('already there')
    expect(read('1', '.migrated', '11_avatar.png')).toBe('clashes')
    expect(fs.existsSync(path.join(root, 'meta', '9'))).toBe(false)
  })

  it('leaves images of unknown tags, other files and correct ones alone', () => {
    const {root, sqlite, write, read} = setup()
    write('9', '99_main.jpg', 'tag gone')
    write('9', 'notes.txt', 'unknown')
    write('2', '12_main.jpg', 'in place')
    expect(recoverMisplacedTagAssets(root, sqlite)).toBe(0)
    expect(read('9', '99_main.jpg')).toBe('tag gone')
    expect(read('9', 'notes.txt')).toBe('unknown')
    expect(read('2', '12_main.jpg')).toBe('in place')
    expect(recoverMisplacedTagAssets(path.join(root, 'missing'), sqlite)).toBe(0)
  })
})
