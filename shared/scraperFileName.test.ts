import {describe, expect, it} from 'vitest'
import {buildScraperFileName, replaceBasename, sanitizeFileNameSegment} from './scraperFileName'

describe('buildScraperFileName', () => {
  it('applies the default template and keeps the extension', () => {
    expect(buildScraperFileName('{title} ({year})', {title: 'Blade Runner', releaseDate: '1982-06-25'}, 'br.rip.mkv'))
      .toBe('Blade Runner (1982).mkv')
  })

  it('drops empty bracketed placeholders', () => {
    expect(buildScraperFileName('{title} ({year})', {title: 'Blade Runner'}, 'x.mp4')).toBe('Blade Runner.mp4')
  })

  it('returns null without a title or when the name is unchanged', () => {
    expect(buildScraperFileName('{title}', {title: ''}, 'x.mp4')).toBeNull()
    expect(buildScraperFileName('{title}', {title: 'x'}, 'x.mp4')).toBeNull()
  })

  it('supports studio and id', () => {
    expect(buildScraperFileName('{studio} - {title} [{id}]', {title: 'A', studio: 'S', id: 5}, 'f.avi'))
      .toBe('S - A [5].avi')
  })
})

describe('sanitizeFileNameSegment', () => {
  it('removes forbidden characters and reserved names', () => {
    expect(sanitizeFileNameSegment('Who? Me: "Yes"/No.')).toBe('Who Me Yes No')
    expect(sanitizeFileNameSegment('CON')).toBe('CON_')
  })
})

describe('replaceBasename', () => {
  it('keeps the directory and separator style', () => {
    expect(replaceBasename('D:\\v\\a.mp4', 'b.mp4')).toBe('D:\\v\\b.mp4')
    expect(replaceBasename('/v/a.mp4', 'b.mp4')).toBe('/v/b.mp4')
  })
})
