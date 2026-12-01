import {describe, expect, it} from 'vitest'
import {parseSceneFilename} from './sceneFilenameParse'

describe('parseSceneFilename', () => {
  it('parses "Studio - YYYY-MM-DD - Title"', () => {
    const r = parseSceneFilename('Some Studio - 2023-05-14 - A Great Title 1080p.mp4')
    expect(r.studio).toBe('Some Studio')
    expect(r.date).toBe('2023-05-14')
    expect(r.title).toBe('A Great Title')
    expect(r.query).toBe('Some Studio A Great Title')
  })

  it('parses release-group style studio.yy.mm.dd.title', () => {
    const r = parseSceneFilename('/media/SomeStudio.23.05.14.great.title.XXX.1080p.mp4')
    expect(r.studio).toBe('SomeStudio')
    expect(r.date).toBe('2023-05-14')
    expect(r.title).toBe('great title XXX')
  })

  it('parses a bracketed studio', () => {
    const r = parseSceneFilename('[Site Name] Nice Title 4K.mkv')
    expect(r.studio).toBe('Site Name')
    expect(r.date).toBeNull()
    expect(r.title).toBe('Nice Title')
  })

  it('rejects impossible dates', () => {
    const r = parseSceneFilename('Studio 2023-02-31 Title.mp4')
    expect(r.date).toBeNull()
    expect(r.title).toBe('Studio 2023-02-31 Title')
  })

  it('does not treat a leading yy.mm.dd without a studio as a date', () => {
    expect(parseSceneFilename('23.05.14 title.mp4').date).toBeNull()
  })

  it('falls back to a cleaned title for plain names', () => {
    const r = parseSceneFilename('just_a_plain_name_720p.mp4')
    expect(r).toMatchObject({studio: null, date: null, title: 'just a plain name', query: 'just a plain name'})
  })

  it('handles empty input', () => {
    expect(parseSceneFilename('')).toEqual({studio: null, date: null, title: '', query: ''})
  })
})
