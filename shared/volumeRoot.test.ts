import {describe, expect, it} from 'vitest'
import {getVolumeRoot} from './volumeRoot'

describe('getVolumeRoot', () => {
  it.each([
    ['/Volumes/Photos/2024/a.jpg', '/Volumes/Photos'],
    ['/Volumes/My Disk', '/Volumes/My Disk'],
    ['/media/anna/USB/a.jpg', '/media/anna/USB'],
    ['/run/media/anna/USB/a.jpg', '/run/media/anna/USB'],
    ['/mnt/nas/movies/a.mkv', '/mnt/nas'],
    ['D:\\Movies\\a.mkv', 'D:\\'],
    ['e:/Movies/a.mkv', 'E:\\'],
    ['\\\\nas\\share\\a.jpg', '\\\\nas\\share'],
    ['//nas/share/a.jpg', '//nas/share'],
  ])('finds the mount of %s', (input, root) => {
    expect(getVolumeRoot(input)).toBe(root)
  })

  it.each([
    '/Users/anna/Pictures/a.jpg',
    'C:\\Users\\anna\\a.jpg',
    '/home/anna/a.jpg',
    'relative/a.jpg',
    'https://example.com/a.jpg',
    '\\\\?\\C:\\long\\path.jpg',
    '',
    null,
    undefined,
  ])('ignores %s', (input) => {
    expect(getVolumeRoot(input)).toBeNull()
  })
})
