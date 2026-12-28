import {describe, expect, it} from 'vitest'
import {formatDisplayPath} from './displayPath'

describe('formatDisplayPath', () => {
  it('shows a named NAS path without the revision and preserves literal escapes', () => {
    const uri = 'nas://id/Abbey%20Brooks/%23unknown/%D0%A2%20%2520.mp4?v=' + 'a'.repeat(64)
    expect(formatDisplayPath(uri, ' Home NAS ')).toBe('Home NAS/Abbey Brooks/#unknown/Т %20.mp4')
    expect(formatDisplayPath(uri)).toBe('nas://id/Abbey Brooks/#unknown/Т %20.mp4')
  })

  it('isolates malformed segments and keeps plus signs', () => {
    expect(formatDisplayPath('nas://id/bad%2/a+b%20c')).toBe('nas://id/bad%2/a+b c')
  })

  it('formats encoded cloud paths', () => {
    expect(formatDisplayPath('dropbox://id/%2FMy%20Files%2Fa', 'Work')).toBe('Work/My Files/a')
  })

  it.each(['/tmp/%20', 'C:\\a%20b', 'https://host/a%20b?q=1', 'gdrive://file-id'])('preserves %s', path => {
    expect(formatDisplayPath(path)).toBe(path)
  })
})
