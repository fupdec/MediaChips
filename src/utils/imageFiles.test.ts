import {describe, expect, it} from 'vitest'
import {IMAGE_ACCEPT, isImageFile, isImageFileName} from './imageFiles'

describe('imageFiles', () => {
  it('accepts raster images by extension', () => {
    for (const name of ['a.jpg', 'A.JPEG', 'b.png', 'c.webp', 'd.gif', 'e.avif', 'f.bmp', 'C:\\x\\y.PNG', '/a/b.webp']) {
      expect(isImageFileName(name)).toBe(true)
    }
  })

  it('rejects non-images, svg, hidden and extensionless names', () => {
    for (const name of ['a.svg', 'a.mp4', 'a.txt', 'a.png.exe', 'png', '.png', 'a.', '']) {
      expect(isImageFileName(name)).toBe(false)
    }
  })

  it('checks MIME type too when the browser reports one', () => {
    expect(isImageFile({name: 'a.png', type: 'image/png'})).toBe(true)
    expect(isImageFile({name: 'a.png', type: ''})).toBe(true)
    expect(isImageFile({name: 'a.png', type: 'video/mp4'})).toBe(false)
    expect(isImageFile({name: 'a.svg', type: 'image/svg+xml'})).toBe(false)
  })

  it('builds an explicit accept list', () => {
    expect(IMAGE_ACCEPT).toContain('image/png')
    expect(IMAGE_ACCEPT).toContain('.jpg')
    expect(IMAGE_ACCEPT).not.toContain('image/*')
  })
})
