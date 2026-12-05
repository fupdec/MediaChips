// @vitest-environment node
import {describe, expect, it} from 'vitest'
import {isLaunchablePath, isPreviewImagePath} from './localFileSafety'

describe('isLaunchablePath', () => {
  it.each([
    'C:\\Downloads\\setup.EXE',
    'C:\\Users\\me\\run.bat',
    'C:\\Users\\me\\x.ps1',
    'C:\\Users\\me\\link.lnk',
    '/Applications/Calculator.app',
    '/Applications/Calculator.app/',
    '/Users/me/Desktop/start.command',
    '/home/me/install.sh',
    '/home/me/Tool.AppImage',
    '/home/me/app.desktop',
  ])('treats %s as launchable', (target) => {
    expect(isLaunchablePath(target)).toBe(true)
  })

  it.each([
    '/Users/me/Movies/clip.mp4',
    'C:\\Media\\photo.jpg',
    '/home/me/Music/song.flac',
    '/home/me/Documents/notes.txt',
    '/home/me/Videos',
    '/home/me/my.app.folder/video.mkv',
  ])('lets %s open normally', (target) => {
    expect(isLaunchablePath(target)).toBe(false)
  })
})

describe('isPreviewImagePath', () => {
  it('accepts thumbnail images', () => {
    expect(isPreviewImagePath('/data/app_storage/thumbs/1.JPG')).toBe(true)
    expect(isPreviewImagePath('C:\\thumbs\\1.webp')).toBe(true)
  })

  it.each(['/Users/me/.ssh/id_rsa', '/Users/me/Documents/passwords.txt', '/etc/hosts', '/x/video.mp4'])(
    'refuses %s', (target) => {
      expect(isPreviewImagePath(target)).toBe(false)
    },
  )
})
