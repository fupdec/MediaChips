import {IMAGE_CONTENT_TYPES} from '@shared/mediaFormats'

/** Raster formats the thumbnail editor accepts. SVG/HEIC/TIFF are deliberately excluded. */
export const IMAGE_EXTENSIONS = Object.keys(IMAGE_CONTENT_TYPES)

/** Value for <input accept>: explicit MIME types + extensions, not a bare `image/*`. */
export const IMAGE_ACCEPT = [
  ...new Set(Object.values(IMAGE_CONTENT_TYPES)),
  ...IMAGE_EXTENSIONS.map((ext) => `.${ext}`),
].join(',')

export const IMAGE_MIME_TYPES = [...new Set(Object.values(IMAGE_CONTENT_TYPES))]

function extensionOf(name: string): string {
  const base = name.split(/[\\/]/).pop() || ''
  const dot = base.lastIndexOf('.')
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : ''
}

export function isImageFileName(name: string): boolean {
  return Object.prototype.hasOwnProperty.call(IMAGE_CONTENT_TYPES, extensionOf(name))
}

/** A picked/dropped File counts only when both its extension and (if reported) MIME type say "image". */
export function isImageFile(file: Pick<File, 'name' | 'type'>): boolean {
  if (!isImageFileName(file.name)) return false
  return !file.type || IMAGE_MIME_TYPES.includes(file.type.toLowerCase())
}

export function blobToDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result || ''))
    reader.onerror = () => reject(reader.error || new Error('read failed'))
    reader.readAsDataURL(blob)
  })
}

/** Final guard: the bytes must actually decode as an image. */
export function canDecodeImage(src: string): Promise<boolean> {
  return new Promise((resolve) => {
    const img = new Image()
    img.onload = () => resolve(img.naturalWidth > 0 && img.naturalHeight > 0)
    img.onerror = () => resolve(false)
    img.src = src
  })
}
