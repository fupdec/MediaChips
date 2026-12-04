import {describe, expect, it} from 'vitest'
import {createPathScrubber, shrinkVideoArgs} from './record-demo-fixtures.mjs'

describe('createPathScrubber', () => {
  const scrub = createPathScrubber([
    ['/var/folders/x/mediachips-demo-record-1', '/home/demo/MediaChips'],
    ['/Users/owner', '/home/demo'],
  ])

  it('hides local folders in plain text and in URL-encoded query values', () => {
    const recorded = JSON.stringify({
      path: '/Users/owner/Movies/clip.mp4',
      dbPath: '/var/folders/x/mediachips-demo-record-1',
      url: `/api/get-file?url=${encodeURIComponent('/Users/owner/Movies/clip.mp4')}`,
    })
    const out = scrub(recorded)
    expect(out).not.toContain('owner')
    expect(out).not.toContain('/var/folders')
    expect(JSON.parse(out)).toEqual({
      path: '/home/demo/Movies/clip.mp4',
      dbPath: '/home/demo/MediaChips',
      url: `/api/get-file?url=${encodeURIComponent('/home/demo/Movies/clip.mp4')}`,
    })
  })

  it('replaces the longer folder first', () => {
    const nested = createPathScrubber([
      ['/Users/owner', '/home/demo'],
      ['/Users/owner/Library/MediaChips', '/home/demo/MediaChips'],
    ])
    expect(nested('/Users/owner/Library/MediaChips/db.sqlite')).toBe('/home/demo/MediaChips/db.sqlite')
  })

  it('handles Windows folders as JSON escapes them', () => {
    const windows = createPathScrubber([['C:\\Users\\owner', '/home/demo']])
    expect(windows(JSON.stringify({p: 'C:\\Users\\owner\\a.jpg'}))).toBe(JSON.stringify({p: '/home/demo\\a.jpg'}))
  })
})

describe('shrinkVideoArgs', () => {
  it('caps the height without upscaling and writes a fast-start mp4', () => {
    const args = shrinkVideoArgs('in.mov', 'out.mp4', 720)
    expect(args).toContain("scale=-2:'min(720,ih)'")
    expect(args).toContain('+faststart')
    expect(args.at(-1)).toBe('out.mp4')
  })
})
