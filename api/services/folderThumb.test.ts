import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import sharp from 'sharp'
import {findFolderThumbPath, FOLDER_THUMB_CANDIDATES, writeImageBufferThumbTo} from './folderThumb'

describe('folderThumb', () => {
  const dirs: string[] = []

  afterEach(() => {
    for (const dir of dirs.splice(0)) {
      fs.rmSync(dir, {recursive: true, force: true})
    }
  })

  it('lists common sidecar names first with folder.jpg', () => {
    expect(FOLDER_THUMB_CANDIDATES[0]).toBe('folder.jpg')
  })

  it('finds folder.jpg next to a media file', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-folder-thumb-'))
    dirs.push(dir)
    const media = path.join(dir, 'clip.mp4')
    const cover = path.join(dir, 'folder.jpg')
    fs.writeFileSync(media, 'x')
    fs.writeFileSync(cover, 'y')
    expect(findFolderThumbPath(media)).toBe(cover)
  })

  it('falls back to cover.jpg when folder.jpg is missing', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-folder-thumb-'))
    dirs.push(dir)
    const media = path.join(dir, 'clip.mp4')
    const cover = path.join(dir, 'cover.jpg')
    fs.writeFileSync(media, 'x')
    fs.writeFileSync(cover, 'y')
    expect(findFolderThumbPath(media)).toBe(cover)
  })

  it('returns null when no sidecar exists', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-folder-thumb-'))
    dirs.push(dir)
    const media = path.join(dir, 'clip.mp4')
    fs.writeFileSync(media, 'x')
    expect(findFolderThumbPath(media)).toBeNull()
  })

  it('writes image bytes as a JPEG thumb at thumb height', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-folder-thumb-'))
    dirs.push(dir)
    const output = path.join(dir, 'thumbs', '7.jpg')
    fs.mkdirSync(path.dirname(output))
    const png = await sharp({create: {width: 800, height: 600, channels: 3, background: '#036'}}).png().toBuffer()

    await writeImageBufferThumbTo(png, output, {height: 320})

    const meta = await sharp(output).metadata()
    expect(meta.format).toBe('jpeg')
    expect(meta.height).toBe(320)
    expect(meta.width).toBe(427)
  })

  it('rejects bytes which are not an image and leaves no thumb behind', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-folder-thumb-'))
    dirs.push(dir)
    const output = path.join(dir, '8.jpg')

    await expect(writeImageBufferThumbTo(Buffer.from('not an image'), output)).rejects.toThrow()
    expect(fs.existsSync(output)).toBe(false)
  })
})
