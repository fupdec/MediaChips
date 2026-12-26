import {describe, expect, it} from 'vitest'
import {joinFolder, parentFolder} from './folderPath'

describe('folder paths', () => {
  it('finds the parent folder, keeping the separator of a root', () => {
    expect(parentFolder('/media/videos/a.mp4')).toBe('/media/videos')
    expect(parentFolder('/a.mp4')).toBe('/')
    expect(parentFolder('C:\\a.mp4')).toBe('C:\\')
    expect(parentFolder('C:\\Videos\\a.mp4')).toBe('C:\\Videos')
    expect(parentFolder('a.mp4')).toBe('')
  })

  it('joins names with the separator of the folder', () => {
    expect(joinFolder('/', 'a.mp4')).toBe('/a.mp4')
    expect(joinFolder('/media/', 'a.mp4')).toBe('/media/a.mp4')
    expect(joinFolder('C:\\Videos', 'a.mp4')).toBe('C:\\Videos\\a.mp4')
    expect(joinFolder('', 'a.mp4')).toBe('a.mp4')
  })
})
