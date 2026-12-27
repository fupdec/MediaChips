// @vitest-environment node
import path from 'path'
import {describe, expect, it} from 'vitest'
import type {ApiDb} from '../types/db'
import {createRenameAccessCheck, renameExposesFile} from './renameAccess'

const root = path.resolve('/library')
const p = (...parts: string[]) => path.join(root, ...parts)
const library = new Set([p('clip.mp4'), p('book.pdf')])
const isLibraryPath = (target: string) => library.has(target)
const allowed = createRenameAccessCheck({} as ApiDb, isLibraryPath)

describe('createRenameAccessCheck', () => {
  it('allows renaming and moving library files', () => {
    expect(allowed(p('clip.mp4'), p('better name.mp4'))).toBe(true)
    expect(allowed(p('clip.mp4'), path.resolve('/elsewhere/clip.mkv'))).toBe(false)
    expect(allowed(p('book.pdf'), p('novel.pdf'))).toBe(true)
  })

  it('refuses files outside the library, also through ".."', () => {
    expect(allowed(path.resolve('/home/me/notes.txt'), path.resolve('/home/me/notes.jpg'))).toBe(false)
    expect(allowed(`${root}${path.sep}..${path.sep}secret.jpg`, p('x.jpg'))).toBe(false)
    expect(allowed('clip.mp4', 'other.mp4')).toBe(false)
    expect(allowed(undefined, p('x.mp4'))).toBe(false)
  })

  it('refuses names the OS would run or the file policy blocks', () => {
    expect(allowed(p('book.pdf'), p('book.command'))).toBe(false)
    expect(allowed(p('book.pdf'), p('.hidden', 'book.pdf'))).toBe(false)
    expect(allowed(p('book.pdf'), p('book.key'))).toBe(false)
  })
})

describe('renameExposesFile', () => {
  it('flags only a rename that makes a refused file readable', () => {
    expect(renameExposesFile(p('notes.txt'), p('notes.jpg'), isLibraryPath)).toBe(true)
    expect(renameExposesFile(p('notes.txt'), p('todo.txt'), isLibraryPath)).toBe(false)
    expect(renameExposesFile(p('a.jpg'), p('a.png'), isLibraryPath)).toBe(false)
  })
})
