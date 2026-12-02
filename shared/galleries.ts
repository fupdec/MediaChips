/** Galleries: groups of images (a folder, a zip, or a hand-picked set) that can belong to performers. */

export const GALLERY_KINDS = ['folder', 'zip', 'manual'] as const
export type GalleryKind = (typeof GALLERY_KINDS)[number]

export const GALLERY_SORTS = ['newest', 'title', 'rating', 'images', 'date'] as const
export type GallerySort = (typeof GALLERY_SORTS)[number]

/** A folder or zip with fewer images than this is not worth a gallery of its own. */
export const GALLERY_MIN_IMAGES = 2

/** A performer is linked automatically when they are on at least this share of a gallery's images. */
export const GALLERY_PERFORMER_MIN_SHARE = 0.8

/** Folder paths from the gallery's own folder up to the root: tags set on any of them describe it. */
export function galleryFolderChain(folderPath: string): string[] {
  const chain: string[] = []
  let current = folderPath.replace(/\\/g, '/').replace(/\/+$/, '')
  while (current) {
    chain.push(current)
    const slash = current.lastIndexOf('/')
    if (slash <= 0) break
    current = current.slice(0, slash)
  }
  return chain
}

/** Matches `ZIP_VIRTUAL_SEP` of virtual zip entry paths (`/pics.zip!/001.jpg`). */
const ZIP_SEP = '!/'

export interface GalleryImageRow {
  id: number
  path: string
}

export interface GalleryGroup {
  /** Folder path or zip file path: what identifies the gallery between scans. */
  path: string
  kind: Exclude<GalleryKind, 'manual'>
  title: string
  mediaIds: number[]
}

export interface Gallery {
  id: number
  title: string
  kind: GalleryKind
  path: string | null
  coverMediaId: number | null
  date: string | null
  details: string | null
  rating: number
  favorite: boolean
  hidden: boolean
  createdAt: string
  updatedAt: string
}

export interface GalleryListItem extends Gallery {
  imageCount: number
  /** Cover image path, so the client can build a thumbnail URL. */
  coverPath: string | null
  tagIds: number[]
}

function normalizeSlashes(value: string): string {
  return value.replace(/\\/g, '/')
}

function baseName(value: string): string {
  const parts = normalizeSlashes(value).split('/').filter(Boolean)
  return parts[parts.length - 1] ?? ''
}

function stripExtension(name: string): string {
  const dot = name.lastIndexOf('.')
  return dot > 0 ? name.slice(0, dot) : name
}

/** Which gallery an image belongs to by location: its zip, else its folder. Null when it has no folder. */
export function galleryLocationOf(imagePath: string): {path: string; kind: 'folder' | 'zip'} | null {
  const normalized = normalizeSlashes(imagePath)
  const zipAt = normalized.indexOf(ZIP_SEP)
  if (zipAt > 0) return {path: normalized.slice(0, zipAt), kind: 'zip'}
  const slash = normalized.lastIndexOf('/')
  if (slash <= 0) return null
  return {path: normalized.slice(0, slash), kind: 'folder'}
}

export function galleryTitleOf(location: {path: string; kind: 'folder' | 'zip'}): string {
  const name = baseName(location.path)
  return (location.kind === 'zip' ? stripExtension(name) : name) || location.path
}

const collator = new Intl.Collator(undefined, {numeric: true, sensitivity: 'base'})

/** Groups images by folder or zip; groups smaller than `minImages` are dropped. Images are in natural file-name order. */
export function groupImagesIntoGalleries(
  rows: GalleryImageRow[],
  minImages: number = GALLERY_MIN_IMAGES,
): GalleryGroup[] {
  const groups = new Map<string, {location: {path: string; kind: 'folder' | 'zip'}; rows: GalleryImageRow[]}>()
  for (const row of rows) {
    const location = galleryLocationOf(row.path)
    if (!location) continue
    const key = `${location.kind}:${location.path}`
    const group = groups.get(key)
    if (group) group.rows.push(row)
    else groups.set(key, {location, rows: [row]})
  }
  return [...groups.values()]
    .filter((group) => group.rows.length >= minImages)
    .map((group) => ({
      path: group.location.path,
      kind: group.location.kind,
      title: galleryTitleOf(group.location),
      mediaIds: group.rows
        .sort((a, b) => collator.compare(baseName(a.path), baseName(b.path)) || a.id - b.id)
        .map((row) => row.id),
    }))
    .sort((a, b) => collator.compare(a.path, b.path))
}
