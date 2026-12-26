import {mkdtempSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import path from 'node:path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {
  TEXT_INDEX_MAX_BYTES,
  buildContentSnippet,
  extractTextIndexFromPath,
  getTextIndexExtension,
  isTextIndexablePath,
  stripHtmlToText,
} from './textContentIndex'

describe('textContentIndex', () => {
  it('recognizes indexable extensions', () => {
    expect(isTextIndexablePath('/a/notes.md')).toBe(true)
    expect(isTextIndexablePath('/a/page.HTML')).toBe(true)
    expect(isTextIndexablePath('/a/doc.pdf')).toBe(false)
    expect(getTextIndexExtension('/a/foo.TXT')).toBe('txt')
  })

  it('strips html to searchable text', () => {
    expect(stripHtmlToText('<p>Hello <b>world</b></p><script>x()</script>')).toBe('Hello world')
  })

  it('builds a snippet around the match', () => {
    const snippet = buildContentSnippet('alpha beta gamma delta epsilon', 'gamma', 5)
    expect(snippet).toContain('gamma')
    expect(snippet.startsWith('…')).toBe(true)
    expect(snippet.endsWith('…')).toBe(true)
  })
})

describe('extractTextIndexFromPath', () => {
  let directory = ''
  beforeEach(() => { directory = mkdtempSync(path.join(tmpdir(), 'text-index-')) })
  afterEach(() => rmSync(directory, {recursive: true, force: true}))

  function extract(name: string, content: Buffer) {
    const file = path.join(directory, name)
    writeFileSync(file, content)
    return extractTextIndexFromPath(file)
  }

  it('indexes legacy Cyrillic and UTF-16 files as readable text', () => {
    const cp1251 = Buffer.from([0xcf, 0xf0, 0xe8, 0xe2, 0xe5, 0xf2])
    expect(extract('legacy.txt', cp1251)?.content).toBe('Привет')
    const utf16 = Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from('Hi мир', 'utf16le')])
    expect(extract('wide.txt', utf16)?.content).toBe('Hi мир')
  })

  it('keeps UTF-8 when the size limit cuts a character in half', () => {
    const result = extract('long.txt', Buffer.from(`a${'я'.repeat(TEXT_INDEX_MAX_BYTES)}`))
    expect(result?.truncated).toBe(true)
    expect(result?.content).toMatch(/^aя+$/)
  })

  it('still skips binary data', () => {
    expect(extract('binary.txt', Buffer.from([1, 0, 2, 0, 3]))).toBeNull()
  })
})
